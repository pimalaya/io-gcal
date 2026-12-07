//! # Calendars
//!
//! Offline coverage of the calendars (`calendars`): the seven methods,
//! their validation and the calendar representation.

mod scripted;

use io_gcal::v3::{
    rest::calendars::{
        GcalCalendar, GcalConferenceProperties, GcalConferenceSolutionType, GcalEventLabel,
        GcalLabelProperties, clear::gcal_calendar_clear, delete::gcal_calendar_delete,
        get::gcal_calendar_get, insert::gcal_calendar_insert, patch::gcal_calendar_patch,
        transfer_ownership::gcal_calendar_transfer_ownership, update::gcal_calendar_update,
    },
    send::GcalSendError,
};

use crate::scripted::*;

const CALENDAR: &str = r#"{"kind":"calendar#calendar","etag":"\"tag-1\"","id":"cal-1@group.calendar.google.com","summary":"Team","description":"The team calendar","location":"Paris","timeZone":"Europe/Paris","conferenceProperties":{"allowedConferenceSolutionTypes":["hangoutsMeet"]}}"#;

#[test]
fn gets_a_calendar() {
    let (request, ret) = exchange(
        gcal_calendar_get(IO, &auth(), "primary"),
        &json_response("200 OK", CALENDAR),
    );
    let out = ret.unwrap();

    assert_eq!(out.summary.as_deref(), Some("Team"));
    assert_eq!(out.time_zone.as_deref(), Some("Europe/Paris"));
    assert_eq!(
        out.conference_properties
            .map(|properties| properties.allowed_conference_solution_types),
        Some(vec![GcalConferenceSolutionType::HangoutsMeet])
    );

    assert_eq!(request_line(&request), "GET /calendar/v3/calendars/primary");
}

#[test]
fn inserts_a_calendar() {
    let calendar = GcalCalendar {
        summary: Some(String::from("Team")),
        time_zone: Some(String::from("Europe/Paris")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_insert(IO, &auth(), &calendar),
        &json_response("200 OK", CALENDAR),
    );
    let out = ret.unwrap();

    assert_eq!(out.id.as_deref(), Some("cal-1@group.calendar.google.com"));

    assert_eq!(request_line(&request), "POST /calendar/v3/calendars");
    assert_eq!(
        request_body(&request),
        r#"{"summary":"Team","timeZone":"Europe/Paris"}"#
    );
}

#[test]
fn refuses_a_calendar_without_a_summary() {
    for calendar in [
        GcalCalendar::default(),
        GcalCalendar {
            summary: Some(String::from("   ")),
            ..Default::default()
        },
    ] {
        let Some(Err(err)) = refused(gcal_calendar_insert(IO, &auth(), &calendar)) else {
            panic!("expected an invalid request error");
        };

        assert!(
            matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("summary")),
            "got: {err}"
        );
    }
}

#[test]
fn updates_a_calendar() {
    let calendar = GcalCalendar {
        summary: Some(String::from("Renamed")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_update(IO, &auth(), "cal-1", &calendar),
        &json_response("200 OK", CALENDAR),
    );

    ret.unwrap();

    assert_eq!(request_line(&request), "PUT /calendar/v3/calendars/cal-1");
    assert_eq!(request_body(&request), r#"{"summary":"Renamed"}"#);
}

#[test]
fn patches_a_calendar() {
    let calendar = GcalCalendar {
        description: Some(String::from("Patched")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_calendar_patch(IO, &auth(), "cal-1", &calendar),
        &json_response("200 OK", CALENDAR),
    );

    ret.unwrap();

    assert_eq!(request_line(&request), "PATCH /calendar/v3/calendars/cal-1");
    assert_eq!(request_body(&request), r#"{"description":"Patched"}"#);
}

#[test]
fn deletes_a_calendar() {
    let (request, ret) = exchange(
        gcal_calendar_delete(IO, &auth(), "cal-1"),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "DELETE /calendar/v3/calendars/cal-1"
    );
}

#[test]
fn clears_a_calendar() {
    let (request, ret) = exchange(
        gcal_calendar_clear(IO, &auth(), "primary"),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(
        request_line(&request),
        "POST /calendar/v3/calendars/primary/clear"
    );
    // NOTE: a bodiless POST still announces its content type, and its
    // zero length, or the server waits for a body that never comes.
    assert!(request.contains("content-length: 0"), "got: {request}");
}

#[test]
fn transfers_the_ownership_of_a_calendar() {
    let (request, ret) = exchange(
        gcal_calendar_transfer_ownership(IO, &auth(), "cal-1", "new@example.org", true),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert!(
        request_line(&request).starts_with("POST /calendar/v3/calendars/cal-1/transferOwnership?"),
        "got: {request}"
    );
    assert_query(&request, "newDataOwner=new%40example.org");
    assert_query(&request, "useAdminAccess=true");
}

#[test]
fn round_trips_the_event_labels_of_a_calendar() {
    let calendar = GcalCalendar {
        summary: Some(String::from("Labelled")),
        label_properties: Some(GcalLabelProperties {
            event_labels: vec![GcalEventLabel {
                name: Some(String::from("Focus")),
                background_color: Some(String::from("#039be5")),
                ..Default::default()
            }],
        }),
        conference_properties: Some(GcalConferenceProperties {
            allowed_conference_solution_types: vec![
                GcalConferenceSolutionType::HangoutsMeet,
                GcalConferenceSolutionType::AddOn,
            ],
        }),
        ..Default::default()
    };

    let json = serde_json::to_string(&calendar).unwrap();
    assert!(
        json.contains(r##""backgroundColor":"#039be5""##),
        "got: {json}"
    );
    assert!(
        json.contains(r#""allowedConferenceSolutionTypes":["hangoutsMeet","addOn"]"#),
        "got: {json}"
    );

    let reparsed: GcalCalendar = serde_json::from_str(&json).unwrap();
    assert_eq!(calendar, reparsed);
}

#[test]
fn spells_out_every_conference_solution_type() {
    let types = [
        ("eventHangout", GcalConferenceSolutionType::EventHangout),
        (
            "eventNamedHangout",
            GcalConferenceSolutionType::EventNamedHangout,
        ),
        ("hangoutsMeet", GcalConferenceSolutionType::HangoutsMeet),
        ("addOn", GcalConferenceSolutionType::AddOn),
    ];

    for (wire, solution_type) in types {
        let json = format!(r#""{wire}""#);
        assert_eq!(serde_json::to_string(&solution_type).unwrap(), json);
        assert_eq!(
            serde_json::from_str::<GcalConferenceSolutionType>(&json).unwrap(),
            solution_type,
            "{wire}"
        );
    }
}

#[test]
fn keeps_a_conference_solution_type_it_does_not_know() {
    assert_keeps_unknown::<GcalConferenceSolutionType>();
}
