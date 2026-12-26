//! # Patch a calendar's metadata (`calendars.patch`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendars/patch>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendars::GcalCalendar,
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine patching a calendar's metadata
/// (`calendars.patch`).
///
/// Sends the `calendars.patch` request, merging only the fields the
/// given calendar sets.
pub async fn gcal_calendar_patch<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    calendar: &GcalCalendar,
) -> Result<GcalCalendar, GcalSendError> {
    debug!("prepare calendar for patch");
    trace!("calendar_id: {calendar_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id])?;
    let request = gcal_request_json(http_auth, "PATCH", url, calendar, None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar patched");
    trace!("out: {out:?}");

    Ok(out)
}
