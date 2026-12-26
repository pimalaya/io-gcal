//! # Create an event (`events.insert`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/insert>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::events::{GcalEvent, GcalEventDateTime, GcalSendUpdates},
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// Query parameters for creating an event (`events.insert`).
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalEventInsertParams {
    /// Who gets notified of the new event by email.
    pub send_updates: Option<GcalSendUpdates>,
    /// The version of the conference data the client supports, `0` for
    /// none and `1` for the create requests it can honour. Conference
    /// data on the event is ignored when it is left unset.
    pub conference_data_version: Option<u8>,
    /// The version of the event labels the client supports; the event
    /// label id is only honoured when it is `1`.
    pub event_label_version: Option<u8>,
    /// The maximum number of attendees to return on the created event.
    pub max_attendees: Option<u32>,
    /// Whether the client supports attachments; they are dropped
    /// otherwise.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub supports_attachments: bool,
}

/// I/O-free coroutine creating an event (`events.insert`).
///
/// Sends the `events.insert` request from the given event, whose start
/// and end are the only required fields.
///
/// A timed recurring event additionally needs a time zone on both of
/// them, since that is what its recurrence is expanded in. An event
/// missing either is refused before anything is asked.
pub async fn gcal_event_insert<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event: &GcalEvent,
    params: &GcalEventInsertParams,
) -> Result<GcalEvent, GcalSendError> {
    debug!("prepare calendar event for creation");
    trace!("calendar_id: {calendar_id:?}");
    trace!("params: {params:?}");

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

    let mut url = gcal_api_url(&["calendars", calendar_id, "events"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request_json(http_auth, "POST", url, event, None)?;

    let out = gcal_send(io, request).await?;

    debug!("event created");
    trace!("out: {out:?}");

    Ok(out)
}
