//! # Notification channels
//!
//! The notification channels (`channels`), driven by hand: the stop
//! method.

mod scripted;

use io_gcal::v3::rest::channels::{GcalChannel, stop::gcal_channel_stop};

use crate::scripted::*;

#[test]
fn stops_a_channel() {
    let channel = GcalChannel {
        id: Some(String::from("chan-1")),
        resource_id: Some(String::from("res-1")),
        ..Default::default()
    };
    let (request, ret) = exchange(
        gcal_channel_stop(IO, &auth(), &channel),
        &empty_response("204 No Content"),
    );

    ret.unwrap();

    assert_eq!(request_line(&request), "POST /calendar/v3/channels/stop");
    // NOTE: stopping needs both ids, since the channel id alone does
    // not tell the server which resource the channel was opened on.
    assert_eq!(
        request_body(&request),
        r#"{"id":"chan-1","resourceId":"res-1"}"#
    );
}
