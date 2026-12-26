//! # Watch the settings of a user for changes (`settings.watch`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/settings/watch>

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_append};
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::{channels::GcalChannel, settings::list::GcalSettingListParams},
    send::{GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine opening a notification channel on the settings of
/// a user (`settings.watch`).
///
/// Sends the `settings.watch` request from the given channel, which
/// must carry at least its id, its type and its address.
///
/// The params narrow the watched set exactly as they narrow a listing.
pub async fn gcal_setting_watch<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    channel: &GcalChannel,
    params: &GcalSettingListParams<'_>,
) -> Result<GcalChannel, GcalSendError> {
    debug!("prepare calendar settings watch");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["users", "me", "settings", "watch"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request_json(http_auth, "POST", url, channel, None)?;

    let out = gcal_send(io, request).await?;

    debug!("settings watch established");
    trace!("out: {out:?}");

    Ok(out)
}
