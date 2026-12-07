//! # Client surfaces
//!
//! The client trait pair: its methods run over a scripted implementor
//! answering each request inside io-http's real layer with canned HTTP
//! responses, or with canned replies of the scripted host, plus the error
//! paths a real network can take, and the std client's redacting `Debug`.

mod scripted;

use core::{future::Future, mem, pin::pin};

use std::collections::VecDeque;

use io_free::{
    buffer::{HostBuffers, ReadBuffers},
    io::Io,
    net::{Handle, Net, NetError, NetOutput, NetRead, NetYield},
    pump::{Pump, PumpState},
};
use io_gcal::v3::{
    client::{GcalClient, GcalClientAsync, error::GcalClientError},
    rest::{
        acl::{GcalAccessRole, GcalAclRule, GcalAclScope, GcalAclScopeType},
        calendar_list::GcalCalendarListEntry,
        calendars::GcalCalendar,
        channels::{GcalChannel, GcalChannelType},
        events::{GcalEvent, GcalEventDateTime, GcalSendUpdates},
        freebusy::{GcalFreeBusyRequest, GcalFreeBusyRequestItem},
    },
    send::{GcalSendError, gcal_api_url, gcal_request},
};
use io_http::{
    client::HttpClientError,
    coroutine::{HttpOutput, HttpSendError},
    layer::{HttpLayer, http_layer},
    rfc9112::send::Http11SendError,
};
use secrecy::SecretString;

use crate::scripted::*;

/// Client whose network replays canned HTTP responses: each read serves
/// the next response whole, each run records the bytes it wrote as one
/// request, so a test asserts on the requests the methods produced.
struct Scripted {
    responses: VecDeque<Vec<u8>>,
    requests: Vec<String>,
    failing: bool,
    http_auth: SecretString,
}

impl Scripted {
    fn new(responses: impl IntoIterator<Item = Vec<u8>>) -> Self {
        Self {
            responses: responses.into_iter().collect(),
            requests: Vec::new(),
            failing: false,
            http_auth: auth(),
        }
    }

    /// A client whose network fails every read.
    fn failing() -> Self {
        Self {
            failing: true,
            ..Self::new([])
        }
    }
}

impl GcalClient for Scripted {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GcalClientError>
    where
        F: Future<Output = Result<T, E>>,
        GcalClientError: From<E>,
    {
        let inner = pin!(coroutine);
        let mut layer = HttpLayer::default();
        layer.probe = false;
        let outer = pin!(http_layer(Io::<Net>::new(), inner, &mut layer));
        let mut buffers = ReadBuffers::new(64, 64 * 1024);
        let mut pump = Pump::<Net, _, _>::new(outer, &mut buffers);
        let mut written = Vec::new();

        let output = loop {
            let (request, mut answer) = match pump.resume() {
                PumpState::Yielded { request, answer } => (request, answer),
                PumpState::Complete(output) => break output,
            };

            match request {
                NetYield::Connect(_) => answer.reply(NetOutput::Connect(Ok(Handle(0)))),
                NetYield::TlsUpgrade(_) => answer.reply(NetOutput::TlsUpgrade(Ok(()))),
                NetYield::Write((_, bytes)) => {
                    written.extend_from_slice(&bytes);
                    answer.reply(NetOutput::Write(Ok(())));
                }
                NetYield::Close(handle) => {
                    answer.buffers().remove(handle);
                    answer.reply(NetOutput::Close(Ok(())));
                }
                NetYield::Read(_) if self.failing => {
                    answer.fail::<NetRead>(NetError::Eof);
                }
                NetYield::Read((handle, _)) => {
                    let response = self.responses.pop_front().unwrap_or_default();
                    let mut rest = response.as_slice();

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

        self.requests
            .push(String::from_utf8_lossy(&written).into_owned());

        Ok(output?)
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }
}

/// Client whose network serves the given responses in order.
fn client(responses: Vec<Vec<u8>>) -> Scripted {
    Scripted::new(responses)
}

/// A channel good enough for the watch methods to accept.
fn channel() -> GcalChannel {
    GcalChannel {
        id: Some(String::from("chan-1")),
        channel_type: Some(GcalChannelType::WebHook),
        address: Some(String::from("https://hook.example.org/gcal")),
        ..Default::default()
    }
}

/// The requests the client wrote, one after the other.
fn written(client: &mut Scripted) -> String {
    client.requests.concat()
}

#[test]
fn walks_the_calendar_list() {
    let mut client = client(vec![
        json_response("200 OK", r#"{"items":[{"id":"primary","primary":true}]}"#),
        json_response("200 OK", r#"{"id":"primary","summary":"Jane"}"#),
    ]);

    let listed = client
        .calendar_list_entry_list(&Default::default())
        .expect("calendar list list");
    assert_eq!(listed.items.len(), 1);

    let entry = client
        .calendar_list_entry_get("primary")
        .expect("calendar list entry get");
    assert_eq!(entry.summary.as_deref(), Some("Jane"));

    let requests = written(&mut client);
    assert!(
        requests.contains("GET /calendar/v3/users/me/calendarList HTTP/1.1"),
        "got: {requests}"
    );
    assert!(
        requests.contains("GET /calendar/v3/users/me/calendarList/primary HTTP/1.1"),
        "got: {requests}"
    );
}

#[test]
fn walks_a_calendar_lifecycle() {
    let calendar = r#"{"id":"cal-1","summary":"Team"}"#;
    let mut client = client(vec![
        json_response("200 OK", calendar),
        json_response("200 OK", calendar),
        json_response("200 OK", calendar),
        json_response("200 OK", calendar),
        empty_response("204 No Content"),
        empty_response("204 No Content"),
    ]);

    let created = GcalCalendar {
        summary: Some(String::from("Team")),
        ..Default::default()
    };

    client.calendar_insert(&created).expect("calendar insert");
    client.calendar_get("cal-1").expect("calendar get");
    client
        .calendar_update("cal-1", &created)
        .expect("calendar update");
    client
        .calendar_patch("cal-1", &created)
        .expect("calendar patch");
    client.calendar_clear("cal-1").expect("calendar clear");
    client.calendar_delete("cal-1").expect("calendar delete");

    let requests = written(&mut client);
    assert!(requests.contains("POST /calendar/v3/calendars HTTP/1.1"));
    assert!(requests.contains("GET /calendar/v3/calendars/cal-1 HTTP/1.1"));
    assert!(requests.contains("PUT /calendar/v3/calendars/cal-1 HTTP/1.1"));
    assert!(requests.contains("PATCH /calendar/v3/calendars/cal-1 HTTP/1.1"));
    assert!(requests.contains("POST /calendar/v3/calendars/cal-1/clear HTTP/1.1"));
    assert!(requests.contains("DELETE /calendar/v3/calendars/cal-1 HTTP/1.1"));
}

#[test]
fn walks_an_event_lifecycle() {
    let event = r#"{"id":"ev1","summary":"Review"}"#;
    let mut client = client(vec![
        json_response("200 OK", event),
        json_response("200 OK", event),
        json_response("200 OK", event),
        json_response("200 OK", r#"{"items":[{"id":"ev1"}]}"#),
        json_response("200 OK", r#"{"items":[{"id":"ev1_20260811"}]}"#),
        json_response("200 OK", event),
        json_response("200 OK", event),
        empty_response("204 No Content"),
    ]);

    let event_body = GcalEvent {
        summary: Some(String::from("Review")),
        start: Some(GcalEventDateTime {
            date_time: Some(String::from("2026-08-11T10:00:00Z")),
            ..Default::default()
        }),
        end: Some(GcalEventDateTime {
            date_time: Some(String::from("2026-08-11T11:00:00Z")),
            ..Default::default()
        }),
        ..Default::default()
    };

    client
        .event_insert("primary", &event_body, &Default::default())
        .expect("event insert");
    client
        .event_get("primary", "ev1", None, None)
        .expect("event get");
    client
        .event_patch("primary", "ev1", &event_body, &Default::default(), None)
        .expect("event patch");
    client
        .event_list("primary", &Default::default())
        .expect("events list");
    client
        .event_instance_list("primary", "ev1", &Default::default())
        .expect("event instances");
    client
        .event_move("primary", "ev1", "other@example.org", None)
        .expect("event move");
    client
        .event_quick_add(
            "primary",
            "Lunch tomorrow 12pm",
            Some(GcalSendUpdates::None),
        )
        .expect("event quick add");
    client
        .event_delete("primary", "ev1", None, None)
        .expect("event delete");

    let requests = written(&mut client);
    assert!(requests.contains("POST /calendar/v3/calendars/primary/events HTTP/1.1"));
    assert!(requests.contains("GET /calendar/v3/calendars/primary/events/ev1 HTTP/1.1"));
    assert!(requests.contains("PATCH /calendar/v3/calendars/primary/events/ev1 HTTP/1.1"));
    assert!(requests.contains("GET /calendar/v3/calendars/primary/events HTTP/1.1"));
    assert!(requests.contains("/events/ev1/instances HTTP/1.1"));
    assert!(requests.contains("/events/ev1/move?destination=other%40example.org HTTP/1.1"));
    assert!(requests.contains("/events/quickAdd?text=Lunch+tomorrow+12pm&sendUpdates=none"));
    assert!(requests.contains("DELETE /calendar/v3/calendars/primary/events/ev1 HTTP/1.1"));
}

#[test]
fn reads_the_account_wide_resources() {
    let mut client = client(vec![
        json_response("200 OK", r##"{"event":{"1":{"background":"#a4bdfc"}}}"##),
        json_response("200 OK", r#"{"items":[{"id":"timezone","value":"UTC"}]}"#),
        json_response("200 OK", r#"{"id":"timezone","value":"UTC"}"#),
        json_response("200 OK", r#"{"calendars":{"primary":{"busy":[]}}}"#),
    ]);

    assert_eq!(client.colors_get().expect("colors get").event.len(), 1);
    assert_eq!(
        client
            .setting_list(&Default::default())
            .expect("settings list")
            .items
            .len(),
        1
    );
    assert_eq!(
        client
            .setting_get("timezone")
            .expect("setting get")
            .value
            .as_deref(),
        Some("UTC")
    );

    let request = GcalFreeBusyRequest {
        time_min: Some(String::from("2026-08-01T00:00:00Z")),
        time_max: Some(String::from("2026-08-02T00:00:00Z")),
        items: vec![GcalFreeBusyRequestItem {
            id: Some(String::from("primary")),
        }],
        ..Default::default()
    };
    assert!(
        client
            .free_busy_query(&request)
            .expect("free/busy query")
            .calendars
            .contains_key("primary")
    );
}

#[test]
fn opens_and_closes_a_notification_channel() {
    let mut client = client(vec![
        json_response("200 OK", r#"{"id":"chan-1","resourceId":"res-1"}"#),
        empty_response("204 No Content"),
    ]);

    let channel = GcalChannel {
        id: Some(String::from("chan-1")),
        channel_type: Some(GcalChannelType::WebHook),
        address: Some(String::from("https://hook.example.org/gcal")),
        ..Default::default()
    };

    let opened = client
        .event_watch("primary", &channel, &Default::default())
        .expect("events watch");
    assert_eq!(opened.resource_id.as_deref(), Some("res-1"));

    client.channel_stop(&opened).expect("channel stop");

    let requests = written(&mut client);
    assert!(requests.contains("POST /calendar/v3/calendars/primary/events/watch HTTP/1.1"));
    assert!(requests.contains("POST /calendar/v3/channels/stop HTTP/1.1"));
}

#[test]
fn manages_the_sharing_of_a_calendar() {
    let mut client = client(vec![
        json_response("200 OK", r#"{"items":[{"id":"user:jane@example.org"}]}"#),
        json_response(
            "200 OK",
            r#"{"id":"user:jane@example.org","role":"reader"}"#,
        ),
        empty_response("204 No Content"),
    ]);

    let listed = client
        .acl_rule_list("primary", &Default::default())
        .expect("acl list");
    assert_eq!(listed.items.len(), 1);

    client
        .acl_rule_get("primary", "user:jane@example.org")
        .expect("acl rule get");
    client
        .acl_rule_delete("primary", "user:jane@example.org")
        .expect("acl rule delete");

    let requests = written(&mut client);
    assert!(requests.contains("GET /calendar/v3/calendars/primary/acl HTTP/1.1"));
    assert!(requests.contains("DELETE /calendar/v3/calendars/primary/acl/user:jane@example.org"));
}

#[test]
fn writes_the_calendar_list() {
    let entry_body = r#"{"id":"cal-1","summaryOverride":"Mine"}"#;
    let mut client = client(vec![
        json_response("200 OK", entry_body),
        json_response("200 OK", entry_body),
        json_response("200 OK", entry_body),
        empty_response("204 No Content"),
        json_response("200 OK", r#"{"id":"chan-1","resourceId":"res-1"}"#),
    ]);

    let entry = GcalCalendarListEntry {
        id: Some(String::from("cal-1")),
        summary_override: Some(String::from("Mine")),
        ..Default::default()
    };

    client
        .calendar_list_entry_insert(&entry, Some(true))
        .expect("calendar list entry insert");
    client
        .calendar_list_entry_update("cal-1", &entry, None)
        .expect("calendar list entry update");
    client
        .calendar_list_entry_patch("cal-1", &entry, Some(false))
        .expect("calendar list entry patch");
    client
        .calendar_list_entry_delete("cal-1")
        .expect("calendar list entry delete");
    client
        .calendar_list_entry_watch(&channel(), &Default::default())
        .expect("calendar list watch");

    let requests = written(&mut client);
    assert!(requests.contains("POST /calendar/v3/users/me/calendarList?colorRgbFormat=true"));
    assert!(requests.contains("PUT /calendar/v3/users/me/calendarList/cal-1 HTTP/1.1"));
    assert!(
        requests.contains("PATCH /calendar/v3/users/me/calendarList/cal-1?colorRgbFormat=false")
    );
    assert!(requests.contains("DELETE /calendar/v3/users/me/calendarList/cal-1 HTTP/1.1"));
    assert!(requests.contains("POST /calendar/v3/users/me/calendarList/watch HTTP/1.1"));
}

#[test]
fn writes_the_sharing_of_a_calendar() {
    let rule_body = r#"{"id":"user:jane@example.org","role":"reader"}"#;
    let mut client = client(vec![
        json_response("200 OK", rule_body),
        json_response("200 OK", rule_body),
        json_response("200 OK", rule_body),
        json_response("200 OK", r#"{"id":"chan-1","resourceId":"res-1"}"#),
    ]);

    let rule = GcalAclRule {
        role: Some(GcalAccessRole::Reader),
        scope: Some(GcalAclScope {
            scope_type: Some(GcalAclScopeType::Default),
            value: None,
        }),
        ..Default::default()
    };

    client
        .acl_rule_insert("primary", &rule, Some(false))
        .expect("acl rule insert");
    client
        .acl_rule_update("primary", "default", &rule, None)
        .expect("acl rule update");
    client
        .acl_rule_patch("primary", "default", &rule, Some(true))
        .expect("acl rule patch");
    client
        .acl_rule_watch("primary", &channel(), &Default::default())
        .expect("acl watch");

    let requests = written(&mut client);
    assert!(requests.contains("POST /calendar/v3/calendars/primary/acl?sendNotifications=false"));
    assert!(requests.contains("PUT /calendar/v3/calendars/primary/acl/default HTTP/1.1"));
    assert!(
        requests
            .contains("PATCH /calendar/v3/calendars/primary/acl/default?sendNotifications=true")
    );
    assert!(requests.contains("POST /calendar/v3/calendars/primary/acl/watch HTTP/1.1"));
}

#[test]
fn covers_the_remaining_verbs() {
    let event_body = r#"{"id":"ev1"}"#;
    let mut client = client(vec![
        json_response("200 OK", event_body),
        json_response("200 OK", event_body),
        json_response("200 OK", r#"{"id":"chan-1","resourceId":"res-1"}"#),
        empty_response("204 No Content"),
    ]);

    let event = GcalEvent {
        ical_uid: Some(String::from("imported@example.org")),
        start: Some(GcalEventDateTime {
            date_time: Some(String::from("2026-08-11T10:00:00Z")),
            ..Default::default()
        }),
        end: Some(GcalEventDateTime {
            date_time: Some(String::from("2026-08-11T11:00:00Z")),
            ..Default::default()
        }),
        ..Default::default()
    };

    client
        .event_update("primary", "ev1", &event, &Default::default(), None)
        .expect("event update");
    client
        .event_import("primary", &event, &Default::default())
        .expect("event import");
    client
        .setting_watch(&channel(), &Default::default())
        .expect("settings watch");
    client
        .calendar_transfer_ownership("cal-1", "new@example.org", true)
        .expect("calendar transfer ownership");

    let requests = written(&mut client);
    assert!(requests.contains("PUT /calendar/v3/calendars/primary/events/ev1 HTTP/1.1"));
    assert!(requests.contains("POST /calendar/v3/calendars/primary/events/import HTTP/1.1"));
    assert!(requests.contains("POST /calendar/v3/users/me/settings/watch HTTP/1.1"));
    assert!(
        requests.contains(
            "POST /calendar/v3/calendars/cal-1/transferOwnership?newDataOwner=new%40example.org&useAdminAccess=true"
        )
    );
}

#[test]
fn surfaces_an_api_error() {
    let body = r#"{"error":{"code":404,"message":"Not Found"}}"#;
    let mut client = client(vec![json_response("404 Not Found", body)]);

    let Err(err) = client.calendar_get("missing") else {
        panic!("expected an API error");
    };

    assert!(
        matches!(&err, GcalClientError::Send(send) if send.status() == Some(404)),
        "got: {err}"
    );
    assert!(err.http_send_error().is_none(), "got: {err:?}");
}

/// A network failing under a method reads as an exchange failure, which
/// a caller tells from a refusal of the API.
#[test]
fn surfaces_a_stream_failure() {
    let mut client = Scripted::failing();

    let Err(err) = client.colors_get() else {
        panic!("expected a network error");
    };

    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "got: {err:?}"
    );
}

#[cfg(feature = "std")]
#[test]
fn keeps_the_token_out_of_its_debug_output() {
    use io_gcal::v3::client::std::GcalClientStd;

    let client = GcalClientStd::new(auth(), Default::default());
    let debug = format!("{client:?}");

    assert!(debug.contains("GcalClientStd"), "got: {debug}");
    assert!(!debug.contains("fake-token"), "got: {debug}");
}

/// Client of the std tests: no proxy, so the environment cannot divert
/// a loopback connection.
#[cfg(feature = "std")]
fn std_client() -> io_gcal::v3::client::std::GcalClientStd {
    use io_gcal::v3::client::{connect::GcalClientOptions, std::GcalClientStd};
    use pimalaya_stream::proxy::Proxy;

    let opts = GcalClientOptions {
        proxy: Proxy::None,
        ..Default::default()
    };

    GcalClientStd::new(auth(), opts)
}

/// The std client runs a coroutine over a real connection: `raw` takes
/// any URL, so a loopback server sees the request line and the
/// credential, and its answer comes back parsed.
#[cfg(feature = "std")]
#[test]
fn std_client_runs_raw_over_loopback() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use io_gcal::v3::send::gcal_request;
    use url::Url;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let server = thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 4096];

        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = sock.read(&mut buf).unwrap();
            assert!(n > 0, "connection closed mid-request");
            req.extend_from_slice(&buf[..n]);
        }

        let body = r#"{"items":[]}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(reply.as_bytes()).unwrap();
        String::from_utf8_lossy(&req).into_owned()
    });

    let mut client = std_client();
    let url = format!("http://127.0.0.1:{port}/calendar/v3/users/me/calendarList");
    let url = Url::parse(&url).unwrap();
    let request = gcal_request(client.http_auth(), "GET", url).unwrap();
    let out: serde_json::Value = client.raw(request).unwrap();

    assert_eq!(out, serde_json::json!({"items": []}));

    let req = server.join().unwrap();

    assert!(
        req.starts_with("GET /calendar/v3/users/me/calendarList HTTP/1.1\r\n"),
        "got: {req}"
    );
    assert!(
        req.contains("Authorization: Bearer fake-token\r\n"),
        "got: {req}"
    );
}

/// A port nobody listens on fails the std client before any byte of the
/// request is written: a connect error, never a network one.
#[cfg(feature = "std")]
#[test]
fn std_client_connect_failure_is_a_send_error() {
    use std::net::TcpListener;

    use io_gcal::v3::send::gcal_request;
    use url::Url;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let mut client = std_client();
    let url = Url::parse(&format!("http://127.0.0.1:{port}/x")).unwrap();
    let request = gcal_request(client.http_auth(), "GET", url).unwrap();
    let err = client.raw::<serde_json::Value>(request).unwrap_err();

    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "got: {err:?}"
    );
}

/// A client answering each request with the next canned reply, and
/// keeping the request lines it was asked.
struct Canned {
    replies: Vec<HttpOutput<'static>>,
    lines: Vec<String>,
    http_auth: SecretString,
}

impl Canned {
    fn new(replies: Vec<HttpOutput<'static>>) -> Self {
        Self {
            replies,
            lines: Vec::new(),
            http_auth: SecretString::from("Bearer fake-token"),
        }
    }
}

impl GcalClient for Canned {
    fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GcalClientError>
    where
        F: Future<Output = Result<T, E>>,
        GcalClientError: From<E>,
    {
        let run = script(coroutine, mem::take(&mut self.replies));

        for request in run.requests() {
            self.lines
                .extend(wire(request).lines().next().map(str::to_owned));
        }

        Ok(run.output?)
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }
}

/// A method runs its coroutine over the implementor, with the
/// credential of the client.
#[test]
fn a_method_runs_over_the_implementor() {
    let mut client = Canned::new(vec![ok(br#"{"id":"ev1"}"#)]);
    let event = client.event_get("primary", "ev1", None, None).unwrap();

    assert_eq!(event.id.as_deref(), Some("ev1"));
    assert_eq!(
        client.lines,
        ["GET /calendar/v3/calendars/primary/events/ev1 HTTP/1.1"]
    );
}

/// An async client whose transport is never reached.
struct Detached {
    http_auth: SecretString,
}

impl GcalClientAsync for Detached {
    async fn run<F, T, E>(&mut self, coroutine: F) -> Result<T, GcalClientError>
    where
        F: Future<Output = Result<T, E>> + Send,
        T: Send,
        E: Send,
        GcalClientError: From<E>,
    {
        drop(coroutine);
        let err = GcalSendError::InvalidRequest("detached".into());
        Err(GcalClientError::Send(err))
    }

    fn http_auth(&self) -> &SecretString {
        &self.http_auth
    }
}

fn assert_send<T: Send>(_: T) {}

/// The futures of the async twin move onto a spawned task.
#[test]
fn async_methods_are_send() {
    let mut client = Detached {
        http_auth: SecretString::from("Bearer fake-token"),
    };

    assert_send(client.calendar_list_entry_list(&Default::default()));
    assert_send(client.event_list("primary", &Default::default()));
    assert_send(client.event_patch(
        "primary",
        "ev1",
        &Default::default(),
        &Default::default(),
        Some("\"e\""),
    ));
    assert_send(client.event_watch("primary", &Default::default(), &Default::default()));
    assert_send(client.free_busy_query(&Default::default()));
    assert_send(
        client.raw::<serde_json::Value>(
            gcal_request(
                &SecretString::from("Bearer t"),
                "GET",
                gcal_api_url(&["colors"]).unwrap(),
            )
            .unwrap(),
        ),
    );
}

/// The same network failure reads the same whatever the method, and a
/// failure of the Calendar API's own reads as none.
#[test]
fn http_send_error_tells_the_network_from_a_refusal() {
    let connect = fail(HttpSendError::Connect(NetError::TimedOut));
    let mut client = Canned::new(vec![connect]);
    let err = client.event_list("primary", &Default::default());
    let err = err.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "{err:?}"
    );

    let lost = fail(HttpSendError::Net(NetError::Eof));
    let mut client = Canned::new(vec![lost]);
    let err = client
        .event_delete("primary", "ev1", None, None)
        .unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "{err:?}"
    );

    let cut = fail(HttpSendError::Send(Http11SendError::Eof));
    let mut client = Canned::new(vec![cut]);
    let err = client.calendar_clear("primary").unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Send(_))),
        "{err:?}"
    );

    let refused = fail(HttpSendError::UrlMissingHost);
    let mut client = Canned::new(vec![refused]);
    let err = client.calendar_get("primary").unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");

    let mut client = Canned::new(vec![send(403, b"")]);
    let err = client.colors_get().unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");
    assert!(
        matches!(&err, GcalClientError::Send(err) if err.status() == Some(403)),
        "{err:?}"
    );

    let transport = HttpClientError::Send(HttpSendError::Net(NetError::Interrupted));
    let err = GcalClientError::Transport(Box::new(transport));
    assert!(matches!(
        err.http_send_error(),
        Some(HttpSendError::Net(NetError::Interrupted))
    ));
}

/// The passthrough sends the request as it is, its credential the one
/// the caller put in it.
#[test]
fn raw_sends_the_request_as_it_is() {
    let mut client = Canned::new(vec![ok(br#"{"items":[]}"#)]);
    let url = gcal_api_url(&["users", "me", "calendarList"]).unwrap();
    let request = gcal_request(client.http_auth(), "GET", url).unwrap();
    let calendars: serde_json::Value = client.raw(request).unwrap();

    assert_eq!(calendars, serde_json::json!({ "items": [] }));
    assert_eq!(
        client.lines,
        ["GET /calendar/v3/users/me/calendarList HTTP/1.1"]
    );
}

/// The std client offers `http/1.1` through ALPN unless the options
/// name protocols of their own, which replace it, and reads at 60 s
/// by default.
#[cfg(feature = "std")]
#[test]
fn std_client_offers_http11_unless_the_options_name_protocols() {
    use core::time::Duration;

    use io_gcal::v3::client::{connect::GcalClientOptions, std::GcalClientStd};

    let auth = SecretString::from("Bearer t");
    let mut client = GcalClientStd::new(auth.clone(), Default::default());
    assert_eq!(client.http().layer().alpn, ["http/1.1"]);
    assert_eq!(client.http().read_timeout, Some(Duration::from_secs(60)));

    let mut opts = GcalClientOptions::default();
    opts.tls.rustls.alpn = vec!["h2".to_string()];
    opts.read_timeout = None;
    let mut client = GcalClientStd::new(auth, opts);
    assert_eq!(client.http().layer().alpn, ["h2"]);
    assert_eq!(client.http().read_timeout, None);
}

/// Each message of an error's chain says its own level only: none
/// repeats the message of a source below it, which a caller prints
/// by walking `source()`.
#[test]
fn no_error_message_repeats_its_source() {
    use core::error::Error;

    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let lost = || HttpSendError::Connect(NetError::Eof);
    let url = || url::Url::parse("no scheme").unwrap_err();

    let errors: Vec<Box<dyn Error>> = vec![
        Box::new(GcalSendError::Send(lost())),
        Box::new(GcalSendError::SerializeRequest(json())),
        Box::new(GcalSendError::ParseResponse(json())),
        Box::new(GcalSendError::ParseUrl(url())),
        Box::new(GcalClientError::from(GcalSendError::Send(lost()))),
        Box::new(GcalClientError::Transport(Box::new(HttpClientError::Send(
            lost(),
        )))),
    ];

    for err in errors {
        let top = err.to_string();
        let mut cur = err.source();

        while let Some(source) = cur {
            assert!(
                !top.contains(&source.to_string()),
                "{top:?} repeats {source}"
            );
            cur = source.source();
        }
    }
}
