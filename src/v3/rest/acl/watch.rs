//! # Watch the access control rules (`acl.watch`)
//!
//! Watch the access control rules of a calendar for changes
//! (`acl.watch`).
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl/watch>

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_append};
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::{acl::list::GcalAclRuleListParams, channels::GcalChannel},
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine opening a notification channel on the access
/// control rules of a calendar (`acl.watch`).
///
/// Sends the `acl.watch` request from the given channel, which must
/// carry at least its id, its type and its address.
///
/// The params narrow the watched set exactly as they narrow a listing.
pub async fn gcal_acl_rule_watch<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    channel: &GcalChannel,
    params: &GcalAclRuleListParams<'_>,
) -> Result<GcalChannel, GcalSendError> {
    debug!("prepare calendar acl watch");
    trace!("calendar_id: {calendar_id:?}");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["calendars", calendar_id, "acl", "watch"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request_json(http_auth, "POST", url, channel, None)?;

    let out = gcal_send(io, request).await?;

    debug!("acl watch established");
    trace!("out: {out:?}");

    Ok(out)
}
