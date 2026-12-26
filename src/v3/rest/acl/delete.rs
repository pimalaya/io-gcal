//! # Delete an access control rule (`acl.delete`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl/delete>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request, gcal_send};

/// I/O-free coroutine deleting an access control rule by id
/// (`acl.delete`).
///
/// Sends the `acl.delete` request for the given calendar and rule id.
///
/// A DELETE lost with a reused connection fails with the network error
/// that lost it, written once: io-http's layer never sends a write again,
/// since its first attempt may have landed. Read the rule again before
/// deleting it again: a landed deletion left nothing to delete, and a
/// second one fails with a 404 or a 410.
pub async fn gcal_acl_rule_delete<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    calendar_id: &str,
    rule_id: &str,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar acl rule deletion");
    trace!("calendar_id: {calendar_id:?}");
    trace!("rule_id: {rule_id:?}");

    let url = gcal_api_url(&["calendars", calendar_id, "acl", rule_id])?;
    let request = gcal_request(http_auth, "DELETE", url)?;

    let out = gcal_send(io, request).await?;

    debug!("acl rule deleted");
    trace!("out: {out:?}");

    Ok(out)
}
