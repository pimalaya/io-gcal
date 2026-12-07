---
cairn: tasks
change: family-rulings-2026-12-07
---

- [x] Baseline: 217 passed, 9 ignored (66 unit tests in src/), guard 87 hits
- [x] Ruling 1: scripted host to tests/scripted/, public-API tests to tests/, private ones kept in src/ without `super::`
- [x] Ruling 2: `GcalClientStdOptions` renamed `GcalClientOptions` (examples, tests, docs, spec)
- [x] Ruling 3: client.rs split into client/error.rs, client/std.rs, client/connect.rs, `connect` feature
- [x] Ruling 5: module headers, import and item order, guard down to one false positive
- [x] Gate: tests, clippy, feature checks, docs, cairn, guard; spec folded, log written, CHANGELOG
