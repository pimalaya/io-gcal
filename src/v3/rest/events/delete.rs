//! # Delete an event (`events.delete`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/delete>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_field_serialize};
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::events::GcalSendUpdates,
    send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request_with, gcal_send},
};

/// I/O-free coroutine deleting an event by id (`events.delete`).
///
/// Sends the `events.delete` request for the given calendar and event
/// id.
///
/// `send_updates` chooses who gets notified of the cancellation by
/// email, and `if_match` gates the deletion on the etag a read
/// returned, so an event that changed since comes back as HTTP 412
/// rather than vanishing.
///
/// A DELETE lost with a reused connection fails with the network error
/// that lost it, written once: io-http's layer never sends a write again,
/// since its first attempt may have landed. Read the event again before
/// deleting it again: a landed deletion moved the etag or left nothing to
/// delete, and a second one fails with a 412 (with `if_match`) or a 404 or
/// a 410 (without).
pub async fn gcal_event_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event_id: &str,
    send_updates: Option<GcalSendUpdates>,
    if_match: Option<&str>,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar event deletion");
    trace!("calendar_id: {calendar_id:?}");
    trace!("event_id: {event_id:?}");
    trace!("send_updates: {send_updates:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", event_id])?;

    if let Some(send_updates) = send_updates {
        let send_updates = http_query_field_serialize("sendUpdates", &send_updates)?;
        url.query_pairs_mut().extend_pairs(send_updates);
    }

    let request = gcal_request_with(http_auth, "DELETE", url, None, Vec::new(), if_match)?;

    let out = gcal_send(io, request).await?;

    debug!("event deleted");
    trace!("out: {out:?}");

    Ok(out)
}
