//! # List the settings of a user (`settings.list`)
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/settings/list>

use io_free::{io::Io, vocab::Yields};
use io_http::{coroutine::HttpSend, rfc3986::query::http_query_append};
use log::{debug, trace};
use secrecy::SecretString;
use serde::Serialize;

use crate::v3::{
    rest::settings::GcalSettings,
    send::{GcalSendError, gcal_api_url, gcal_request, gcal_send},
};

/// Query parameters for listing user settings (`settings.list`).
///
/// The same set drives [`crate::v3::rest::settings::watch`].
#[derive(Debug, Clone, Default, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalSettingListParams<'a> {
    /// The maximum number of settings to return per page.
    pub max_results: Option<u32>,
    /// The page token from a previous list response.
    pub page_token: Option<&'a str>,
    /// The sync token from the last page of a previous listing,
    /// restricting the response to what changed since then.
    pub sync_token: Option<&'a str>,
}

/// I/O-free coroutine listing the settings of a user
/// (`settings.list`).
///
/// Sends the `settings.list` request from the given query parameters.
pub async fn gcal_setting_list<V: Yields<HttpSend>>(
    io: Io<V>,
    http_auth: &SecretString,
    params: &GcalSettingListParams<'_>,
) -> Result<GcalSettings, GcalSendError> {
    debug!("prepare calendar settings listing");
    trace!("params: {params:?}");

    let mut url = gcal_api_url(&["users", "me", "settings"])?;
    http_query_append(&mut url, params)?;

    let request = gcal_request(http_auth, "GET", url)?;

    let out = gcal_send(io, request).await?;

    debug!("settings listed");
    trace!("out: {out:?}");

    Ok(out)
}
