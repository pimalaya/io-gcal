//! # List the access control rules of a calendar (`acl.list`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl/list>

use io_free::{io::Io, vocab::Yields};
use io_http::{
    coroutine::HttpSend,
    rfc3986::query::{http_query_append, http_query_is_false},
};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::acl::GcalAcl,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// Query parameters for listing access control rules (`acl.list`).
///
/// The same set drives [`crate::v3::rest::acl::watch`].
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalAclRuleListParams<'a> {
    /// The maximum number of rules to return per page.
    pub max_results: Option<u32>,
    /// The page token from a previous list response.
    pub page_token: Option<&'a str>,
    /// Whether to include deleted rules, with their role set to
    /// [`crate::v3::rest::acl::GcalAccessRole::None`].
    #[serde(skip_serializing_if = "http_query_is_false")]
    pub show_deleted: bool,
    /// The sync token from the last page of a previous listing,
    /// restricting the response to what changed since then.
    pub sync_token: Option<&'a str>,
}

/// I/O-free coroutine listing the access control rules of a calendar
/// (`acl.list`).
///
/// Sends the `acl.list` request for the given calendar.
pub async fn gcal_acl_rule_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    params: &GcalAclRuleListParams<'_>,
) -> Result<GcalAcl, GcalSendError> {
    debug!("prepare calendar acl listing");
    trace!("calendar_id: {calendar_id:?}");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "acl"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("acl listed");
    trace!("out: {out:?}");

    Ok(out)
}
