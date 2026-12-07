//! # List the calendar list of a user (`calendarList.list`)
//!
//! List the calendars of a user's calendar list
//! (`calendarList.list`).
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/calendarList/list>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::{acl::GcalAccessRole, calendar_list::GcalCalendarList},
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// Query parameters for listing the calendar list
/// (`calendarList.list`).
///
/// The same set drives [`crate::v3::rest::calendar_list::watch`].
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalCalendarListEntryListParams<'a> {
    /// The maximum number of entries to return per page.
    pub max_results: Option<u32>,
    /// The minimum access role the user must have on the returned
    /// calendars. The API rejects [`GcalAccessRole::None`] here.
    pub min_access_role: Option<GcalAccessRole>,
    /// The page token from a previous list response.
    pub page_token: Option<&'a str>,
    /// Whether to include the entries deleted from the calendar list.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_deleted: bool,
    /// Whether to include the entries hidden from the calendar list.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_hidden: bool,
    /// Whether to restrict the response to the calendars of the user's
    /// own organization.
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_own_organization_only: bool,
    /// The sync token from the last page of a previous listing,
    /// restricting the response to what changed since then.
    pub sync_token: Option<&'a str>,
}

/// I/O-free coroutine listing the entries of a user's calendar list
/// (`calendarList.list`).
///
/// Sends the `calendarList.list` request from the given query
/// parameters.
pub async fn gcal_calendar_list_entry_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    params: &GcalCalendarListEntryListParams<'_>,
) -> Result<GcalCalendarList, GcalSendError> {
    debug!("prepare calendar list listing");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["users", "me", "calendarList"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("calendar list listed");
    trace!("out: {out:?}");

    Ok(out)
}
