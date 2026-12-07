//! # Replace a calendar list entry (`calendarList.update`)
//!
//! Replace one entry of a user's calendar list
//! (`calendarList.update`).
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendarList/update>

use alloc::string::ToString;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendar_list::GcalCalendarListEntry,
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine replacing one calendar list entry
/// (`calendarList.update`).
///
/// Sends the `calendarList.update` request, replacing the entry of the
/// given calendar id as a whole.
///
/// `color_rgb_format` must be set for the entry's explicit foreground
/// and background colours to be taken into account, rather than its
/// index-based colour id.
pub async fn gcal_calendar_list_entry_update<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    entry: &GcalCalendarListEntry,
    color_rgb_format: Option<bool>,
) -> Result<GcalCalendarListEntry, GcalSendError> {
    debug!("prepare calendar list entry for update");
    trace!("calendar_id: {calendar_id:?}");

    let mut url = gcal_api_url(&["users", "me", "calendarList", calendar_id])?;

    if let Some(color_rgb_format) = color_rgb_format {
        url.query_pairs_mut()
            .append_pair("colorRgbFormat", &color_rgb_format.to_string());
    }

    let request = gcal_request_json(http_auth, "PUT", url, entry, None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar list entry updated");
    trace!("out: {out:?}");

    Ok(out)
}
