//! # Create a secondary calendar (`calendars.insert`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendars/insert>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendars::GcalCalendar,
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine creating a secondary calendar
/// (`calendars.insert`).
///
/// Sends the `calendars.insert` request from the given calendar, whose
/// summary is the only required field: a calendar without one is
/// refused before anything is asked.
pub async fn gcal_calendar_insert<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar: &GcalCalendar,
) -> Result<GcalCalendar, GcalSendError> {
    debug!("prepare calendar for creation");

    let summary_is_empty = calendar
        .summary
        .as_ref()
        .is_none_or(|summary| summary.trim().is_empty());

    if summary_is_empty {
        let err = GcalSendError::InvalidRequest("Calendar summary cannot be empty".into());
        return Err(err);
    }

    let url = gcal_api_url(&["calendars"])?;
    let request = gcal_request_json(http_auth, "POST", url, calendar, None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar created");
    trace!("out: {out:?}");

    Ok(out)
}
