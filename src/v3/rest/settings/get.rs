//! # Get one setting of a user (`settings.get`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/settings/get>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::settings::GcalSetting,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// I/O-free coroutine getting one user setting by id
/// (`settings.get`).
///
/// Sends the `settings.get` request for the given setting id, such as
/// `timezone` or `weekStart`.
pub async fn gcal_setting_get<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    setting: &str,
) -> Result<GcalSetting, GcalSendError> {
    debug!("prepare calendar setting retrieval");
    trace!("setting: {setting:?}");

    let url = gcal_api_url(&["users", "me", "settings", setting])?;
    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("setting retrieved");
    trace!("out: {out:?}");

    Ok(out)
}
