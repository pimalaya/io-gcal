---
cairn: change
id: family-rulings-2026-12-07
status: landed
created: 2026-12-07
---

# The family rulings of 2026-12-07

## Why

The owner's review of io-smtp on 2026-12-07 ruled for the whole family (io-free cairn/changes/family-migration, "Owner rulings, 2026-12-07"), io-smtp being the reference. Four of them apply to io-gcal: where the tests live, the name of the client options, the split of src/v3/client.rs, and the layout guard.

## What

- Ruling 1: src/ keeps only the unit tests of private items. The scripted host (src/script.rs) moves to tests/scripted/mod.rs, merged with the offline host of tests/common/mod.rs; the public-API tests of src/v3/client.rs and src/v3/send.rs join tests/client.rs and tests/send.rs, those of src/v3/rest/events/ical.rs a new tests/ical.rs. The iCalendar tests reading a private const or function stay in src/.
- Ruling 2: `GcalClientStdOptions` becomes `GcalClientOptions`: it holds pimalaya-stream's `Tls` and `Proxy`, no blocking runtime.
- Ruling 3: src/v3/client.rs mixed the traits, the error, the options and the std client. The traits and `IO` stay in client.rs; client/error.rs holds `GcalClientError`, client/std.rs `GcalClientStd`, client/connect.rs `GcalClientOptions` and `GCAL_READ_TIMEOUT` behind a new `connect` feature (pimalaya-stream with `std`, without `net`), which `std` implies. No re-export.
- Ruling 5: every module opens with a `//! # Title` header, imports and items follow GUIDELINES crate-004 and crate-010, checked by .github/scripts/check-rust-layout.sh.

## Not done

- No `prepare` in client/connect.rs: io-smtp's prepares a session-open coroutine, while the Calendar client opens its connections lazily inside io-http's layer, so nothing runtime-free is left to prepare beyond the options themselves.
- The existing tests/ files keep their grouping, one per REST resource.
- src/v3/rest/freebusy.rs:112 stays a guard hit: `GcalError` is the wire resource of a free/busy error (the reference names it so), not a Rust error type, and moving it above the request it belongs to would misread the file.
