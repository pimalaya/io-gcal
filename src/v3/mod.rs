//! # Google Calendar API v3
//!
//! `rest` mirrors the REST resource tree (`acl`, `calendarList`,
//! `calendars`, `channels`, `colors`, `events`, `freebusy`,
//! `settings`); the sibling modules hold the exchange, and the commands
//! extending io-free's runners with the session they are lent.

#[cfg(feature = "client")]
pub mod client;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
