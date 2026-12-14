//! # Calendars
//!
//! The calendars (`calendars`), each coroutine driven by hand: the seven
//! methods and their validation.

mod scripted;

use io_gcal::v3::{
    rest::calendars::{
        GcalCalendar, clear::gcal_calendar_clear, delete::gcal_calendar_delete,
        insert::gcal_calendar_insert, transfer_ownership::gcal_calendar_transfer_ownership,
    },
    send::GcalSendError,
};

use crate::scripted::*;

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
