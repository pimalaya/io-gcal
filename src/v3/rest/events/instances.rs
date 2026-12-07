//! # List the instances of a recurring event (`events.instances`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/events/instances>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::events::GcalEvents,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// Query parameters for listing the instances of a recurring event
/// (`events.instances`).
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalEventInstanceListParams<'a> {
    /// The lower bound, exclusive, on the end time of the returned
    /// instances, as an RFC 3339 timestamp.
    pub time_min: Option<&'a str>,
    /// The upper bound, exclusive, on the start time of the returned
    /// instances, as an RFC 3339 timestamp.
    pub time_max: Option<&'a str>,
    /// The original start time of the one instance to return, for the
    /// series that have moved instances.
    pub original_start: Option<&'a str>,
    /// The time zone the returned times are expressed in, defaulting to
    /// the time zone of the calendar.
    pub time_zone: Option<&'a str>,
    /// The maximum number of attendees to return per instance.
    pub max_attendees: Option<u32>,
    /// The maximum number of instances to return per page, 250 by
    /// default and 2500 at most.
    pub max_results: Option<u32>,
    /// The page token from a previous instances response.
    pub page_token: Option<&'a str>,
    /// Whether to include the cancelled instances of the series.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_deleted: bool,
}

/// I/O-free coroutine listing the instances of a recurring event
/// (`events.instances`).
///
/// Sends the `events.instances` request for the given recurring event.
pub async fn gcal_event_instance_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    event_id: &str,
    params: &GcalEventInstanceListParams<'_>,
) -> Result<GcalEvents, GcalSendError> {
    debug!("prepare calendar event instances listing");
    trace!("calendar_id: {calendar_id:?}");
    trace!("event_id: {event_id:?}");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "events", event_id, "instances"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("event instances listed");
    trace!("out: {out:?}");

    Ok(out)
}
