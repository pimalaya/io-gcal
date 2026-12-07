//! # Get a calendar (`calendars.get`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendars/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendars::GcalCalendar,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// I/O-free coroutine getting a calendar by id (`calendars.get`).
///
/// Sends the `calendars.get` request for the given calendar id.
pub async fn gcal_calendar_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
) -> Result<GcalCalendar, GcalSendError> {
    debug!("prepare calendar retrieval");
    trace!("calendar_id: {calendar_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id])?;
    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
