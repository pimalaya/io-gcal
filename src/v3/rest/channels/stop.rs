//! # Stop watching a resource through a channel (`channels.stop`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/channels/stop>

use io_free::{io::Io, vocab::Yields};
use io_http::coroutine::HttpSend;
use log::{debug, trace};
use secrecy::SecretString;

use crate::v3::{
    rest::channels::GcalChannel,
    send::{GcalNoResponse, GcalSendError, gcal_api_url, gcal_request_json, gcal_send},
};

/// I/O-free coroutine closing a notification channel
/// (`channels.stop`).
///
/// Sends the `channels.stop` request for the given channel, which must
/// carry at least its id and resource id.
pub async fn gcal_channel_stop<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    channel: &GcalChannel,
) -> Result<GcalNoResponse, GcalSendError> {
    debug!("prepare calendar channel stop");

    let url = gcal_api_url(&["channels", "stop"])?;
    let request = gcal_request_json(http_auth, "POST", url, channel, None)?;

    let out = gcal_send(io, request).await?;

    debug!("channel stopped");
    trace!("out: {out:?}");

    Ok(out)
}
