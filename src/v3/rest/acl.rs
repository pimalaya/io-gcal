//! # Access control rules (`acl`)
//!
//! Access control rules (`acl`): list, get, insert, update, patch,
//! delete, watch.
//!
//! An ACL rule grants a scope (a user, a group, a domain or everyone) a
//! role on one calendar.
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference/acl>

use alloc::{string::String, vec::Vec};

use serde::{Deserialize, Serialize};

#[cfg(feature = "client")]
pub mod delete;
#[cfg(feature = "client")]
pub mod get;
#[cfg(feature = "client")]
pub mod insert;
#[cfg(feature = "client")]
pub mod list;
#[cfg(feature = "client")]
pub mod patch;
#[cfg(feature = "client")]
pub mod update;
#[cfg(feature = "client")]
pub mod watch;

/// The access control list of a calendar, one page of rules.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalAcl {
    /// Type of the collection, always `calendar#acl`.
    #[serde(default)]
    pub kind: Option<String>,
    /// ETag of the collection.
    #[serde(default)]
    pub etag: Option<String>,
    /// The rules of the current page.
    #[serde(default)]
    pub items: Vec<GcalAclRule>,
    /// The token retrieving the next page, absent on the last page.
    #[serde(default)]
    pub next_page_token: Option<String>,
    /// The token retrieving only what changed since this listing,
    /// present on the last page only.
    #[serde(default)]
    pub next_sync_token: Option<String>,
}

/// A rule granting one scope one role on a calendar.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalAclRule {
    /// Type of the resource, always `calendar#aclRule`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// ETag of the resource.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    /// Identifier of the rule, of the form `<scope type>:<scope value>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The extent to which calendar access is granted by this rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<GcalAclScope>,
    /// The role assigned to the scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<GcalAccessRole>,
}

/// The extent to which calendar access is granted by an ACL rule.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GcalAclScope {
    /// The type of the scope.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub scope_type: Option<GcalAclScopeType>,
    /// The email address of a user or group, or the name of a domain,
    /// depending on the scope type. Omitted for the default scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// The kind of grantee an ACL rule scope designates.
#[derive(Debug, Clone, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum GcalAclScopeType {
    /// The public scope, granting the role to everyone.
    Default,
    /// A single user, identified by email address.
    User,
    /// A group, identified by email address.
    Group,
    /// A whole domain, identified by name.
    Domain,
    /// A value this crate does not know, kept as the API spells it.
    #[serde(untagged)]
    Unknown(String),
}

/// The level of access a user has on a calendar.
///
/// The same ladder backs the role of an ACL rule, the effective access
/// role of a calendar list entry and the `minAccessRole` listing
/// filter. [`GcalAccessRole::None`] only ever appears on an ACL rule
/// and on the access role of an event listing, and is rejected as a
/// `minAccessRole`.
#[derive(Debug, Clone, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum GcalAccessRole {
    /// No access at all.
    None,
    /// Read access to free/busy information only.
    FreeBusyReader,
    /// Read access to the calendar, with private event details hidden.
    Reader,
    /// Read and write access, with private event details hidden.
    WriterWithoutPrivateAccess,
    /// Read and write access, with private event details visible.
    Writer,
    /// Manager access: everything a writer can do, plus modifying the
    /// access levels of other users.
    Owner,
    /// A value this crate does not know, kept as the API spells it.
    #[serde(untagged)]
    Unknown(String),
}

#[cfg(test)]
mod tests {
    use alloc::format;

    use serde_json::{from_str, to_string};

    use crate::v3::rest::{
        acl::{GcalAccessRole, GcalAclScopeType},
        tests::assert_keeps_unknown,
    };

    #[test]
    fn spells_out_every_access_role() {
        let roles = [
            ("none", GcalAccessRole::None),
            ("freeBusyReader", GcalAccessRole::FreeBusyReader),
            ("reader", GcalAccessRole::Reader),
            (
                "writerWithoutPrivateAccess",
                GcalAccessRole::WriterWithoutPrivateAccess,
            ),
            ("writer", GcalAccessRole::Writer),
            ("owner", GcalAccessRole::Owner),
        ];

        for (wire, role) in roles {
            let json = format!(r#""{wire}""#);
            assert_eq!(to_string(&role).unwrap(), json);
            assert_eq!(from_str::<GcalAccessRole>(&json).unwrap(), role, "{wire}");
        }
    }

    #[test]
    fn spells_out_every_scope_type() {
        let types = [
            ("default", GcalAclScopeType::Default),
            ("user", GcalAclScopeType::User),
            ("group", GcalAclScopeType::Group),
            ("domain", GcalAclScopeType::Domain),
        ];

        for (wire, scope_type) in types {
            let json = format!(r#""{wire}""#);
            assert_eq!(to_string(&scope_type).unwrap(), json);
            assert_eq!(
                from_str::<GcalAclScopeType>(&json).unwrap(),
                scope_type,
                "{wire}"
            );
        }
    }

    #[test]
    fn keeps_an_access_role_it_does_not_know() {
        assert_keeps_unknown::<GcalAccessRole>();
    }

    #[test]
    fn keeps_a_scope_type_it_does_not_know() {
        assert_keeps_unknown::<GcalAclScopeType>();
    }
}
