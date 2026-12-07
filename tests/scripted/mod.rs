//! # Scripted hosts
//!
//! Two hosts running the coroutines with no network. [`script`] answers
//! each request of a coroutine over io-http's [`Http`] with the next
//! canned reply, of the same kind, and keeps the requests for the test to
//! look at. [`exchange`] runs one inside io-http's real layer over a
//! canned response, and returns the request as written on the wire with
//! the coroutine's output, so that the suites assert on the exact bytes a
//! host sends; [`refused`] gives the output of a coroutine failing before
//! it asks anything.
//!
//! Each suite compiles this module on its own and uses a subset of it.

#![allow(dead_code)]

use core::{fmt::Debug, future::Future, pin::pin};

use io_free::{
    buffer::{HostBuffers, ReadBufferNone, ReadBuffers},
    io::Io,
    net::{Handle, Net, NetOutput, NetYield},
    pump::{Pump, PumpState},
};
use io_http::{
    coroutine::{Http, HttpOutput, HttpRedirectDecideParams, HttpSendError, HttpYield},
    layer::{HttpLayer, http_layer},
    rfc9110::{request::HttpRequest, response::HttpResponse, status::HttpStatusCode},
};
use secrecy::SecretString;
use serde::{Serialize, de::DeserializeOwned};

/// The vocabulary token the tests run the coroutines with.
pub const IO: Io<Http> = Io::new();

/// The handle every connection of [`layered`] gets.
const HANDLE: Handle = Handle(0);

/// What a scripted run gave.
pub struct Run<T> {
    /// The output of the coroutine.
    pub output: T,
    /// The requests the coroutine asked, in order.
    pub asked: Vec<HttpYield>,
}

impl<T> Run<T> {
    /// The requests sent with `HttpSend` or `HttpStreamOpen`, in order.
    pub fn requests(&self) -> Vec<&HttpRequest> {
        self.asked
            .iter()
            .filter_map(|ask| match ask {
                HttpYield::Send(params) | HttpYield::StreamOpen(params) => Some(&params.request),
                _ => None,
            })
            .collect()
    }

    /// The redirects the coroutine asked the host to decide, in order.
    pub fn decides(&self) -> Vec<&HttpRedirectDecideParams> {
        self.asked
            .iter()
            .filter_map(|ask| match ask {
                HttpYield::RedirectDecide(params) => Some(params),
                _ => None,
            })
            .collect()
    }

    /// The wire bytes of the one request sent, as HTTP/1.1 writes them.
    pub fn wire(&self) -> String {
        let requests = self.requests();
        assert_eq!(requests.len(), 1, "expected one request");
        wire(requests[0])
    }
}

/// The `Authorization` header value every offline test authenticates
/// with.
pub fn auth() -> SecretString {
    SecretString::from("Bearer fake-token")
}

/// Serializes an HTTP/1.1 response: the given status line, the extra
/// headers, a correct `Content-Length` and the body.
pub fn http_response(status: &str, extra: &[(&str, &str)], body: &str) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\n");

    for (name, value) in extra {
        out.push_str(&format!("{name}: {value}\r\n"));
    }

    out.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
    out.into_bytes()
}

/// Shortcut for a JSON [`http_response`] on a reusable connection.
pub fn json_response(status: &str, body: &str) -> Vec<u8> {
    http_response(
        status,
        &[
            ("Connection", "keep-alive"),
            ("Content-Type", "application/json"),
        ],
        body,
    )
}

/// Shortcut for a bodiless [`http_response`], as returned by the
/// delete, clear and stop methods.
pub fn empty_response(status: &str) -> Vec<u8> {
    http_response(status, &[("Connection", "keep-alive")], "")
}

/// Runs a whole exchange inside io-http's layer: returns the request as
/// written on the wire, then the output the canned `reply` produces.
///
/// The request keeps its original casing, since the query keys the
/// Calendar API expects are camelCase and the assertions are about
/// exactly that.
pub fn exchange<F: Future>(coroutine: F, reply: &[u8]) -> (String, F::Output) {
    let (output, written) = layered(coroutine, &[reply]);
    let request = String::from_utf8_lossy(&written).into_owned();
    (request, output)
}

/// Runs `coroutine` inside io-http's layer, over a network host handing
/// the canned `reads` in order, then the end of the stream; gives the
/// output and the bytes written.
///
/// Every connection gets the same handle, and the layer probes no idle
/// connection, so the reads go to whichever exchange asks next.
pub fn layered<F: Future>(coroutine: F, reads: &[&[u8]]) -> (F::Output, Vec<u8>) {
    let inner = pin!(coroutine);
    let mut layer = HttpLayer::default();
    layer.probe = false;
    let outer = pin!(http_layer(Io::<Net>::new(), inner, &mut layer));
    let mut buffers = ReadBuffers::new(64, 64 * 1024 * 1024);
    let mut pump = Pump::<Net, _, _>::new(outer, &mut buffers);
    let mut reads = reads.iter();
    let mut written = Vec::new();

    let output = loop {
        let (request, mut answer) = match pump.resume() {
            PumpState::Yielded { request, answer } => (request, answer),
            PumpState::Complete(output) => break output,
        };

        match request {
            NetYield::Connect(_) => answer.reply(NetOutput::Connect(Ok(HANDLE))),
            NetYield::TlsUpgrade(_) => answer.reply(NetOutput::TlsUpgrade(Ok(()))),
            NetYield::Write((_, bytes)) => {
                written.extend_from_slice(&bytes);
                answer.reply(NetOutput::Write(Ok(())));
            }
            NetYield::Close(handle) => {
                answer.buffers().remove(handle);
                answer.reply(NetOutput::Close(Ok(())));
            }
            NetYield::Read((handle, _)) => {
                let mut rest = reads.next().copied().unwrap_or_default();

                loop {
                    let spare = answer.spare(handle).expect("read buffer full");
                    let n = spare.len().min(rest.len());
                    spare[..n].copy_from_slice(&rest[..n]);
                    rest = &rest[n..];

                    if rest.is_empty() {
                        answer.filled(handle, n);
                        break;
                    }

                    answer.buffers().filled(handle, n);
                }
            }
        }
    };

    (output, written)
}

/// The output of `coroutine` when it completes before asking anything,
/// `None` when it asks a request.
pub fn refused<F: Future>(coroutine: F) -> Option<F::Output> {
    let coroutine = pin!(coroutine);
    let mut pump = Pump::<Http, _, _>::new(coroutine, ReadBufferNone::default());

    match pump.resume() {
        PumpState::Yielded { .. } => None,
        PumpState::Complete(output) => Some(output),
    }
}

/// Returns the request line of a request, without the trailing
/// protocol version.
pub fn request_line(request: &str) -> &str {
    let line = request.lines().next().unwrap_or_default();
    line.strip_suffix(" HTTP/1.1").unwrap_or(line)
}

/// Returns the body of a request, everything past the header block.
pub fn request_body(request: &str) -> &str {
    request
        .split_once("\r\n\r\n")
        .map(|(_, body)| body)
        .unwrap_or_default()
}

/// Asserts that a request carries the given query pair, naming the
/// whole request line when it does not.
pub fn assert_query(request: &str, pair: &str) {
    let line = request_line(request);
    assert!(line.contains(pair), "expected `{pair}` in `{line}`");
}

/// Asserts that a request carries no such query key at all.
pub fn assert_no_query(request: &str, key: &str) {
    let line = request_line(request);
    assert!(!line.contains(key), "unexpected `{key}` in `{line}`");
}

/// Asserts that an enum reads a value it does not know, and writes it
/// back as it read it.
pub fn assert_keeps_unknown<T>()
where
    T: DeserializeOwned + Serialize + Debug,
{
    let json = r#""somethingNew""#;
    let value: T = serde_json::from_str(json).expect("an unknown value should read");

    assert_eq!(format!("{value:?}"), r#"Unknown("somethingNew")"#);
    assert_eq!(serde_json::to_string(&value).unwrap(), json);
}

/// Runs `coroutine` against `replies`, each request answered with the next
/// reply, of its kind, then checks every reply was asked.
///
/// A `RedirectDecide` whose next reply is of another kind is answered with
/// what the coroutine proposed, as io-http's layer answers it, the reply
/// left for the next request: a test scripts a host's decision with a
/// `RedirectDecide` reply only when it decides otherwise.
pub fn script<F: Future>(coroutine: F, replies: Vec<HttpOutput<'static>>) -> Run<F::Output> {
    let coroutine = pin!(coroutine);
    let mut pump = Pump::<Http, _, _>::new(coroutine, ReadBufferNone::default());
    let mut replies = replies.into_iter().peekable();
    let mut asked = Vec::new();

    let output = loop {
        match pump.resume() {
            PumpState::Yielded { request, answer } => {
                let reply = match (&request, replies.peek()) {
                    (HttpYield::RedirectDecide(_), Some(HttpOutput::RedirectDecide(_))) => {
                        replies.next()
                    }
                    (HttpYield::RedirectDecide(params), _) => {
                        Some(HttpOutput::RedirectDecide(params.proposed))
                    }
                    _ => replies.next(),
                };

                let reply = match (&request, reply) {
                    (HttpYield::Send(_), Some(reply @ HttpOutput::Send(_)))
                    | (HttpYield::StreamOpen(_), Some(reply @ HttpOutput::StreamOpen(_)))
                    | (HttpYield::StreamRead(_), Some(reply @ HttpOutput::StreamRead(_)))
                    | (HttpYield::StreamClose(_), Some(reply @ HttpOutput::StreamClose(_)))
                    | (HttpYield::RedirectDecide(_), Some(reply @ HttpOutput::RedirectDecide(_))) => {
                        reply
                    }
                    (ask, reply) => panic!("expected {}, got {}", kind(reply.as_ref()), name(ask)),
                };

                asked.push(request);
                answer.reply(reply);
            }
            PumpState::Complete(output) => break output,
        }
    };

    let left = replies.count();
    assert_eq!(left, 0, "{left} replies never asked");

    Run { output, asked }
}

/// A reply to `HttpSend`: a response of `status` carrying `body`.
pub fn send(status: u16, body: &[u8]) -> HttpOutput<'static> {
    HttpOutput::Send(Ok(response(status, &[], body)))
}

/// A reply to `HttpSend`: a 200 carrying `body`.
pub fn ok(body: &[u8]) -> HttpOutput<'static> {
    send(200, body)
}

/// A reply to `HttpSend`: a response of `status` carrying `headers` and no
/// body.
pub fn send_with(status: u16, headers: &[(&str, &str)]) -> HttpOutput<'static> {
    HttpOutput::Send(Ok(response(status, headers, b"")))
}

/// A reply to `HttpSend`: the host failed it.
pub fn fail(err: HttpSendError) -> HttpOutput<'static> {
    HttpOutput::Send(Err(err))
}

/// A response of `status` carrying `headers` and `body`.
pub fn response(status: u16, headers: &[(&str, &str)], body: &[u8]) -> HttpResponse {
    HttpResponse {
        status: HttpStatusCode(status),
        version: "HTTP/1.1".into(),
        headers: headers
            .iter()
            .map(|(name, value)| (name.to_lowercase(), String::from(*value)))
            .collect(),
        body: body.to_vec(),
    }
}

/// The wire bytes of `request`, as HTTP/1.1 writes them.
pub fn wire(request: &HttpRequest) -> String {
    let bytes = request.to_http_11_vec().expect("serialisable request");
    String::from_utf8(bytes).expect("UTF-8 request")
}

fn name(ask: &HttpYield) -> String {
    match ask {
        HttpYield::Send(params) => format!("Send({:?})", params.request),
        HttpYield::StreamOpen(params) => format!("StreamOpen({:?})", params.request),
        HttpYield::StreamRead(stream) => format!("StreamRead({stream:?})"),
        HttpYield::StreamClose(stream) => format!("StreamClose({stream:?})"),
        HttpYield::RedirectDecide(params) => format!("RedirectDecide({params:?})"),
    }
}

fn kind(reply: Option<&HttpOutput<'static>>) -> &'static str {
    match reply {
        Some(HttpOutput::Send(_)) => "Send",
        Some(HttpOutput::StreamOpen(_)) => "StreamOpen",
        Some(HttpOutput::StreamRead(_)) => "StreamRead",
        Some(HttpOutput::StreamClose(_)) => "StreamClose",
        Some(HttpOutput::RedirectDecide(_)) => "RedirectDecide",
        _ => "nothing",
    }
}
