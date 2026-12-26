//! # Empty a primary calendar (`calendars.clear`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendars/clear>

use alloc::vec::Vec;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request_with, gcal_send};

/// I/O-free coroutine deleting every event of a primary calendar
/// (`calendars.clear`).
///
/// Sends the `calendars.clear` request for the given calendar id.
///
/// Only a primary calendar can be cleared; a secondary one is emptied
/// by deleting it.
pub async fn gcal_calendar_clear<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar clear");
    trace!("calendar_id: {calendar_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id, "clear"])?;
    let content_type = Some("application/json");
    let request = gcal_request_with(http_auth, "POST", url, content_type, Vec::new(), None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar cleared");
    trace!("out: {out:?}");

    Ok(out)
}
