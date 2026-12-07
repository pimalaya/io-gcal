//! # Import an event into a calendar (`events.import`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/import>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::events::{GcalEvent, GcalEventDateTime},
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// Query parameters for importing an event (`events.import`).
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalEventImportParams {
    /// The version of the conference data the client supports, `0` for
    /// none and `1` for the create requests it can honour. Conference
    /// data on the event is ignored when it is left unset.
    pub conference_data_version: Option<u8>,
    /// The version of the event labels the client supports; the event
    /// label id is only honoured when it is `1`.
    pub event_label_version: Option<u8>,
    /// Whether the client supports attachments; they are dropped
    /// otherwise.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub supports_attachments: bool,
}

/// I/O-free coroutine importing an existing event into a calendar
/// (`events.import`).
///
/// Sends the `events.import` request from the given event.
///
/// Importing adds a private copy of an event that already exists
/// elsewhere, so the event must carry its RFC 5545 unique identifier
/// along with its start and end, and a time zone on both of them when
/// it is a timed recurring event; one that does not is refused before
/// anything is asked. Only an event whose type is
/// [`crate::v3::rest::events::GcalEventType::Default`] can be imported.
pub async fn gcal_event_import<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event: &GcalEvent,
    params: &GcalEventImportParams,
) -> Result<GcalEvent, GcalSendError> {
    debug!("prepare calendar event for import");
    trace!("calendar_id: {calendar_id:?}");
    trace!("params: {params:?}");

    let ical_uid_is_empty = event
        .ical_uid
        .as_ref()
        .is_none_or(|ical_uid| ical_uid.trim().is_empty());

    if ical_uid_is_empty {
        let err = GcalSendError::InvalidRequest("Imported event requires an iCalUID".into());
        return Err(err);
    }

    if event.start.is_none() || event.end.is_none() {
        let err = GcalSendError::InvalidRequest("Event start and end are required".into());
        return Err(err);
    }

    let start_unanchored = event
        .start
        .as_ref()
        .is_some_and(GcalEventDateTime::is_timed_without_time_zone);
    let end_unanchored = event
        .end
        .as_ref()
        .is_some_and(GcalEventDateTime::is_timed_without_time_zone);

    if !event.recurrence.is_empty() && (start_unanchored || end_unanchored) {
        let err =
            GcalSendError::InvalidRequest("Recurring event start and end need a time zone".into());
        return Err(err);
    }

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", "import"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request_json(http_auth, "POST", url, event, None)?;

    let out = gcal_send(io, request).await?;

    debug!("event imported");
    trace!("out: {out:?}");

    Ok(out)
}
