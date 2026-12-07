//! # Patch an event (`events.patch`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/patch>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::events::{GcalEvent, GcalSendUpdates},
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// Query parameters for patching an event (`events.patch`).
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalEventPatchParams {
    /// Who gets notified of the change by email.
    pub send_updates: Option<GcalSendUpdates>,
    /// The version of the conference data the client supports, `0` for
    /// none and `1` for the create requests it can honour. Conference
    /// data on the event is ignored when it is left unset.
    pub conference_data_version: Option<u8>,
    /// The version of the event labels the client supports; the event
    /// label id is only honoured when it is `1`.
    pub event_label_version: Option<u8>,
    /// The maximum number of attendees to return on the patched event.
    pub max_attendees: Option<u32>,
    /// Whether the client supports attachments; they are dropped
    /// otherwise.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub supports_attachments: bool,
}

/// I/O-free coroutine patching an event (`events.patch`).
///
/// Sends the `events.patch` request, merging only the fields the given
/// event sets into the event of the given id.
///
/// `if_match` gates the write on the etag a read returned, so a
/// concurrent change comes back as HTTP 412 rather than being merged
/// into; `None` patches unconditionally.
pub async fn gcal_event_patch<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event_id: &str,
    event: &GcalEvent,
    params: &GcalEventPatchParams,
    if_match: Option<&str>,
) -> Result<GcalEvent, GcalSendError> {
    debug!("prepare calendar event for patch");
    trace!("calendar_id: {calendar_id:?}");
    trace!("event_id: {event_id:?}");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", event_id])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request_json(http_auth, "PATCH", url, event, if_match)?;

    let out = gcal_send(io, request).await?;

    debug!("event patched");
    trace!("out: {out:?}");

    Ok(out)
}
