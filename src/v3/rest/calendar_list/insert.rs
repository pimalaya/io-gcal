//! # Subscribe a user to a calendar (`calendarList.insert`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendarList/insert>

use alloc::string::ToString;

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::calendar_list::GcalCalendarListEntry,
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine adding an existing calendar to a user's calendar
/// list (`calendarList.insert`).
///
/// Sends the `calendarList.insert` request from the given entry, whose
/// id is the only required field: an entry without one is refused
/// before anything is asked.
///
/// `color_rgb_format` must be set for the entry's explicit foreground
/// and background colours to be taken into account, rather than its
/// index-based colour id.
pub async fn gcal_calendar_list_entry_insert<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    entry: &GcalCalendarListEntry,
    color_rgb_format: Option<bool>,
) -> Result<GcalCalendarListEntry, GcalSendError> {
    debug!("prepare calendar list entry for creation");

    let id_is_empty = entry.id.as_ref().is_none_or(|id| id.trim().is_empty());

    if id_is_empty {
        let err = GcalSendError::InvalidRequest("Calendar id cannot be empty".into());
        return Err(err);
    }

    let mut url = gcal_api_url(&["users", "me", "calendarList"])?;

    if let Some(color_rgb_format) = color_rgb_format {
        url.query_pairs_mut()
            .append_pair("colorRgbFormat", &color_rgb_format.to_string());
    }

    let request = gcal_request_json(http_auth, "POST", url, entry, None)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar list entry created");
    trace!("out: {out:?}");

    Ok(out)
}
