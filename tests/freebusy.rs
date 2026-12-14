//! # Free/busy query
//!
//! The free/busy query (`freebusy`), driven by hand: the request body
//! and its validation.

mod scripted;

use io_gcal::v3::{
    rest::freebusy::{GcalFreeBusyRequest, GcalFreeBusyRequestItem, query::gcal_free_busy_query},
    send::GcalSendError,
};

use crate::scripted::*;

fn request() -> GcalFreeBusyRequest {
    GcalFreeBusyRequest {
        time_min: Some(String::from("2026-08-01T00:00:00Z")),
        time_max: Some(String::from("2026-08-02T00:00:00Z")),
        items: vec![GcalFreeBusyRequestItem {
            id: Some(String::from("primary")),
        }],
        ..Default::default()
    }
}

#[test]
fn sends_the_expansion_caps() {
    let query = GcalFreeBusyRequest {
        group_expansion_max: Some(100),
        calendar_expansion_max: Some(50),
        time_zone: Some(String::from("Europe/Paris")),
        ..request()
    };
    let (http, ret) = exchange(
        gcal_free_busy_query(IO, &auth(), &query),
        &json_response("200 OK", "{}"),
    );

    ret.unwrap();

    let body = request_body(&http);
    assert!(body.contains(r#""groupExpansionMax":100"#), "got: {body}");
    assert!(body.contains(r#""calendarExpansionMax":50"#), "got: {body}");
    assert!(body.contains(r#""timeZone":"Europe/Paris""#), "got: {body}");
}

#[test]
fn refuses_a_query_without_any_calendar() {
    let Some(Err(err)) = refused(gcal_free_busy_query(
        IO,
        &auth(),
        &GcalFreeBusyRequest::default(),
    )) else {
        panic!("expected an invalid request error");
    };

    assert!(
        matches!(err, GcalSendError::InvalidRequest(ref message) if message.contains("calendar")),
        "got: {err}"
    );
}
