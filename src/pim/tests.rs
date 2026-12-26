//! # Tests of the io-pim binding
//!
//! The capabilities of [`GcalPimConfig`] resumed in the test's thread over
//! io-net's vocabulary, each request answered by a written response.

use core::{future::Future, mem, pin::pin};

use alloc::{collections::VecDeque, vec};

use io_free::{
    buffer::ReadBuffer,
    pump::{Pump, PumpState},
    vocab,
};
use io_net::{NetAnswer, NetError, NetOutput, NetYield, connect::NetConnectTo};
use io_pim::{calendar::PimEventSearchParams, collection::PimItemSearchParams};
use serde_json::{Value, json};

use crate::pim::*;

vocab! {
    Hand, HandYield, HandOutput {
        Net(group io_net::net_group),
    }
}

const IO: Io<Hand> = Io::new();

/// The path of the events of the calendar `c1`.
const EVENTS: &str = "/calendar/v3/calendars/c1/events";

const CREATE: PimCollectionCreateParams<'static> = PimCollectionCreateParams {
    id: None,
    name: "Work",
    description: None,
    color: None,
};

const KEEP: PimCollectionUpdateParams<'static> = PimCollectionUpdateParams {
    id: "c1",
    name: None,
    description: None,
    color: None,
};

const GET: PimItemGetParams<'static> = PimItemGetParams {
    collection: "c1",
    id: "e1",
};

/// A weekly series cancelling its second occurrence and moving its third.
const SERIES: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\n\
    BEGIN:VEVENT\r\nUID:s@x.org\r\nDTSTAMP:20261101T000000Z\r\n\
    DTSTART:20261102T090000Z\r\nDTEND:20261102T093000Z\r\n\
    RRULE:FREQ=WEEKLY;COUNT=4\r\nEXDATE:20261109T090000Z\r\nSUMMARY:Standup\r\n\
    END:VEVENT\r\nBEGIN:VEVENT\r\nUID:s@x.org\r\nDTSTAMP:20261101T000000Z\r\n\
    RECURRENCE-ID:20261116T090000Z\r\nDTSTART:20261116T100000Z\r\n\
    DTEND:20261116T103000Z\r\nSUMMARY:Standup moved\r\nEND:VEVENT\r\n\
    END:VCALENDAR\r\n";

/// What a run by hand gave.
struct Ran<T> {
    output: T,
    requests: Vec<String>,
    connects: Vec<NetConnectTo>,
    closed: usize,
}

impl<T> Ran<Result<T>> {
    /// The error of a capability expected to fail.
    fn err(self) -> PimError {
        match self.output {
            Ok(_) => panic!("expected a failure"),
            Err(err) => err,
        }
    }

    /// The output of a capability expected to succeed.
    fn ok(self) -> T {
        match self.output {
            Ok(output) => output,
            Err(err) => panic!("{err}: {:?}", err.sources),
        }
    }
}

impl<T> Ran<T> {
    /// The method and the path of each request sent.
    fn lines(&self) -> Vec<String> {
        let line = |request: &String| {
            let line = request.lines().next().unwrap_or_default();
            let line = line.trim_end_matches(" HTTP/1.1");
            line.split('?').next().unwrap_or_default().to_string()
        };
        self.requests.iter().map(line).collect()
    }

    /// The JSON body of the request at `index`.
    fn body(&self, index: usize) -> Value {
        let (_, body) = self.requests[index].split_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap()
    }

    /// The value of the header `name` of the request at `index`.
    fn header(&self, index: usize, name: &str) -> Option<&str> {
        let (head, _) = self.requests[index].split_once("\r\n\r\n").unwrap();
        let mut headers = head.lines().filter_map(|line| line.split_once(": "));
        let (_, value) = headers.find(|(key, _)| key.eq_ignore_ascii_case(name))?;
        Some(value)
    }

    /// Whether the query of the request at `index` holds `pair`.
    fn asks(&self, index: usize, pair: &str) -> bool {
        let line = self.requests[index].lines().next().unwrap_or_default();
        let target = line.split(' ').nth(1).unwrap_or_default();
        let (_, query) = target.split_once('?').unwrap_or_default();
        query.split('&').any(|held| held == pair)
    }
}

/// Runs `coroutine`, each request sent answered the next of `responses`.
/// An idle connection probed is still open.
fn hand<F: Future>(responses: &[Vec<u8>], coroutine: F) -> Ran<F::Output> {
    let coroutine = pin!(coroutine);
    let mut buffer = ReadBuffer::new(1024, 64 * 1024);
    let mut pump = Pump::<Hand, _, _>::new(coroutine, &mut buffer);
    let mut responses = VecDeque::from_iter(responses.iter().cloned());
    let (mut written, mut unread) = (Vec::new(), Vec::new());
    let (mut requests, mut connects) = (Vec::new(), Vec::new());
    let mut closed = 0;

    let output = loop {
        let (request, mut answer) = match pump.resume() {
            PumpState::Yielded { request, answer } => (request, answer),
            PumpState::Complete(output) => break output,
        };

        match request {
            HandYield::Net(NetYield::Connect(to)) => {
                connects.push(to);
                answer.reply(HandOutput::Net(NetOutput::Connect(Ok(Handle(0)))));
            }
            HandYield::Net(NetYield::Write(params)) => {
                written.extend_from_slice(&params.bytes);
                answer.reply(HandOutput::Net(NetOutput::Write(Ok(()))));
            }
            HandYield::Net(NetYield::Read(params)) if params.timeout.is_some() => {
                answer.reply(HandOutput::Net(NetOutput::Read(Err(NetError::TimedOut))));
            }
            HandYield::Net(NetYield::Read(params)) => {
                if unread.is_empty() {
                    let request = mem::take(&mut written);
                    requests.push(String::from_utf8(request).unwrap());
                    unread = responses.pop_front().expect("one request too many");
                }

                let spare = answer.spare(params.handle).expect("read buffer full");
                let len = spare.len().min(unread.len());
                spare[..len].copy_from_slice(&unread[..len]);
                unread.drain(..len);
                answer.filled(params.handle, len);
            }
            HandYield::Net(NetYield::Close(_)) => {
                closed += 1;
                answer.reply(HandOutput::Net(NetOutput::Close(Ok(()))));
            }
            _ => panic!("a binding asks no other request"),
        }
    };

    assert!(responses.is_empty(), "{} never asked", responses.len());
    Ran {
        output,
        requests,
        connects,
        closed,
    }
}

/// A response of `status` carrying `body`.
fn response(status: u16, body: Value) -> Vec<u8> {
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}",
        body.len()
    );
    format!("{head}\r\n\r\n{body}").into_bytes()
}

fn ok(body: Value) -> Vec<u8> {
    response(200, body)
}

fn empty() -> Vec<u8> {
    b"HTTP/1.1 204 X\r\nContent-Length: 0\r\n\r\n".to_vec()
}

/// Google's refusal of a request, for `reason`.
fn refused(status: u16, reason: &str, message: &str) -> Vec<u8> {
    let error = json!({
        "code": status,
        "message": message,
        "errors": [{"reason": reason, "message": message}],
    });
    response(status, json!({ "error": error }))
}

fn config() -> GcalPimConfig {
    GcalPimConfig {
        alpn: vec!["http/1.1".into()],
        profile: NetProfile(7),
    }
}

/// A configuration and the session it opens.
fn account() -> (GcalPimConfig, GcalSession) {
    let config = config();
    let secret = Some(SecretString::from("token"));
    let session = hand(&[], config.session_open(IO, secret)).ok();
    (config, session)
}

/// The event `id`, as Google lists it.
fn single(id: &str) -> Value {
    json!({
        "id": id,
        "etag": format!("\"v-{id}\""),
        "iCalUID": format!("{id}@x.org"),
        "summary": id,
        "start": {"dateTime": "2026-11-02T09:00:00Z"},
        "end": {"dateTime": "2026-11-02T09:30:00Z"},
    })
}

/// The event `id`, repeated each week.
fn weekly(id: &str) -> Value {
    let mut event = single(id);
    event["start"]["timeZone"] = json!("UTC");
    event["end"]["timeZone"] = json!("UTC");
    event["recurrence"] = json!(["RRULE:FREQ=WEEKLY;COUNT=4"]);
    event
}

/// The third occurrence of the series `master`.
fn occurrence(master: &str) -> Value {
    json!({
        "id": format!("{master}_3"),
        "etag": "\"v3\"",
        "iCalUID": format!("{master}@x.org"),
        "recurringEventId": master,
        "originalStartTime": {"dateTime": "2026-11-16T09:00:00Z"},
        "start": {"dateTime": "2026-11-16T09:00:00Z"},
        "end": {"dateTime": "2026-11-16T09:30:00Z"},
    })
}

/// A page of events, `next` leading to the one after it.
fn page(items: &[Value], next: Option<&str>) -> Vec<u8> {
    ok(json!({"items": items, "nextPageToken": next}))
}

/// The iCalendar of an event holding `lines`.
fn ical(lines: &str) -> String {
    let times = "DTSTART:20261102T090000Z\r\nDTEND:20261102T093000Z\r\n";
    let head = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\nBEGIN:VEVENT\r\n";
    format!("{head}{times}{lines}END:VEVENT\r\nEND:VCALENDAR\r\n")
}

/// Lines more numerous than Google has room for, the last ones left out.
fn crowd() -> String {
    let line = |index| format!("X-LINE-{index}:{}\r\n", "a".repeat(1000));
    String::from_iter((0..31).map(line))
}

fn list(kind: Option<PimComponentKind>, scope: PimEventScope<'_>) -> PimEventListParams<'_> {
    PimEventListParams {
        calendar: "c1",
        kind,
        scope,
    }
}

fn add(ical: &str, send_updates: Option<PimSendUpdates>) -> PimEventAddParams<'_> {
    PimEventAddParams {
        item: PimItemAddParams {
            collection: "c1",
            contents: ical.as_bytes(),
        },
        name: None,
        send_updates,
    }
}

fn update<'a>(ical: &'a str, if_match: Option<&'a str>) -> PimEventUpdateParams<'a> {
    PimEventUpdateParams {
        item: PimItemUpdateParams {
            collection: "c1",
            id: "e1",
            contents: ical.as_bytes(),
            if_match,
            read: None,
        },
        send_updates: None,
    }
}

const DELETE: PimEventDeleteParams<'static> = PimEventDeleteParams {
    item: PimItemDeleteParams {
        collection: "c1",
        id: "e1",
        if_match: None,
    },
    send_updates: None,
};

fn ids(items: &PimItems) -> Vec<&str> {
    items.items.iter().map(|item| item.id.as_str()).collect()
}

/// The contents of an item as text.
fn text(item: &PimItem) -> &str {
    str::from_utf8(item.contents.as_deref().unwrap()).unwrap()
}

#[test]
fn a_session_opens_with_no_request_and_closes_its_connection() {
    let config = config();
    let secret = Some(SecretString::from("token"));
    let ran = hand(&[], config.session_open(IO, secret));
    assert!(ran.connects.is_empty());

    let mut session = ran.ok();
    assert_eq!(session.http_auth.expose_secret(), "Bearer token");
    assert_eq!(session.layer.alpn, ["http/1.1"]);
    assert!(session.handles().is_empty());

    let read = config.event_get(IO, &mut session, &GET);
    let ran = hand(&[ok(single("e1"))], read);
    assert_eq!(ran.connects.len(), 1);
    assert_eq!(ran.connects[0].profile, NetProfile(7));
    assert_eq!(ran.header(0, "authorization"), Some("Bearer token"));
    assert!(!session.is_lost() && !session.handles().is_empty());

    let ran = hand(&[], config.session_close(IO, session));
    assert_eq!(ran.closed, 1);
    ran.ok();
}

/// The primary calendar is the default one, the name the user gave wins,
/// and an empty description, what clearing one stores, is none.
#[test]
fn the_calendar_list_gives_the_calendars() {
    let first = json!({
        "items": [{"id": "me@x.org", "summary": "Me", "primary": true, "description": "",
                   "backgroundColor": "#9fe1e7"}],
        "nextPageToken": "t2",
    });
    let last = json!({"items": [
        {"id": "c1", "summary": "Work", "summaryOverride": "Office", "description": "Desk"},
        {"id": "c2"},
    ]});
    let (config, mut session) = account();
    let list = config.calendar_list(IO, &mut session, &PimCollectionListParams);
    let ran = hand(&[ok(first), ok(last)], list);

    let line = "GET /calendar/v3/users/me/calendarList";
    assert_eq!(ran.lines(), [line, line]);
    assert!(ran.asks(1, "pageToken=t2"));

    let calendar = |id: &str, name: &str| PimCollection {
        id: id.into(),
        name: name.into(),
        ..Default::default()
    };
    let expected = [
        PimCollection {
            color: Some("#9fe1e7".into()),
            default: true,
            ..calendar("me@x.org", "Me")
        },
        PimCollection {
            description: Some("Desk".into()),
            ..calendar("c1", "Office")
        },
        calendar("c2", "c2"),
    ];
    assert_eq!(ran.ok().collections, expected);
}

#[test]
fn a_calendar_is_created_then_painted() {
    let (config, mut session) = account();
    let create = config.calendar_create(IO, &mut session, &CREATE);
    let ran = hand(&[ok(json!({"id": "c1"}))], create);
    assert_eq!(ran.lines(), ["POST /calendar/v3/calendars"]);
    assert_eq!(ran.body(0), json!({"summary": "Work"}));
    assert_eq!(ran.ok().id, "c1");

    let params = PimCollectionCreateParams {
        description: Some("Desk"),
        color: Some("#00ff00"),
        ..CREATE
    };
    let create = config.calendar_create(IO, &mut session, &params);
    let ran = hand(&[ok(json!({"id": "c1"})), ok(json!({}))], create);
    assert_eq!(
        ran.lines(),
        [
            "POST /calendar/v3/calendars",
            "PATCH /calendar/v3/users/me/calendarList/c1",
        ]
    );
    assert_eq!(ran.body(0)["description"], "Desk");
    assert!(ran.asks(1, "colorRgbFormat=true"));
    assert_eq!(ran.body(1), json!({"backgroundColor": "#00ff00"}));
    ran.ok();
}

/// The calendar stays, so the failure names it.
#[test]
fn a_colour_refused_names_the_calendar_created() {
    let (config, mut session) = account();
    let params = PimCollectionCreateParams {
        color: Some("nope"),
        ..CREATE
    };
    let responses = [
        ok(json!({"id": "c1"})),
        refused(403, "forbidden", "Forbidden"),
    ];
    let create = config.calendar_create(IO, &mut session, &params);
    let err = hand(&responses, create).err();

    assert_eq!(err.code.name(), "permission-denied");
    assert!(err.text.starts_with("Calendar `c1` was created without"));
    assert_eq!(err.sources, ["Calendar API returned HTTP 403: Forbidden"]);
}

#[test]
fn a_calendar_takes_no_id() {
    let (config, mut session) = account();
    let params = PimCollectionCreateParams {
        id: Some("w"),
        ..CREATE
    };
    let err = hand(&[], config.calendar_create(IO, &mut session, &params)).err();
    assert_eq!(err.code.name(), "unsupported");
}

/// A field a `PATCH` leaves out stays, so a description is cleared by an
/// empty one.
#[test]
fn an_update_writes_the_calendar_then_its_colour() {
    let (config, mut session) = account();
    let calendar = "PATCH /calendar/v3/calendars/c1";
    let entry = "PATCH /calendar/v3/users/me/calendarList/c1";

    let params = PimCollectionUpdateParams {
        name: Some("Office"),
        description: Some(None),
        color: Some(Some("#00ff00")),
        ..KEEP
    };
    let update = config.calendar_update(IO, &mut session, &params);
    let ran = hand(&[ok(json!({})), ok(json!({}))], update);
    assert_eq!(ran.lines(), [calendar, entry]);
    assert_eq!(ran.body(0), json!({"summary": "Office", "description": ""}));
    assert_eq!(ran.body(1), json!({"backgroundColor": "#00ff00"}));
    ran.ok();

    let params = PimCollectionUpdateParams {
        color: Some(Some("#00ff00")),
        ..KEEP
    };
    let update = config.calendar_update(IO, &mut session, &params);
    let ran = hand(&[ok(json!({}))], update);
    assert_eq!(ran.lines(), [entry]);
    ran.ok();

    hand(&[], config.calendar_update(IO, &mut session, &KEEP)).ok();
}

#[test]
fn a_colour_cleared_is_refused_before_the_rename() {
    let (config, mut session) = account();
    let params = PimCollectionUpdateParams {
        name: Some("Office"),
        color: Some(None),
        ..KEEP
    };
    let err = hand(&[], config.calendar_update(IO, &mut session, &params)).err();
    assert_eq!(err.code.name(), "backend");
    assert_eq!(
        err.text,
        "Google calendars always carry a colour; set one instead"
    );
}

/// A calendar Google does not hold is refused in its words, under no code
/// of its own.
#[test]
fn a_calendar_is_deleted_by_google() {
    let (config, mut session) = account();
    let params = PimCollectionDeleteParams { id: "c1" };
    let deletion = config.calendar_delete(IO, &mut session, &params);
    let ran = hand(&[empty()], deletion);
    assert_eq!(ran.lines(), ["DELETE /calendar/v3/calendars/c1"]);
    ran.ok();

    let gone = [refused(404, "notFound", "Not Found")];
    let err = hand(&gone, config.calendar_delete(IO, &mut session, &params)).err();
    assert_eq!(err.code.name(), "backend");
    assert_eq!(err.text, "Calendar API returned HTTP 404: Not Found");
}

#[test]
fn a_listing_of_another_kind_sends_nothing() {
    let (config, mut session) = account();
    let whole = PimEventScope::Page {
        skip: 0,
        take: None,
    };

    for kind in [
        PimComponentKind::Todo,
        PimComponentKind::Journal,
        PimComponentKind::Other,
    ] {
        let params = list(Some(kind), whole);
        let listed = hand(&[], config.event_list(IO, &mut session, &params)).ok();
        assert!(listed.items.is_empty() && !listed.more);
    }

    for kind in [Some(PimComponentKind::Event), None] {
        let params = list(kind, whole);
        let responses = [page(&[single("e1")], None)];
        let ran = hand(&responses, config.event_list(IO, &mut session, &params));
        assert_eq!(ran.lines(), [format!("GET {EVENTS}")]);
        assert!(ran.asks(0, "maxResults=250"));
        assert_eq!(ids(&ran.ok()), ["e1"]);
    }
}

/// An occurrence joins its series wherever it comes, before it or on
/// another page; one whose series is not listed is an item of its own.
#[test]
fn a_series_gathers_its_occurrences_across_the_pages() {
    let (config, mut session) = account();
    let params = list(
        None,
        PimEventScope::Page {
            skip: 0,
            take: None,
        },
    );
    let responses = [
        page(&[occurrence("s"), occurrence("away")], Some("t2")),
        page(&[weekly("s")], Some("t3")),
        page(&[single("e1")], None),
    ];
    let ran = hand(&responses, config.event_list(IO, &mut session, &params));
    assert!(ran.asks(1, "pageToken=t2") && ran.asks(2, "pageToken=t3"));

    let listed = ran.ok();
    assert_eq!(ids(&listed), ["away_3", "s", "e1"]);
    assert_eq!(listed.items[1].collection, "c1");
    assert_eq!(listed.items[1].etag.as_deref(), Some("\"v-s\""));

    let series = text(&listed.items[1]);
    assert_eq!(series.matches("BEGIN:VEVENT").count(), 2, "{series}");
    assert_eq!(series.matches("BEGIN:VCALENDAR").count(), 1, "{series}");
    assert!(
        series.contains("RECURRENCE-ID:20261116T090000Z"),
        "{series}"
    );
}

/// No page of Google is read past the place telling whether others follow,
/// an occurrence taking no place beside its series.
#[test]
fn a_page_counts_a_series_once() {
    let first = page(&[weekly("s"), occurrence("s"), single("e1")], Some("t2"));
    let second = page(&[single("e2"), single("e3")], Some("t3"));
    let third = page(&[single("e4")], None);
    let (config, mut session) = account();
    let mut ran = |responses: &[Vec<u8>], skip, take| {
        let take = Some(take);
        let params = list(None, PimEventScope::Page { skip, take });
        let listed = hand(responses, config.event_list(IO, &mut session, &params)).ok();
        let ids = Vec::from_iter(ids(&listed).into_iter().map(String::from));
        (ids, listed.more)
    };
    let page = |ids: &[&str], more| (Vec::from_iter(ids.iter().map(|id| id.to_string())), more);

    let one = [first.clone()];
    assert_eq!(ran(&one, 0, 1), page(&["s"], true));
    let two = [first.clone(), second.clone()];
    assert_eq!(ran(&two, 0, 2), page(&["s", "e1"], true));
    assert_eq!(ran(&two, 1, 2), page(&["e1", "e2"], true));
    let whole = [first, second, third];
    assert_eq!(ran(&whole, 3, 2), page(&["e3", "e4"], false));
    assert_eq!(ran(&whole, 9, 2), page(&[], false));
}

/// The end of a window is excluded by Google itself, as an instant.
#[test]
fn a_window_and_a_uid_are_asked_of_google() {
    let (config, mut session) = account();
    let instant = |text: &str| Some(text.parse().unwrap());
    let window = PimEventWindow {
        start: instant("2026-11-30T05:00:00Z"),
        end: instant("2026-12-01T05:00:00Z"),
        zone: Some("America/New_York"),
    };
    let params = list(None, PimEventScope::Window(window));
    let responses = [
        page(&[single("e1")], Some("t2")),
        page(&[single("e2")], None),
    ];
    let ran = hand(&responses, config.event_list(IO, &mut session, &params));
    for index in 0..2 {
        assert!(ran.asks(index, "timeMin=2026-11-30T05%3A00%3A00Z"));
        assert!(ran.asks(index, "timeMax=2026-12-01T05%3A00%3A00Z"));
    }
    let listed = ran.ok();
    assert_eq!(ids(&listed), ["e1", "e2"]);
    assert!(!listed.more);

    let window = PimEventWindow {
        end: None,
        ..window
    };
    let params = list(None, PimEventScope::Window(window));
    let ran = hand(
        &[page(&[], None)],
        config.event_list(IO, &mut session, &params),
    );
    assert!(!ran.requests[0].contains("timeMax"));
    ran.ok();

    let params = list(None, PimEventScope::Uid("s@x.org"));
    let responses = [page(&[weekly("s"), occurrence("s")], None)];
    let ran = hand(&responses, config.event_list(IO, &mut session, &params));
    assert!(ran.asks(0, "iCalUID=s%40x.org"));
    assert_eq!(ids(&ran.ok()), ["s"]);
}

#[test]
fn a_page_google_refuses_fails_the_listing() {
    let (config, mut session) = account();
    let params = list(
        None,
        PimEventScope::Page {
            skip: 0,
            take: None,
        },
    );
    let responses = [
        page(&[single("e1")], Some("t2")),
        refused(404, "notFound", "Not Found"),
    ];
    let err = hand(&responses, config.event_list(IO, &mut session, &params)).err();
    assert_eq!(err.code.name(), "backend");
    assert_eq!(err.text, "Calendar API returned HTTP 404: Not Found");
}

#[test]
fn a_series_is_read_with_its_occurrences() {
    let (config, mut session) = account();
    let get = format!("GET {EVENTS}/e1");

    let ran = hand(
        &[ok(single("e1"))],
        config.event_get(IO, &mut session, &GET),
    );
    assert_eq!(ran.lines(), [&*get]);
    let read = ran.ok().item;
    assert_eq!((&*read.id, &*read.collection), ("e1", "c1"));
    assert_eq!(read.etag.as_deref(), Some("\"v-e1\""));

    let responses = [
        ok(weekly("e1")),
        page(&[weekly("e1"), occurrence("away")], Some("t2")),
        page(&[occurrence("e1")], None),
    ];
    let ran = hand(&responses, config.event_get(IO, &mut session, &GET));
    let events = format!("GET {EVENTS}");
    assert_eq!(ran.lines(), [&*get, &*events, &*events]);
    assert!(ran.asks(1, "iCalUID=e1%40x.org"));

    let read = ran.ok().item;
    let series = text(&read);
    assert_eq!(series.matches("BEGIN:VEVENT").count(), 2, "{series}");
}

/// A deleted event stays, cancelled: a read finds it no more than one
/// Google never held, and an update writes nothing over it.
#[test]
fn a_missing_event_is_not_found() {
    let (config, mut session) = account();
    let session = &mut session;
    let cancelled = ok(json!({"id": "e1", "status": "cancelled"}));
    let ical = ical("UID:e1@x.org\r\n");
    let refusals = [
        (
            cancelled,
            "Google holds event `e1` as cancelled, a deleted event",
        ),
        (
            refused(404, "notFound", "Not Found"),
            "Calendar API returned HTTP 404: Not Found",
        ),
        (
            refused(410, "deleted", "Resource has been deleted"),
            "Calendar API returned HTTP 410: Resource has been deleted",
        ),
    ];

    for (refusal, text) in refusals {
        let refusal = [refusal];
        let update = update(&ical, None);
        let errors = [
            hand(&refusal, config.event_get(IO, session, &GET)).err(),
            hand(&refusal, config.event_update(IO, session, &update)).err(),
        ];
        for err in errors {
            assert_eq!(err.code.name(), "event-not-found");
            assert_eq!((&*err.text, err.sources.len()), (text, 0));
        }
    }

    let denied = [refused(403, "forbidden", "Forbidden")];
    let err = hand(&denied, config.event_get(IO, session, &GET)).err();
    assert_eq!(err.code.name(), "permission-denied");
    assert_eq!(err.text, "Read item `e1` from calendar `c1`");
    assert_eq!(err.sources, ["Calendar API returned HTTP 403: Forbidden"]);
}

/// An event carrying a `UID` is imported, which keeps it; Google names one
/// carrying none.
#[test]
fn an_event_is_imported_under_its_uid() {
    let (config, mut session) = account();
    let created = ok(json!({"id": "e1", "etag": "\"v1\""}));

    let named = ical("UID:e1@x.org\r\n");
    let params = add(&named, None);
    let responses = [page(&[], None), created.clone()];
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    let import = format!("POST {EVENTS}/import");
    assert_eq!(ran.lines(), [format!("GET {EVENTS}"), import]);
    assert_eq!(ran.body(1)["iCalUID"], "e1@x.org");
    let added = ran.ok();
    assert_eq!((&*added.id, added.etag.as_deref()), ("e1", Some("\"v1\"")));
    assert!(added.notes.is_empty());

    let bare = ical("SUMMARY:Bare\r\n");
    for (asked, sent) in [(None, false), (Some(PimSendUpdates::None), true)] {
        let params = add(&bare, asked);
        let created = [created.clone()];
        let ran = hand(&created, config.event_add(IO, &mut session, &params));
        assert_eq!(ran.lines(), [format!("POST {EVENTS}")]);
        assert_eq!(ran.asks(0, "sendUpdates=none"), sent);
        ran.ok();
    }
}

/// An import overwrites the event of its `UID`: nothing is written, the
/// listing read past an empty page.
#[test]
fn a_uid_the_calendar_holds_is_a_duplicate() {
    let (config, mut session) = account();
    let named = ical("UID:s@x.org\r\n");
    let params = add(&named, None);
    let held = [occurrence("s"), weekly("s")];
    let responses = [page(&[], Some("t2")), page(&held, Some("t3"))];
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    assert_eq!(ran.requests.len(), 2);
    assert!(ran.asks(0, "iCalUID=s%40x.org") && ran.asks(1, "pageToken=t2"));

    let err = ran.err();
    assert_eq!(err.code.name(), "item-duplicate");
    assert_eq!(
        err.text,
        "Calendar `c1` already holds `s@x.org` as event `s`; update that event instead"
    );
}

/// An event with no organizer, or organized by the calendar, invites its
/// guests; Google mails them all unless told otherwise.
#[test]
fn an_invitation_is_inserted_and_mailed() {
    let (config, mut session) = account();
    let guest = "UID:e1@x.org\r\nATTENDEE:mailto:ann@x.org\r\n";
    let own = ical(guest);
    let named = ical(&format!("{guest}ORGANIZER:mailto:C1\r\n"));

    for ical in [&own, &named] {
        for (asked, sent) in [
            (None, "sendUpdates=all"),
            (Some(PimSendUpdates::All), "sendUpdates=all"),
            (
                Some(PimSendUpdates::ExternalOnly),
                "sendUpdates=externalOnly",
            ),
            (Some(PimSendUpdates::None), "sendUpdates=none"),
        ] {
            let params = add(ical, asked);
            let responses = [page(&[], None), ok(json!({"id": "e1"}))];
            let ran = hand(&responses, config.event_add(IO, &mut session, &params));
            assert_eq!(
                ran.lines(),
                [format!("GET {EVENTS}"), format!("POST {EVENTS}")]
            );
            assert!(ran.asks(1, sent), "{sent}");
            assert_eq!(ran.body(1)["iCalUID"], "e1@x.org");
            ran.ok();
        }
    }
}

/// The copy of someone else's invitation mails nobody, so asking to mail
/// is refused before any request rather than ignored.
#[test]
fn an_event_of_another_organizer_mails_nobody() {
    let (config, mut session) = account();
    let organizer = "UID:e1@x.org\r\nORGANIZER:mailto:bob@x.org\r\n";
    let invited = ical(&format!("{organizer}ATTENDEE:mailto:ann@x.org\r\n"));
    let alone = ical(organizer);

    for asked in [PimSendUpdates::All, PimSendUpdates::ExternalOnly] {
        let params = add(&invited, Some(asked));
        let err = hand(&[], config.event_add(IO, &mut session, &params)).err();
        assert_eq!(err.code.name(), "backend");
        assert!(err.text.contains("organized by bob@x.org"), "{}", err.text);
    }

    for (ical, asked) in [
        (&invited, None),
        (&invited, Some(PimSendUpdates::None)),
        (&alone, Some(PimSendUpdates::All)),
    ] {
        let params = add(ical, asked);
        let responses = [page(&[], None), ok(json!({"id": "e1"}))];
        let ran = hand(&responses, config.event_add(IO, &mut session, &params));
        assert_eq!(ran.lines()[1], format!("POST {EVENTS}/import"));
        assert!(!ran.requests[1].contains("sendUpdates"));
        ran.ok();
    }
}

/// The occurrence is written over the one Google lists, under its version;
/// it moves the series, whose version is then not given.
#[test]
fn a_series_is_added_then_its_occurrences() {
    let (config, mut session) = account();
    let params = add(SERIES, None);
    let responses = [
        page(&[], None),
        ok(json!({"id": "s", "etag": "\"v1\""})),
        page(&[], Some("t2")),
        page(&[occurrence("s")], None),
        ok(json!({"id": "s_3"})),
    ];
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    assert_eq!(
        ran.lines(),
        [
            format!("GET {EVENTS}"),
            format!("POST {EVENTS}/import"),
            format!("GET {EVENTS}/s/instances"),
            format!("GET {EVENTS}/s/instances"),
            format!("PUT {EVENTS}/s_3"),
        ]
    );
    let recurrence = ran.body(1)["recurrence"].to_string();
    assert!(recurrence.contains("EXDATE"), "{recurrence}");
    assert!(ran.asks(2, "timeMin=2026-11-15T00%3A00%3A00Z"));
    assert!(ran.asks(2, "timeMax=2026-11-18T00%3A00%3A00Z"));
    assert!(ran.asks(3, "pageToken=t2"));
    assert!(ran.asks(4, "sendUpdates=none"));
    assert_eq!(ran.header(4, "if-match"), Some("\"v3\""));
    assert_eq!(ran.body(4)["summary"], "Standup moved");

    let added = ran.ok();
    assert_eq!((&*added.id, added.etag), ("s", None));
}

/// A creation refused half way leaves nothing behind, or says what it
/// left beside what Google had no room for.
#[test]
fn a_series_refused_half_way_is_deleted_again() {
    let (config, mut session) = account();
    let crowded = SERIES.replacen("SUMMARY:", &format!("{}SUMMARY:", crowd()), 1);
    let params = add(&crowded, None);
    let written = [
        page(&[], None),
        ok(json!({"id": "s"})),
        page(&[occurrence("s")], None),
        refused(403, "rateLimitExceeded", "Rate Limit Exceeded"),
    ];

    let mut responses = written.to_vec();
    responses.push(empty());
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    assert_eq!(ran.lines()[4], format!("DELETE {EVENTS}/s"));
    assert!(ran.asks(4, "sendUpdates=none"));
    let err = ran.err();
    assert_eq!(err.code.name(), "rate-limited");
    assert_eq!(err.text, "Cannot create the occurrences of the series");
    assert_eq!(
        err.sources,
        ["Calendar API returned HTTP 403: Rate Limit Exceeded"]
    );
    let left_out = err.notes().to_vec();
    assert!(matches!(&left_out[0], PimNote::LeftOut(line) if line.starts_with("X-LINE-")));

    responses.pop();
    responses.push(refused(500, "backendError", "Backend Error"));
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    let err = ran.err();
    let left = PimNote::SeriesLeft {
        id: "s".into(),
        error: "Calendar API returned HTTP 500: Backend Error".into(),
    };
    assert_eq!(err.notes().split_last(), Some((&left, &*left_out)));
}

/// One cancelled that Google lists no more is cancelled already.
#[test]
fn an_occurrence_google_does_not_list_is_skipped_when_cancelled() {
    let (config, mut session) = account();
    let cancelled = SERIES.replace("SUMMARY:Standup moved", "STATUS:CANCELLED");
    let responses = [page(&[], None), ok(json!({"id": "s"})), page(&[], None)];
    let params = add(&cancelled, None);
    hand(&responses, config.event_add(IO, &mut session, &params)).ok();

    let mut responses = responses.to_vec();
    responses.push(empty());
    let params = add(SERIES, None);
    let err = hand(&responses, config.event_add(IO, &mut session, &params)).err();
    assert_eq!(err.code.name(), "backend");
    assert_eq!(
        err.sources,
        ["Series `s` has no occurrence starting at 2026-11-16T09:00:00Z"]
    );
}

/// What an iCalendar cannot show is read first and sent back.
#[test]
fn an_update_keeps_what_an_icalendar_cannot_show() {
    let (config, mut session) = account();
    let mut current = single("e1");
    current["colorId"] = json!("7");
    let renamed = ical("UID:e1@x.org\r\nSUMMARY:Renamed\r\n");
    let responses = [ok(current), ok(json!({"id": "e1", "etag": "\"v2\""}))];

    for if_match in [None, Some("\"v1\"")] {
        let params = update(&renamed, if_match);
        let ran = hand(&responses, config.event_update(IO, &mut session, &params));
        assert_eq!(
            ran.lines(),
            [format!("GET {EVENTS}/e1"), format!("PUT {EVENTS}/e1")]
        );
        assert_eq!(ran.header(1, "if-match"), if_match);
        assert!(!ran.requests[1].contains("sendUpdates"));
        let sent = ran.body(1);
        assert_eq!(
            (&sent["summary"], &sent["colorId"]),
            (&json!("Renamed"), &json!("7"))
        );
        assert_eq!(ran.ok().etag.as_deref(), Some("\"v2\""));
    }

    let params = PimEventUpdateParams {
        send_updates: Some(PimSendUpdates::All),
        ..update(&renamed, None)
    };
    let ran = hand(&responses, config.event_update(IO, &mut session, &params));
    assert!(ran.asks(1, "sendUpdates=all"));
    ran.ok();
}

#[test]
fn an_update_refused_says_why() {
    let (config, mut session) = account();
    let ical = ical("UID:e1@x.org\r\n");
    let params = update(&ical, Some("\"old\""));
    let refusals = [
        (400, "timeRangeEmpty", "event-invalid"),
        (404, "notFound", "event-not-found"),
        (412, "conditionNotMet", "precondition-failed"),
    ];

    for (status, reason, code) in refusals {
        let responses = [ok(single("e1")), refused(status, reason, "No")];
        let err = hand(&responses, config.event_update(IO, &mut session, &params)).err();
        assert_eq!(err.code.name(), code);
        assert_eq!(err.text, format!("Calendar API returned HTTP {status}: No"));
    }

    let named = add(&ical, None);
    let responses = [page(&[], None), refused(400, "invalid", "No")];
    let err = hand(&responses, config.event_add(IO, &mut session, &named)).err();
    assert_eq!(err.code.name(), "event-invalid");
    let responses = [page(&[], None), refused(404, "notFound", "No")];
    let err = hand(&responses, config.event_add(IO, &mut session, &named)).err();
    assert_eq!(err.code.name(), "backend");
}

#[test]
fn a_series_updated_in_part_says_so() {
    let (config, mut session) = account();
    let params = update(SERIES, None);
    let responses = [
        ok(weekly("e1")),
        ok(weekly("e1")),
        page(&[occurrence("e1")], None),
        refused(412, "conditionNotMet", "Precondition Failed"),
    ];
    let err = hand(&responses, config.event_update(IO, &mut session, &params)).err();
    assert_eq!(err.code.name(), "precondition-failed");
    assert_eq!(
        err.text,
        "The series is updated, but not all of its occurrences"
    );
    assert_eq!(
        err.sources,
        ["Calendar API returned HTTP 412: Precondition Failed"]
    );
}

#[test]
fn a_line_google_has_no_room_for_is_noted() {
    let (config, mut session) = account();
    let crowded = ical(&format!("UID:e1@x.org\r\n{}", crowd()));
    let left_out = |notes: &[PimNote]| {
        let line = |note: &PimNote| match note {
            PimNote::LeftOut(line) => line.split(':').next().unwrap().to_string(),
            note => panic!("{note:?}"),
        };
        Vec::from_iter(notes.iter().map(line))
    };

    let params = add(&crowded, None);
    let responses = [page(&[], None), ok(json!({"id": "e1"}))];
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    assert!(ran.requests[1].contains("X-LINE-0:"));
    assert!(!ran.requests[1].contains("X-LINE-30:"));
    let expected = ["X-LINE-29", "X-LINE-30"];
    assert_eq!(left_out(&ran.ok().notes), expected);

    let params = update(&crowded, None);
    let responses = [ok(single("e1")), ok(single("e1"))];
    let ran = hand(&responses, config.event_update(IO, &mut session, &params));
    assert_eq!(left_out(&ran.ok().notes), expected);

    let gone = [refused(404, "notFound", "Not Found")];
    let err = hand(&gone, config.event_update(IO, &mut session, &params)).err();
    assert_eq!(left_out(err.notes()), expected);
}

/// Google reads the ask with a parameter the binding never sends.
#[test]
fn an_online_meeting_is_not_created() {
    let (config, mut session) = account();
    let ical = ical("UID:e1@x.org\r\nX-PIMDIR-ONLINE-MEETING:TRUE\r\n");
    let params = add(&ical, None);
    let responses = [page(&[], None), ok(json!({"id": "e1"}))];
    let ran = hand(&responses, config.event_add(IO, &mut session, &params));
    assert!(!ran.requests[1].contains("conferenceDataVersion"));
    ran.ok();

    let support = config.support(C::EventAddOnlineMeeting);
    assert!(matches!(support, Some(Not(_))), "{support:?}");
}

#[test]
fn a_deletion_is_gated_and_mails_whom_it_is_told() {
    let (config, mut session) = account();
    let deletion = config.event_delete(IO, &mut session, &DELETE);
    let ran = hand(&[empty()], deletion);
    assert_eq!(ran.lines(), [format!("DELETE {EVENTS}/e1")]);
    assert_eq!(ran.header(0, "if-match"), None);
    assert!(!ran.requests[0].contains("sendUpdates"));
    ran.ok();

    let mut params = DELETE;
    params.item.if_match = Some("\"v1\"");
    params.send_updates = Some(PimSendUpdates::ExternalOnly);
    let ran = hand(&[empty()], config.event_delete(IO, &mut session, &params));
    assert_eq!(ran.header(0, "if-match"), Some("\"v1\""));
    assert!(ran.asks(0, "sendUpdates=externalOnly"));
    ran.ok();

    for (status, code) in [
        (404, "event-not-found"),
        (410, "event-not-found"),
        (412, "precondition-failed"),
    ] {
        let responses = [refused(status, "r", "No")];
        let err = hand(&responses, config.event_delete(IO, &mut session, &params)).err();
        assert_eq!(err.code.name(), code);
    }
}

/// A 403 is a matter of rights unless it names a rate limit or a quota.
#[test]
fn a_refusal_carries_its_code() {
    let refusals = [
        (401, "authError", "Invalid Credentials", "secret"),
        (
            403,
            "insufficientPermissions",
            "Denied",
            "permission-denied",
        ),
        (403, "rateLimitExceeded", "Slow down", "rate-limited"),
        (403, "userRateLimitExceeded", "Slow down", "rate-limited"),
        (
            403,
            "quotaExceeded",
            "Calendar usage limits exceeded.",
            "rate-limited",
        ),
        (
            403,
            "other",
            "Quota exceeded for quota metric 'Reads' per minute",
            "rate-limited",
        ),
        (403, "dailyLimitExceeded", "No", "rate-limited"),
        (
            403,
            "dailyLimitExceededUnreg",
            "Daily Limit for Unauthenticated Use Exceeded.",
            "permission-denied",
        ),
        (429, "rateLimitExceeded", "Slow down", "rate-limited"),
        (412, "conditionNotMet", "Stale", "precondition-failed"),
        (500, "backendError", "Backend Error", "backend"),
    ];
    let (config, mut session) = account();

    for (status, reason, message, code) in refusals {
        let refusal = [refused(status, reason, message)];
        let list = config.calendar_list(IO, &mut session, &PimCollectionListParams);
        let err = hand(&refusal, list).err();
        assert_eq!(err.code.name(), code, "{status} {reason}");
        let text = format!("Calendar API returned HTTP {status}: {message}");
        assert_eq!(err.text, text);

        let origin = err.origin.unwrap();
        let origin = *origin.downcast::<GcalSendError>().unwrap();
        assert_eq!(GcalPimConfig::error_code(&origin).name(), code);
        assert_eq!(config.error(origin).code.name(), code);
    }
}

#[test]
fn contents_google_cannot_model_are_refused_before_any_request() {
    let (config, mut session) = account();
    let todo = SERIES.replace("VEVENT", "VTODO");
    let floating = ical("").replace("090000Z", "090000");

    for (ical, text) in [
        (
            &todo,
            "Google models no VTODO: its calendars hold events only",
        ),
        (
            &floating,
            "Google needs a DTSTART carrying either a UTC `Z` suffix or a TZID",
        ),
    ] {
        let (add, update) = (add(ical, None), update(ical, None));
        let errors = [
            hand(&[], config.event_add(IO, &mut session, &add)).err(),
            hand(&[], config.event_update(IO, &mut session, &update)).err(),
        ];
        for err in errors {
            assert_eq!((err.code.name(), &*err.text), ("backend", text));
        }
    }
}

#[test]
fn a_search_is_the_callers() {
    let (config, mut session) = account();
    let search = PimEventSearchParams {
        search: PimItemSearchParams {
            query: "standup",
            collection: None,
            size: None,
            page: 1,
            token: None,
        },
        sort: Default::default(),
        zone: None,
    };
    let err = hand(&[], config.event_search(IO, &mut session, &search)).err();
    assert_eq!(err.code.name(), "unsupported");
    assert!(config.support(C::EventSearch).is_none());
}

#[test]
fn a_note_reads_in_fifty_characters() {
    for (capability, support) in GcalPimConfig::CAPABILITIES {
        let len = support.note().map_or(0, |note| note.chars().count());
        assert!(len <= 50, "{capability}: {len}");
    }
}
