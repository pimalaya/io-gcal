//! Unsubscribe a user from a calendar (`calendarList.delete`).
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
/// A 404 or a 410 after a lost connection may answer the caller's own
/// deletion: io-http's layer resends a DELETE once on a new connection
/// when a reused one fails before any byte of the response, and a first
/// attempt that landed left nothing for the second to delete. Read the
/// entry again before concluding.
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
