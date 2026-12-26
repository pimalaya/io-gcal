//! # Move an event to another calendar (`events.move`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/move>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_field_serialize};
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::events::{GcalEvent, GcalSendUpdates},
    send::{GcalSendError, gcal_api_url, gcal_request_with, gcal_send},
};

/// I/O-free coroutine moving an event to another calendar
/// (`events.move`).
///
/// Sends the `events.move` request for the given event and destination
/// calendar.
///
/// Only a single, non-recurring event can be moved, and both calendars
/// must have the same organizer.
pub async fn gcal_event_move<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event_id: &str,
    destination: &str,
    send_updates: Option<GcalSendUpdates>,
) -> Result<GcalEvent, GcalSendError> {
    debug!("prepare calendar event move");
    trace!("calendar_id: {calendar_id:?}");
    trace!("event_id: {event_id:?}");
    trace!("destination: {destination:?}");
    trace!("send_updates: {send_updates:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", event_id, "move"])?;

    let send_updates = http_query_field_serialize("sendUpdates", &send_updates)?;

    url.query_pairs_mut()
        .append_pair("destination", destination);
    url.query_pairs_mut().extend_pairs(send_updates);

    let content_type = Some("application/json");
    let request = gcal_request_with(http_auth, "POST", url, content_type, Vec::new(), None)?;

    let out = gcal_send(io, request).await?;

    debug!("event moved");
    trace!("out: {out:?}");

    Ok(out)
}
