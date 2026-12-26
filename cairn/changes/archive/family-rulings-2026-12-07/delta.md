---
cairn: delta
change: family-rulings-2026-12-07
---

## ADDED Requirements

- client.md: "The client modules split by concern" (client.rs, client/error.rs, client/std.rs, client/connect.rs, the `connect` feature).
- testing.md (new capability): "Public-API tests live in tests/" and "The scripted hosts".

## MODIFIED Requirements

- client.md, "The std client keeps one connection per origin": `GcalClientStd::new` takes `GcalClientOptions`, the 60 s default named `GCAL_READ_TIMEOUT`.

## REMOVED Requirements

None.
