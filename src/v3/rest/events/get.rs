//! # Get an event (`events.get`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/get>

use alloc::string::ToString;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::events::GcalEvent,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// I/O-free coroutine getting an event by id (`events.get`).
///
/// Sends the `events.get` request for the given calendar and event id.
///
/// `max_attendees` caps how many attendees come back, and `time_zone`
/// overrides the time zone the times are expressed in.
pub async fn gcal_event_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event_id: &str,
    max_attendees: Option<u32>,
    time_zone: Option<&str>,
) -> Result<GcalEvent, GcalSendError> {
    debug!("prepare calendar event retrieval");
    trace!("calendar_id: {calendar_id:?}");
    trace!("event_id: {event_id:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", event_id])?;

    if let Some(max_attendees) = max_attendees {
        url.query_pairs_mut()
            .append_pair("maxAttendees", &max_attendees.to_string());
    }

    if let Some(time_zone) = time_zone {
        url.query_pairs_mut().append_pair("timeZone", time_zone);
    }

    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("event retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
