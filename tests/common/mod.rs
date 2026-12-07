//! Shared helpers for the offline integration suites.
//!
//! Every Calendar coroutine is a single HTTP exchange. [`exchange`] runs one
//! inside io-http's real layer over a canned response, and returns the
//! request as written on the wire with the coroutine's output, so that
//! the suites assert on the exact bytes a host sends; [`refused`] gives
//! the output of a coroutine failing before it asks anything.
//!
//! Each suite compiles this module on its own and uses a subset of it,
//! so the rest ends up flagged as dead code; suppress the noise at the
//! module level.

#![allow(dead_code)]

use core::fmt::Debug;

use std::{future::Future, pin::pin};

use io_free::{
    buffer::{HostBuffers, ReadBufferNone, ReadBuffers},
    io::Io,
    net::{Handle, Net, NetOutput, NetYield},
    pump::{Pump, PumpState},
};
use io_http::{
    coroutine::Http,
    layer::{HttpLayer, http_layer},
};
use secrecy::SecretString;
use serde::{Serialize, de::DeserializeOwned};

/// The vocabulary token the tests run the coroutines with.
pub const IO: Io<Http> = Io::new();

/// The handle every connection of [`layered`] gets.
const HANDLE: Handle = Handle(0);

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
