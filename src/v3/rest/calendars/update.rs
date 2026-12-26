//! # Replace a calendar's metadata (`calendars.update`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendars/update>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendars::GcalCalendar,
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine replacing a calendar's metadata
/// (`calendars.update`).
///
/// Sends the `calendars.update` request, replacing the metadata of the
/// given calendar as a whole.
pub async fn gcal_calendar_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    calendar: &GcalCalendar,
) -> Result<GcalCalendar, GcalSendError> {
    debug!("prepare calendar for update");
    trace!("calendar_id: {calendar_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id])?;
    let request = gcal_request_json(http_auth, "PUT", url, calendar, None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar updated");
    trace!("out: {out:?}");

    Ok(out)
}
