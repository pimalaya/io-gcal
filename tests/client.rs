//! # Commands
//!
//! The commands of `GcalRun` and `GcalRunAsync` on test catalogues over a
//! canned net module: what they write, the session lent from command to
//! command, and how their errors read.

mod scripted;

use core::{
    error::Error,
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

use io_free::{
    net::{NetError, connect::NetProfile},
    run::Run,
};
use io_gcal::v3::{
    client::{GcalRun, GcalRunAsync, GcalSession},
    rest::{
        acl::{GcalAccessRole, GcalAclRule, GcalAclScope, GcalAclScopeType},
        calendar_list::GcalCalendarListEntry,
        calendars::{GcalCalendar, clear::gcal_calendar_clear, get::gcal_calendar_get},
        channels::{GcalChannel, GcalChannelType},
        colors::get::gcal_colors_get,
        events::{
            GcalEvent, GcalEventDateTime, GcalSendUpdates, delete::gcal_event_delete,
            list::gcal_event_list,
        },
        freebusy::{GcalFreeBusyRequest, GcalFreeBusyRequestItem},
    },
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};
use io_http::{coroutine::HttpSendError, rfc9112::send::Http11SendError};

use crate::scripted::*;

/// A blocking catalogue whose net module serves canned responses, and
/// the session its commands are lent.
struct Scripted {
    app: blocking::App<'static>,
    session: GcalSession,
}

/// A catalogue whose network serves the given responses in order.
fn client(responses: Vec<Vec<u8>>) -> Scripted {
    let mut app = blocking::App::new(&());
    app.modules.net.responses.extend(responses);

    Scripted {
        app,
        session: session(),
    }
}

fn session() -> GcalSession {
    let mut session = GcalSession::new(auth());
    session.layer.probe = false;
    session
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

/// The requests the catalogue wrote, one after the other.
fn written(client: &mut Scripted) -> String {
    String::from_utf8_lossy(&client.app.modules.net.written).into_owned()
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());

    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

fn assert_send<T: Send>(_: T) {}

#[test]
fn walks_the_calendar_list() {
    let mut client = client(vec![
        json_response("200 OK", r#"{"items":[{"id":"primary","primary":true}]}"#),
        json_response("200 OK", r#"{"id":"primary","summary":"Jane"}"#),
    ]);

    let listed = client
        .app
        .gcal_calendar_list_entry_list(&mut client.session, &Default::default())
        .expect("calendar list list");
    assert_eq!(listed.items.len(), 1);

    let entry = client
        .app
        .gcal_calendar_list_entry_get(&mut client.session, "primary")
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

    client
        .app
        .gcal_calendar_insert(&mut client.session, &created)
        .expect("calendar insert");
    client
        .app
        .gcal_calendar_get(&mut client.session, "cal-1")
        .expect("calendar get");
    client
        .app
        .gcal_calendar_update(&mut client.session, "cal-1", &created)
        .expect("calendar update");
    client
        .app
        .gcal_calendar_patch(&mut client.session, "cal-1", &created)
        .expect("calendar patch");
    client
        .app
        .gcal_calendar_clear(&mut client.session, "cal-1")
        .expect("calendar clear");
    client
        .app
        .gcal_calendar_delete(&mut client.session, "cal-1")
        .expect("calendar delete");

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
        .app
        .gcal_event_insert(
            &mut client.session,
            "primary",
            &event_body,
            &Default::default(),
        )
        .expect("event insert");
    client
        .app
        .gcal_event_get(&mut client.session, "primary", "ev1", None, None)
        .expect("event get");
    client
        .app
        .gcal_event_patch(
            &mut client.session,
            "primary",
            "ev1",
            &event_body,
            &Default::default(),
            None,
        )
        .expect("event patch");
    client
        .app
        .gcal_event_list(&mut client.session, "primary", &Default::default())
        .expect("events list");
    client
        .app
        .gcal_event_instance_list(&mut client.session, "primary", "ev1", &Default::default())
        .expect("event instances");
    client
        .app
        .gcal_event_move(
            &mut client.session,
            "primary",
            "ev1",
            "other@example.org",
            None,
        )
        .expect("event move");
    client
        .app
        .gcal_event_quick_add(
            &mut client.session,
            "primary",
            "Lunch tomorrow 12pm",
            Some(GcalSendUpdates::None),
        )
        .expect("event quick add");
    client
        .app
        .gcal_event_delete(&mut client.session, "primary", "ev1", None, None)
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

    assert_eq!(
        client
            .app
            .gcal_colors_get(&mut client.session)
            .expect("colors get")
            .event
            .len(),
        1
    );
    assert_eq!(
        client
            .app
            .gcal_setting_list(&mut client.session, &Default::default())
            .expect("settings list")
            .items
            .len(),
        1
    );
    assert_eq!(
        client
            .app
            .gcal_setting_get(&mut client.session, "timezone")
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
            .app
            .gcal_free_busy_query(&mut client.session, &request)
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
        .app
        .gcal_event_watch(
            &mut client.session,
            "primary",
            &channel,
            &Default::default(),
        )
        .expect("events watch");
    assert_eq!(opened.resource_id.as_deref(), Some("res-1"));

    client
        .app
        .gcal_channel_stop(&mut client.session, &opened)
        .expect("channel stop");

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
        .app
        .gcal_acl_rule_list(&mut client.session, "primary", &Default::default())
        .expect("acl list");
    assert_eq!(listed.items.len(), 1);

    client
        .app
        .gcal_acl_rule_get(&mut client.session, "primary", "user:jane@example.org")
        .expect("acl rule get");
    client
        .app
        .gcal_acl_rule_delete(&mut client.session, "primary", "user:jane@example.org")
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
        .app
        .gcal_calendar_list_entry_insert(&mut client.session, &entry, Some(true))
        .expect("calendar list entry insert");
    client
        .app
        .gcal_calendar_list_entry_update(&mut client.session, "cal-1", &entry, None)
        .expect("calendar list entry update");
    client
        .app
        .gcal_calendar_list_entry_patch(&mut client.session, "cal-1", &entry, Some(false))
        .expect("calendar list entry patch");
    client
        .app
        .gcal_calendar_list_entry_delete(&mut client.session, "cal-1")
        .expect("calendar list entry delete");
    client
        .app
        .gcal_calendar_list_entry_watch(&mut client.session, &channel(), &Default::default())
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
        .app
        .gcal_acl_rule_insert(&mut client.session, "primary", &rule, Some(false))
        .expect("acl rule insert");
    client
        .app
        .gcal_acl_rule_update(&mut client.session, "primary", "default", &rule, None)
        .expect("acl rule update");
    client
        .app
        .gcal_acl_rule_patch(&mut client.session, "primary", "default", &rule, Some(true))
        .expect("acl rule patch");
    client
        .app
        .gcal_acl_rule_watch(
            &mut client.session,
            "primary",
            &channel(),
            &Default::default(),
        )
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
        .app
        .gcal_event_update(
            &mut client.session,
            "primary",
            "ev1",
            &event,
            &Default::default(),
            None,
        )
        .expect("event update");
    client
        .app
        .gcal_event_import(&mut client.session, "primary", &event, &Default::default())
        .expect("event import");
    client
        .app
        .gcal_setting_watch(&mut client.session, &channel(), &Default::default())
        .expect("settings watch");
    client
        .app
        .gcal_calendar_transfer_ownership(&mut client.session, "cal-1", "new@example.org", true)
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

    let Err(err) = client.app.gcal_calendar_get(&mut client.session, "missing") else {
        panic!("expected an API error");
    };

    assert!(err.status() == Some(404), "got: {err}");
    assert!(err.http_send_error().is_none(), "got: {err:?}");
}

/// A network failing under a method reads as an exchange failure, which
/// a caller tells from a refusal of the API.
#[test]
fn surfaces_a_stream_failure() {
    let mut client = client(vec![]);
    client.app.modules.net.failing = true;

    let Err(err) = client.app.gcal_colors_get(&mut client.session) else {
        panic!("expected a network error");
    };

    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "got: {err:?}"
    );
}

/// Commands lent one session share its connection, each writing the
/// session's credential.
#[test]
fn commands_lent_one_session_share_its_connection() {
    let mut client = client(vec![
        json_response("200 OK", r#"{"id":"cal-1"}"#),
        json_response("200 OK", r#"{"id":"cal-2"}"#),
    ]);

    client
        .app
        .gcal_calendar_get(&mut client.session, "cal-1")
        .unwrap();
    client
        .app
        .gcal_calendar_get(&mut client.session, "cal-2")
        .unwrap();

    assert_eq!(client.app.modules.net.connects.len(), 1);

    let requests = split_requests(&client.app.modules.net.written);
    assert_eq!(requests.len(), 2);

    for request in requests {
        assert!(
            request.contains("Authorization: Bearer fake-token\r\n"),
            "{request}"
        );
    }
}

/// Every request connects with the session's profile, whatever profile
/// its coroutine asked.
#[test]
fn a_command_connects_with_the_session_profile() {
    let mut client = client(vec![json_response("200 OK", r#"{"kind":"x"}"#)]);
    client.session.profile = NetProfile(3);

    client.app.gcal_colors_get(&mut client.session).unwrap();

    let [connect] = client.app.modules.net.connects.try_into().unwrap();
    assert_eq!(connect.profile, NetProfile(3));
}

#[test]
fn a_refused_argument_opens_nothing() {
    let mut client = client(vec![]);

    let err = client
        .app
        .gcal_calendar_get(&mut client.session, "..")
        .unwrap_err();

    assert!(matches!(err, GcalSendError::InvalidRequest(_)), "{err:?}");
    assert!(client.app.modules.net.connects.is_empty());
}

/// A request no command covers runs through the session, its
/// credential the one the caller put in it.
#[test]
fn a_raw_request_runs_through_the_session() {
    let mut client = client(vec![json_response("200 OK", r#"{"items":[]}"#)]);
    let url = gcal_api_url(&["users", "me", "calendarList"]).unwrap();

    let Scripted { app, session } = &mut client;
    let calendars = app.run(|io| {
        session.run(io, async move |http, auth| {
            let request = gcal_request(auth, "GET", url)?;
            gcal_send::<_, serde_json::Value>(http, request).await
        })
    });

    assert_eq!(calendars.unwrap(), serde_json::json!({ "items": [] }));

    let requests = written(&mut client);
    let head = "GET /calendar/v3/users/me/calendarList HTTP/1.1\r\n";
    assert!(requests.starts_with(head), "{requests}");
}

#[test]
fn a_command_runs_on_an_async_catalogue() {
    let mut app = futures::App::new(&());
    app.modules
        .net
        .responses
        .push_back(json_response("200 OK", r#"{"id":"ev1"}"#));
    let mut session = session();

    let event = app.gcal_event_get(&mut session, "primary", "ev1", None, None);
    let event = block_on(event).unwrap();

    assert_eq!(event.id.as_deref(), Some("ev1"));
}

/// The futures of the async commands move onto a spawned task.
#[test]
fn async_commands_are_send() {
    let mut app = futures::App::new(&());
    let mut session = session();

    assert_send(app.gcal_calendar_list_entry_list(&mut session, &Default::default()));
    assert_send(app.gcal_event_list(&mut session, "primary", &Default::default()));
    assert_send(app.gcal_event_patch(
        &mut session,
        "primary",
        "ev1",
        &Default::default(),
        &Default::default(),
        Some("\"e\""),
    ));
    assert_send(app.gcal_event_watch(
        &mut session,
        "primary",
        &Default::default(),
        &Default::default(),
    ));
    assert_send(app.gcal_free_busy_query(&mut session, &Default::default()));
}

/// The `Debug` of a session shows no credential.
#[test]
fn session_debug_hides_its_credential() {
    let debug = format!("{:?}", session());

    assert!(debug.contains("GcalSession"), "got: {debug}");
    assert!(!debug.contains("fake-token"), "got: {debug}");
}

/// The same network failure reads the same whatever the coroutine, and a
/// failure of the Calendar API's own reads as none.
#[test]
fn http_send_error_tells_the_network_from_a_refusal() {
    let auth = auth();

    let connect = fail(HttpSendError::Connect(NetError::TimedOut));
    let params = Default::default();
    let list = gcal_event_list(IO, &auth, "primary", &params);
    let err = script(list, vec![connect]).output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Connect(_))),
        "{err:?}"
    );

    let lost = fail(HttpSendError::Net(NetError::Eof));
    let delete = gcal_event_delete(IO, &auth, "primary", "ev1", None, None);
    let err = script(delete, vec![lost]).output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Net(_))),
        "{err:?}"
    );

    let cut = fail(HttpSendError::Send(Http11SendError::Eof));
    let clear = gcal_calendar_clear(IO, &auth, "primary");
    let err = script(clear, vec![cut]).output.unwrap_err();
    assert!(
        matches!(err.http_send_error(), Some(HttpSendError::Send(_))),
        "{err:?}"
    );

    let refused = fail(HttpSendError::UrlMissingHost);
    let get = gcal_calendar_get(IO, &auth, "primary");
    let err = script(get, vec![refused]).output.unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");

    let colors = gcal_colors_get(IO, &auth);
    let err = script(colors, vec![send(403, b"")]).output.unwrap_err();
    assert!(err.http_send_error().is_none(), "{err:?}");
    assert_eq!(err.status(), Some(403), "{err:?}");
}

/// Each message of an error's chain says its own level only: none
/// repeats the message of a source below it, which a caller prints
/// by walking `source()`.
#[test]
fn no_error_message_repeats_its_source() {
    let json = || serde_json::from_str::<u8>("x").unwrap_err();
    let lost = || HttpSendError::Connect(NetError::Eof);
    let url = || url::Url::parse("no scheme").unwrap_err();

    let errors: Vec<Box<dyn Error>> = vec![
        Box::new(GcalSendError::Send(lost())),
        Box::new(GcalSendError::SerializeRequest(json())),
        Box::new(GcalSendError::ParseResponse(json())),
        Box::new(GcalSendError::ParseUrl(url())),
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
