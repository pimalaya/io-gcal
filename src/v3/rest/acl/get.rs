//! # Get an access control rule (`acl.get`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::acl::GcalAclRule,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// I/O-free coroutine getting an access control rule by id
/// (`acl.get`).
///
/// Sends the `acl.get` request for the given calendar and rule id.
pub async fn gcal_acl_rule_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    rule_id: &str,
) -> Result<GcalAclRule, GcalSendError> {
    debug!("prepare calendar acl rule retrieval");
    trace!("calendar_id: {calendar_id:?}");
    trace!("rule_id: {rule_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id, "acl", rule_id])?;
    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("acl rule retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
