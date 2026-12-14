//! # Events
//!
//! The events (`events`), each coroutine driven by hand: the eleven
//! methods, their query parameters, the validation they apply and the
//! values they read and write back.

mod scripted;

use io_gcal::v3::{
    rest::{
        channels::{GcalChannel, GcalChannelType},
        events::{
            GcalEvent, GcalEventDateTime, GcalEventType, GcalSendUpdates,
            delete::gcal_event_delete,
            get::gcal_event_get,
            import::{GcalEventImportParams, gcal_event_import},
            insert::{GcalEventInsertParams, gcal_event_insert},
            instances::{GcalEventInstanceListParams, gcal_event_instance_list},
            list::{GcalEventListParams, GcalEventOrderBy, gcal_event_list},
            r#move::gcal_event_move,
            patch::gcal_event_patch,
            quick_add::gcal_event_quick_add,
            update::{GcalEventUpdateParams, gcal_event_update},
            watch::gcal_event_watch,
        },
    },
    send::GcalSendError,
};

use crate::scripted::*;

const EVENT: &str = r#"{"kind":"calendar#event","etag":"\"tag-1\"","id":"ev1","status":"confirmed","htmlLink":"https://www.google.com/calendar/event?eid=x","created":"2026-08-01T10:00:00.000Z","updated":"2026-08-02T10:00:00.000Z","summary":"Standup","start":{"dateTime":"2026-08-10T09:00:00+02:00","timeZone":"Europe/Paris"},"end":{"dateTime":"2026-08-10T09:15:00+02:00"},"iCalUID":"ev1@google.com","sequence":0,"eventType":"default","organizer":{"email":"jane@example.org","self":true},"reminders":{"useDefault":true}}"#;

fn event() -> GcalEvent {
    GcalEvent {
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
    }
}

// --- list ----------------------------------------------------------------

#[test]
fn lists_the_events_of_a_calendar() {
    let body = format!(
        r#"{{"kind":"calendar#events","summary":"Jane","accessRole":"owner","defaultReminders":[{{"method":"popup","minutes":10}}],"items":[{EVENT}],"nextPageToken":"p2"}}"#
    );
    let private = [String::from("kind=io-gcal")];
    let shared = [String::from("team=core")];
    let params = GcalEventListParams {
        q: Some("standup"),
        event_types: &[GcalEventType::Default, GcalEventType::OutOfOffice],
        ical_uid: Some("ev1@google.com"),
        time_min: Some("2026-08-01T00:00:00Z"),
        time_max: Some("2026-09-01T00:00:00Z"),
        updated_min: Some("2026-07-01T00:00:00Z"),
        time_zone: Some("Europe/Paris"),
        max_attendees: Some(5),
        max_results: Some(50),
        order_by: Some(GcalEventOrderBy::StartTime),
        page_token: Some("p1"),
        private_extended_property: &private,
        shared_extended_property: &shared,
        single_events: true,
        show_deleted: true,
        show_hidden_invitations: true,
        sync_token: None,
    };
    let (request, ret) = exchange(
        gcal_event_list(IO, &auth(), "primary", &params),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 1);
    assert_eq!(out.items[0].summary.as_deref(), Some("Standup"));
    assert_eq!(out.next_page_token.as_deref(), Some("p2"));
    assert_eq!(out.default_reminders.len(), 1);

    assert!(
        request_line(&request).starts_with("GET /calendar/v3/calendars/primary/events?"),
        "got: {request}"
    );
    assert_query(&request, "q=standup");
    assert_query(&request, "eventTypes=default&eventTypes=outOfOffice");
    assert_query(&request, "iCalUID=ev1%40google.com");
    assert_query(&request, "timeMin=2026-08-01T00%3A00%3A00Z");
    assert_query(&request, "timeMax=2026-09-01T00%3A00%3A00Z");
    assert_query(&request, "updatedMin=2026-07-01T00%3A00%3A00Z");
    assert_query(&request, "timeZone=Europe%2FParis");
    assert_query(&request, "maxAttendees=5");
    assert_query(&request, "maxResults=50");
    assert_query(&request, "orderBy=startTime");
    assert_query(&request, "pageToken=p1");
    assert_query(&request, "privateExtendedProperty=kind%3Dio-gcal");
    assert_query(&request, "sharedExtendedProperty=team%3Dcore");
    assert_query(&request, "singleEvents=true");
    assert_query(&request, "showDeleted=true");
    assert_query(&request, "showHiddenInvitations=true");
}

#[test]
fn never_sends_the_deprecated_parameters() {
    let params = GcalEventListParams {
        max_attendees: Some(1),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_event_list(IO, &auth(), "primary", &params),
        &json_response("200 OK", "{}"),
    );

    ret.unwrap();

    assert_no_query(&request, "alwaysIncludeEmail");
    assert_no_query(&request, "sendNotifications");
}

// --- get -----------------------------------------------------------------

#[test]
fn gets_an_event_with_scalar_parameters() {
    let (request, ret) = exchange(
        gcal_event_get(
            IO,
            &auth(),
            "team@group.calendar.google.com",
            "ev1",
            Some(5),
            Some("Europe/Paris"),
        ),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(
        request_line(&request)
            .starts_with("GET /calendar/v3/calendars/team@group.calendar.google.com/events/ev1?"),
        "got: {request}"
    );
    assert_query(&request, "maxAttendees=5");
    assert_query(&request, "timeZone=Europe%2FParis");
}

// --- insert, update, patch -----------------------------------------------

#[test]
fn inserts_an_event() {
    let params = GcalEventInsertParams {
        send_updates: Some(GcalSendUpdates::All),
        conference_data_version: Some(1),
        event_label_version: Some(1),
        max_attendees: Some(10),
        supports_attachments: true,
    };
    let (request, ret) = exchange(
        gcal_event_insert(IO, &auth(), "primary", &event(), &params),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/calendars/primary/events?"),
        "got: {request}"
    );
    assert_query(&request, "sendUpdates=all");
    assert_query(&request, "conferenceDataVersion=1");
    assert_query(&request, "eventLabelVersion=1");
    assert_query(&request, "maxAttendees=10");
    assert_query(&request, "supportsAttachments=true");
    assert_eq!(
        request_body(&request),
        r#"{"summary":"Review","start":{"dateTime":"2026-08-11T10:00:00Z"},"end":{"dateTime":"2026-08-11T11:00:00Z"}}"#
    );
}

#[test]
fn refuses_an_event_without_a_start_or_an_end() {
    let cases = [
        GcalEvent::default(),
        GcalEvent {
            start: event().start,
            ..Default::default()
        },
        GcalEvent {
            end: event().end,
            ..Default::default()
        },
    ];

    for event in cases {
        let Some(Err(err)) = refused(gcal_event_insert(
            IO,
            &auth(),
            "primary",
            &event,
            &Default::default(),
        )) else {
            panic!("expected an invalid request error");
        };

        assert!(
            matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("start")),
            "got: {err}"
        );
    }
}

#[test]
fn refuses_a_timed_series_without_a_time_zone() {
    // NOTE: the live API answers this one with "Missing time zone
    // definition for start time", since the recurrence is expanded in
    // the time zone of the start and a UTC offset does not name one.
    let series = GcalEvent {
        recurrence: vec![String::from("RRULE:FREQ=WEEKLY;COUNT=3")],
        ..event()
    };

    let Some(Err(err)) = refused(gcal_event_insert(
        IO,
        &auth(),
        "primary",
        &series,
        &Default::default(),
    )) else {
        panic!("expected an invalid request error");
    };
    assert!(
        matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("time zone")),
        "got: {err}"
    );

    let imported = GcalEvent {
        ical_uid: Some(String::from("imported@example.org")),
        ..series
    };
    let Some(Err(err)) = refused(gcal_event_import(
        IO,
        &auth(),
        "primary",
        &imported,
        &Default::default(),
    )) else {
        panic!("expected an invalid request error");
    };
    assert!(
        matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("time zone")),
        "got: {err}"
    );
}

#[test]
fn accepts_an_all_day_series_without_a_time_zone() {
    // NOTE: an all-day series is dated rather than timed, so there is
    // no time to anchor and the API asks for no time zone.
    let dated = |date: &str| GcalEventDateTime {
        date: Some(String::from(date)),
        ..Default::default()
    };
    let series = GcalEvent {
        start: Some(dated("2030-02-04")),
        end: Some(dated("2030-02-05")),
        recurrence: vec![String::from("RRULE:FREQ=WEEKLY;COUNT=3")],
        ..event()
    };

    let (request, ret) = exchange(
        gcal_event_insert(IO, &auth(), "primary", &series, &Default::default()),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(
        request_body(&request).contains(r#""date":"2030-02-04""#),
        "got: {request}"
    );
}

#[test]
fn updates_an_event() {
    let params = GcalEventUpdateParams {
        send_updates: Some(GcalSendUpdates::ExternalOnly),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_event_update(IO, &auth(), "primary", "ev1", &event(), &params, None),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("PUT /calendar/v3/calendars/primary/events/ev1?"),
        "got: {request}"
    );
    assert_query(&request, "sendUpdates=externalOnly");
}

// --- delete, import, instances, move, quick add, watch -------------------

#[test]
fn guards_a_write_on_an_entity_tag() {
    for (method, request) in [
        ("PUT", {
            let (request, ret) = exchange(
                gcal_event_update(
                    IO,
                    &auth(),
                    "primary",
                    "ev1",
                    &event(),
                    &Default::default(),
                    Some("\"tag-1\""),
                ),
                &json_response("200 OK", EVENT),
            );
            ret.unwrap();
            request
        }),
        ("PATCH", {
            let (request, ret) = exchange(
                gcal_event_patch(
                    IO,
                    &auth(),
                    "primary",
                    "ev1",
                    &event(),
                    &Default::default(),
                    Some("\"tag-1\""),
                ),
                &json_response("200 OK", EVENT),
            );
            ret.unwrap();
            request
        }),
        ("DELETE", {
            let (request, ret) = exchange(
                gcal_event_delete(IO, &auth(), "primary", "ev1", None, Some("\"tag-1\"")),
                &empty_response("204 No Content"),
            );
            ret.unwrap();
            request
        }),
    ] {
        assert!(request.starts_with(method), "got: {request}");
        assert!(
            request.contains("If-Match: \"tag-1\""),
            "{method} got: {request}"
        );
    }
}

#[test]
fn leaves_an_unguarded_write_unconditional() {
    let (request, ret) = exchange(
        gcal_event_update(
            IO,
            &auth(),
            "primary",
            "ev1",
            &event(),
            &Default::default(),
            None,
        ),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(!request.contains("If-Match"), "got: {request}");
}

#[test]
fn refuses_an_entity_tag_holding_a_control_character() {
    for tag in [
        "\"tag-1\"\r\nX-Injected: 1",
        "tag\n",
        "tag\r",
        "ta\0g",
        "ta\u{7f}g",
    ] {
        let (auth, event) = (auth(), event());
        let params = Default::default();
        let update = gcal_event_update(IO, &auth, "primary", "ev1", &event, &params, Some(tag));
        let update = refused(update).and_then(Result::err);
        let params = Default::default();
        let patch = gcal_event_patch(IO, &auth, "primary", "ev1", &event, &params, Some(tag));
        let patch = refused(patch).and_then(Result::err);
        let delete = gcal_event_delete(IO, &auth, "primary", "ev1", None, Some(tag));
        let delete = refused(delete).and_then(Result::err);

        for err in [update, patch, delete] {
            assert!(
                matches!(err, Some(GcalSendError::InvalidRequest(ref message)) if message.contains("tag")),
                "{tag:?}: {err:?}"
            );
        }
    }
}

#[test]
fn reports_a_stale_entity_tag() {
    let body = r#"{"error":{"code":412,"message":"Precondition Failed"}}"#;
    let (_, ret) = exchange(
        gcal_event_update(
            IO,
            &auth(),
            "primary",
            "ev1",
            &event(),
            &Default::default(),
            Some("\"stale\""),
        ),
        &json_response("412 Precondition Failed", body),
    );
    let Err(err) = ret else {
        panic!("expected an API error");
    };

    assert!(err.is_precondition_failed());
    assert!(!err.is_retryable());
    assert!(!err.is_sync_token_expired());
}

#[test]
fn deletes_an_event_notifying_nobody() {
    let (request, ret) = exchange(
        gcal_event_delete(
            IO,
            &auth(),
            "primary",
            "ev1",
            Some(GcalSendUpdates::None),
            None,
        ),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_query(&request, "sendUpdates=none");
}

#[test]
fn imports_an_event() {
    let event = GcalEvent {
        ical_uid: Some(String::from("imported@example.org")),
        ..event()
    };
    let params = GcalEventImportParams {
        conference_data_version: Some(0),
        event_label_version: Some(1),
        supports_attachments: true,
    };
    let (request, ret) = exchange(
        gcal_event_import(IO, &auth(), "primary", &event, &params),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/calendars/primary/events/import?"),
        "got: {request}"
    );
    assert_query(&request, "conferenceDataVersion=0");
    assert_query(&request, "supportsAttachments=true");
    assert!(
        request_body(&request).contains(r#""iCalUID":"imported@example.org""#),
        "got: {request}"
    );
}

#[test]
fn refuses_an_import_without_an_ical_uid() {
    let Some(Err(err)) = refused(gcal_event_import(
        IO,
        &auth(),
        "primary",
        &event(),
        &Default::default(),
    )) else {
        panic!("expected an invalid request error");
    };

    assert!(
        matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("iCalUID")),
        "got: {err}"
    );
}

#[test]
fn refuses_an_import_without_a_start_or_an_end() {
    let event = GcalEvent {
        ical_uid: Some(String::from("imported@example.org")),
        ..Default::default()
    };
    let Some(Err(err)) = refused(gcal_event_import(
        IO,
        &auth(),
        "primary",
        &event,
        &Default::default(),
    )) else {
        panic!("expected an invalid request error");
    };

    assert!(
        matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("start")),
        "got: {err}"
    );
}

#[test]
fn lists_the_instances_of_a_series() {
    let body = format!(r#"{{"items":[{EVENT}],"nextPageToken":"p2"}}"#);
    let params = GcalEventInstanceListParams {
        time_min: Some("2026-08-01T00:00:00Z"),
        time_max: Some("2026-09-01T00:00:00Z"),
        original_start: Some("2026-08-10T09:00:00+02:00"),
        time_zone: Some("Europe/Paris"),
        max_attendees: Some(5),
        max_results: Some(10),
        page_token: Some("p1"),
        show_deleted: true,
    };
    let (request, ret) = exchange(
        gcal_event_instance_list(IO, &auth(), "primary", "series-1", &params),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 1);

    assert!(
        request_line(&request)
            .starts_with("GET /calendar/v3/calendars/primary/events/series-1/instances?"),
        "got: {request}"
    );
    assert_query(&request, "originalStart=2026-08-10T09%3A00%3A00%2B02%3A00");
    assert_query(&request, "showDeleted=true");
    assert_query(&request, "maxResults=10");
}

#[test]
fn moves_an_event() {
    let (request, ret) = exchange(
        gcal_event_move(
            IO,
            &auth(),
            "primary",
            "ev1",
            "other@example.org",
            Some(GcalSendUpdates::All),
        ),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/calendars/primary/events/ev1/move?"),
        "got: {request}"
    );
    assert_query(&request, "destination=other%40example.org");
    assert_query(&request, "sendUpdates=all");
    assert!(request.contains("content-length: 0"), "got: {request}");
}

#[test]
fn refuses_a_blank_quick_add_text() {
    let Some(Err(err)) = refused(gcal_event_quick_add(IO, &auth(), "primary", "   ", None)) else {
        panic!("expected an invalid request error");
    };

    assert!(
        matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("empty")),
        "got: {err}"
    );
}

#[test]
fn watches_the_events_of_a_calendar() {
    let channel = GcalChannel {
        id: Some(String::from("chan-1")),
        channel_type: Some(GcalChannelType::WebHook),
        address: Some(String::from("https://hook.example.org/gcal")),
        ..Default::default()
    };
    let params = GcalEventListParams {
        single_events: true,
        ..Default::default()
    };
    let response = json_response("200 OK", r#"{"id":"chan-1","resourceId":"res-1"}"#);
    let (request, ret) = exchange(
        gcal_event_watch(IO, &auth(), "primary", &channel, &params),
        &response,
    );
    let out = ret.unwrap();

    assert_eq!(out.resource_id.as_deref(), Some("res-1"));

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/calendars/primary/events/watch?"),
        "got: {request}"
    );
    assert_query(&request, "singleEvents=true");
}

// --- representation ------------------------------------------------------

#[test]
fn lists_a_page_holding_values_it_does_not_know() {
    let event = r#"{"id":"ev2","status":"somethingNew","eventType":"somethingNew","visibility":"somethingNew","transparency":"somethingNew","start":{"date":"2026-08-10"},"end":{"date":"2026-08-11"},"attendees":[{"email":"jane@example.org","responseStatus":"somethingNew"}],"reminders":{"useDefault":false,"overrides":[{"method":"somethingNew","minutes":5}]},"conferenceData":{"entryPoints":[{"entryPointType":"somethingNew"}],"conferenceSolution":{"key":{"type":"somethingNew"}}}}"#;
    let body = format!(r#"{{"accessRole":"somethingNew","items":[{EVENT},{event}]}}"#);
    let (_, ret) = exchange(
        gcal_event_list(IO, &auth(), "primary", &Default::default()),
        &json_response("200 OK", &body),
    );
    let out = ret.unwrap();

    assert_eq!(out.items.len(), 2);
    assert_eq!(out.items[0].summary.as_deref(), Some("Standup"));

    // NOTE: a full update writes back what the listing read.
    let (request, _) = exchange(
        gcal_event_update(
            IO,
            &auth(),
            "primary",
            "ev2",
            &out.items[1],
            &Default::default(),
            None,
        ),
        &json_response("200 OK", event),
    );
    let written: serde_json::Value = serde_json::from_str(request_body(&request)).unwrap();
    let read: serde_json::Value = serde_json::from_str(event).unwrap();

    assert_eq!(written, read);
}

/// The whole request line of a listing and of a quick add: the order
/// of the parameters, the repeated keys and the encoding.
#[test]
fn writes_the_whole_query_of_a_listing_and_of_a_quick_add() {
    let private = [String::from("kind=io-gcal")];
    let params = GcalEventListParams {
        q: Some("stand up"),
        event_types: &[GcalEventType::Default, GcalEventType::OutOfOffice],
        ical_uid: Some("ev1@google.com"),
        time_min: Some("2026-08-01T00:00:00Z"),
        max_results: Some(50),
        order_by: Some(GcalEventOrderBy::StartTime),
        private_extended_property: &private,
        single_events: true,
        sync_token: Some("s/1+2="),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_event_list(IO, &auth(), "primary", &params),
        &json_response("200 OK", "{}"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "GET /calendar/v3/calendars/primary/events?q=stand+up&eventTypes=default&eventTypes=outOfOffice&iCalUID=ev1%40google.com&timeMin=2026-08-01T00%3A00%3A00Z&maxResults=50&orderBy=startTime&privateExtendedProperty=kind%3Dio-gcal&singleEvents=true&syncToken=s%2F1%2B2%3D"
    );

    let send_updates = Some(GcalSendUpdates::ExternalOnly);
    let (request, ret) = exchange(
        gcal_event_quick_add(IO, &auth(), "primary", "Lunch at 12pm", send_updates),
        &json_response("200 OK", EVENT),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "POST /calendar/v3/calendars/primary/events/quickAdd?text=Lunch+at+12pm&sendUpdates=externalOnly"
    );
}
