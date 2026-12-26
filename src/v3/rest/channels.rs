//! # Notification channels (`channels`): stop
//!
//! A channel is the push subscription a `watch` method opens on a
//! resource. Every `watch` takes a channel as request body and returns
//! the established one; [`stop`] closes it.
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/channels>

use core::fmt;

use alloc::{collections::BTreeMap, string::String};

use serde::{Deserialize, Serialize};

#[cfg(feature = "client")]
pub mod stop;

/// A notification channel watching a Calendar resource for changes.
///
/// Its token is redacted in [`fmt::Debug`].
#[derive(Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalChannel {
    /// Type of the resource, always `api#channel`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// A UUID or similar unique string identifying this channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Opaque id of the watched resource, stable across API versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    /// Version-specific identifier of the watched resource.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_uri: Option<String>,
    /// Arbitrary string delivered to the target address with every
    /// notification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Expiration of the channel, as a Unix timestamp in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiration: Option<String>,
    /// Delivery mechanism of the channel.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub channel_type: Option<GcalChannelType>,
    /// Address the notifications are delivered to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Whether the notifications carry a payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<bool>,
    /// Additional parameters controlling the delivery behaviour.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
}

impl fmt::Debug for GcalChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GcalChannel")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .field("resource_id", &self.resource_id)
            .field("resource_uri", &self.resource_uri)
            .field("token", &self.token.as_ref().map(|_| "[REDACTED]"))
            .field("expiration", &self.expiration)
            .field("channel_type", &self.channel_type)
            .field("address", &self.address)
            .field("payload", &self.payload)
            .field("params", &self.params)
            .finish()
    }
}

/// Delivery mechanism of a notification channel.
#[derive(Debug, Clone, Deserialize, Serialize, Eq, PartialEq)]
pub enum GcalChannelType {
    /// Notifications are delivered as HTTP requests to the channel
    /// address. The API also accepts the `webhook` spelling, which
    /// deserializes into this same variant.
    #[serde(rename = "web_hook", alias = "webhook")]
    WebHook,
    /// A value this crate does not know, kept as the API spells it.
    #[serde(untagged)]
    Unknown(String),
}

#[cfg(test)]
mod tests {
    use alloc::{format, string::String};

    use serde_json::{from_str, to_string};

    use crate::v3::rest::{
        channels::{GcalChannel, GcalChannelType},
        tests::assert_keeps_unknown,
    };

    #[test]
    fn serializes_a_whole_channel() {
        let channel = GcalChannel {
            id: Some(String::from("chan-1")),
            channel_type: Some(GcalChannelType::WebHook),
            address: Some(String::from("https://hook.example.org/gcal")),
            token: Some(String::from("shared-secret")),
            payload: Some(true),
            params: [(String::from("ttl"), String::from("3600"))]
                .into_iter()
                .collect(),
            ..Default::default()
        };

        let json = to_string(&channel).unwrap();
        assert!(json.contains(r#""type":"web_hook""#), "got: {json}");
        assert!(json.contains(r#""params":{"ttl":"3600"}"#), "got: {json}");

        let reparsed: GcalChannel = from_str(&json).unwrap();
        assert_eq!(channel, reparsed);
    }

    #[test]
    fn parses_an_established_channel() {
        let json = r#"{"kind":"api#channel","id":"chan-1","resourceId":"res-1","resourceUri":"https://www.googleapis.com/calendar/v3/calendars/primary/events?alt=json","expiration":"1780000000000"}"#;
        let channel: GcalChannel = from_str(json).unwrap();

        assert_eq!(channel.kind.as_deref(), Some("api#channel"));
        assert_eq!(channel.resource_id.as_deref(), Some("res-1"));
        assert_eq!(channel.expiration.as_deref(), Some("1780000000000"));
        assert!(channel.resource_uri.is_some());
    }

    #[test]
    fn accepts_both_spellings_of_the_webhook_type() {
        for json in [r#"{"type":"web_hook"}"#, r#"{"type":"webhook"}"#] {
            let channel: GcalChannel = from_str(json).unwrap();
            assert_eq!(
                channel.channel_type,
                Some(GcalChannelType::WebHook),
                "{json}"
            );
        }

        // NOTE: reading accepts both, writing settles on the documented one.
        let channel = GcalChannel {
            channel_type: Some(GcalChannelType::WebHook),
            ..Default::default()
        };
        assert_eq!(to_string(&channel).unwrap(), r#"{"type":"web_hook"}"#);
    }

    #[test]
    fn keeps_a_channel_type_it_does_not_know() {
        assert_keeps_unknown::<GcalChannelType>();
    }

    #[test]
    fn hides_the_token_of_a_channel_from_its_debug() {
        let channel = GcalChannel {
            id: Some(String::from("chan-1")),
            token: Some(String::from("secret-token")),
            ..Default::default()
        };
        let debug = format!("{channel:?}");

        assert!(!debug.contains("secret-token"), "{debug}");
        assert!(debug.contains("[REDACTED]"), "{debug}");
        assert!(debug.contains("chan-1"), "{debug}");

        // NOTE: an absent token stays told apart from a hidden one.
        let debug = format!("{:?}", GcalChannel::default());
        assert!(!debug.contains("[REDACTED]"), "{debug}");
    }
}
