//! # Unsubscribe a user from a calendar (`calendarList.delete`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendarList/delete>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request, gcal_send};

/// I/O-free coroutine removing one calendar from a user's calendar list
/// (`calendarList.delete`).
///
/// Sends the `calendarList.delete` request for the given calendar id.
///
/// This only unsubscribes the user; the calendar itself and its events
/// are left untouched.
///
/// A DELETE lost with a reused connection fails with the network error
/// that lost it, written once: io-http's layer never sends a write again,
/// since its first attempt may have landed. Read the entry again before
/// deleting it again: a landed deletion left nothing to delete, and a
/// second one fails with a 404 or a 410.
pub async fn gcal_calendar_list_entry_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar list entry deletion");
    trace!("calendar_id: {calendar_id:?}");

    let url = gcal_api_url(&["users", "me", "calendarList", calendar_id])?;
    let request = gcal_request(http_auth, "DELETE", url)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar list entry deleted");
    trace!("out: {out:?}");

    Ok(out)
}
