//! # Get one entry of a user's calendar list (`calendarList.get`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendarList/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendar_list::GcalCalendarListEntry,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// I/O-free coroutine getting one calendar list entry by calendar id
/// (`calendarList.get`).
///
/// Sends the `calendarList.get` request for the given calendar id.
pub async fn gcal_calendar_list_entry_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
) -> Result<GcalCalendarListEntry, GcalSendError> {
    debug!("prepare calendar list entry retrieval");
    trace!("calendar_id: {calendar_id:?}");

    let url = gcal_api_url(&["users", "me", "calendarList", calendar_id])?;
    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar list entry retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
