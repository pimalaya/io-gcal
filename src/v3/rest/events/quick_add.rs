//! # Create an event from a piece of text (`events.quickAdd`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/quickAdd>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_field_serialize};
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::events::{GcalEvent, GcalSendUpdates},
    send::{GcalSendError, gcal_api_url, gcal_request_with, gcal_send},
};

/// I/O-free coroutine creating an event from a piece of text
/// (`events.quickAdd`).
///
/// Sends the `events.quickAdd` request for the given text, which the
/// server parses into an event the way the Calendar UI does, as in
/// `Appointment at Somewhere on June 3rd 10am-10:25am`. A blank text is
/// refused before anything is asked.
pub async fn gcal_event_quick_add<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    text: &str,
    send_updates: Option<GcalSendUpdates>,
) -> Result<GcalEvent, GcalSendError> {
    debug!("prepare calendar event quick add");
    trace!("calendar_id: {calendar_id:?}");
    trace!("text: {text:?}");
    trace!("send_updates: {send_updates:?}");

    if text.trim().is_empty() {
        let err = GcalSendError::InvalidRequest("Quick add text cannot be empty".into());
        return Err(err);
    }

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", "quickAdd"])?;

    let send_updates = http_query_field_serialize("sendUpdates", &send_updates)?;

    url.query_pairs_mut().append_pair("text", text);
    url.query_pairs_mut().extend_pairs(send_updates);

    let content_type = Some("application/json");
    let request = gcal_request_with(http_auth, "POST", url, content_type, Vec::new(), None)?;

    let out = gcal_send(io, request).await?;

    debug!("event quick added");
    trace!("out: {out:?}");

    Ok(out)
}
