---
cairn: log
change: shared-query-serializer
landed: 2026-12-07
---

# The query serializer is io-http's

io-gcal drops its copy of the family's query serializer (src/v3/query.rs, one of the five the coroutine-v2 audit of 2026-12-06 found) for io-http's `rfc3986::query` (io-http `coroutine-v2` 08724f7), which `client` turns on with io-http's `serde` feature. `v3::query::append_query_pairs`, `to_query_pairs`, `to_field_pairs`, `is_false` and `GcalQueryError` are gone; the thirteen coroutines taking a parameter struct build their URL with `http_query_append`, `events.delete`, `events.move` and `events.quickAdd` serialize `sendUpdates` with `http_query_field_serialize`, and the parameter structs skip their flags with `http_query_is_false`.

The old copy swallowed a failure (`unwrap_or_default()`): parameters the serializer refused sent their request with no query. The sixteen sites now fail with `GcalSendError::InvalidRequest`, through `From<HttpQuerySerializeError> for GcalSendError`, the reason holding the serializer's message and no source returning it again (GUIDELINES crate-009). No parameter of the crate holds a value the serializer refuses today, so no call that worked fails now.

No URL changed: the suites of tests/ pass untouched, and `writes_the_whole_query_of_a_listing_and_of_a_quick_add` pins two whole request lines, the same on the code before. The pumps over `Http` (the example of src/lib.rs, src/script.rs, tests/common/mod.rs) take io-free's `ReadBufferNone` in place of `ReadBuffer::new(1, 1)`. The lock moved io-http from 8e83850 to 08724f7 and io-free from 45a7cce to 840cad1; io-http's entry gained `serde`.

Capabilities moved: requests ("Query parameters are serialized by io-http" added).

Verified by tests: `refuses_a_parameter_the_query_cannot_carry` (tests/send.rs), seen failing on the code before, where the URL came back bare; `writes_the_whole_query_of_a_listing_and_of_a_quick_add` (tests/events.rs), passing before and after; tests/query.rs removed, io-http's tests/query.rs holding its cases; every other test passes unchanged.
