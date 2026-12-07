---
cairn: tasks
change: shared-query-serializer
---

# Tasks

- [x] Test `refuses_a_parameter_the_query_cannot_carry` (tests/send.rs), seen failing on the code before with `append_query_pairs` and `to_field_pairs` in place of io-http's functions: the URL came back `Ok`, bare of any query
- [x] Test `writes_the_whole_query_of_a_listing_and_of_a_quick_add` (tests/events.rs), pinning two whole request lines, seen passing on the code before and after
- [x] Cargo.lock re-locked: io-http 08724f7, io-free 840cad1; `client` turns on `io-http/serde`
- [x] src/v3/query.rs and tests/query.rs removed, the `query` test target with them
- [x] Thirteen call sites on `http_query_append(..)?`, three on `http_query_field_serialize(..)?`, twelve attributes on `http_query_is_false`
- [x] `From<HttpQuerySerializeError> for GcalSendError` (src/v3/send.rs)
- [x] `ReadBufferNone` in the example of src/lib.rs, src/script.rs and tests/common/mod.rs
- [x] Header of src/lib.rs and of src/v3/mod.rs, CONTRIBUTING.md suites table
- [x] CHANGELOG `[Unreleased]`
- [x] Spec folded, log written, change archived
