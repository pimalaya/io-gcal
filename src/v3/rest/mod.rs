//! # Google Calendar REST API
//!
//! Google Calendar REST API, mirroring the reference tree: each
//! resource is a module and each method a file named after the API
//! method in snake_case.
//!
//! <https://developers.google.com/workspace/calendar/api/v3/reference>

pub mod acl;
pub mod calendar_list;
pub mod calendars;
pub mod channels;
pub mod colors;
pub mod events;
pub mod freebusy;
pub mod settings;

#[cfg(test)]
mod tests {
    use core::fmt::Debug;

    use alloc::format;

    use serde::{Serialize, de::DeserializeOwned};
    use serde_json::{from_str, to_string};

    /// Asserts that an enum reads a value it does not know, and writes it
    /// back as it read it.
    pub(crate) fn assert_keeps_unknown<T>()
    where
        T: DeserializeOwned + Serialize + Debug,
    {
        let json = r#""somethingNew""#;
        let value: T = from_str(json).expect("an unknown value should read");

        assert_eq!(format!("{value:?}"), r#"Unknown("somethingNew")"#);
        assert_eq!(to_string(&value).unwrap(), json);
    }
}
