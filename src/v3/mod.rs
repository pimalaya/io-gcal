//! Google Calendar API v3.
//!
//! `rest` mirrors the REST resource tree (`acl`, `calendarList`,
//! `calendars`, `channels`, `colors`, `events`, `freebusy`,
//! `settings`); the sibling modules hold the exchange, the query
//! serializer and the client surfaces.

#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "client")]
pub mod query;
pub mod rest;
#[cfg(feature = "client")]
pub mod send;
