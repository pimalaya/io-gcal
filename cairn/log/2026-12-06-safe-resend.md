---
cairn: log
change: safe-resend
landed: 2026-12-06
---

# A write lost with a reused connection is not sent again

io-gcal follows io-http's change of the same name (io-http `coroutine-v2` a9cc39d, its cairn/log/2026-12-06-safe-resend.md): the layer of `GcalClientStd` sends a request lost with a reused connection again only when its method is safe (GET for this crate). A PUT or a DELETE lost that way is now written once and fails with the network error that lost it, which `GcalClientError::http_send_error` finds, where it used to be resent and, its first attempt landed, to read a 412 (a guarded `events.update` or `events.delete`), a 404 or a 410 (an unguarded DELETE), or to notify twice (an unguarded `events.update` or `acl.update` asking `sendUpdates` or `sendNotifications`). The caller reads the resource again before sending the write again. The lock moved to io-http a9cc39d.

**Spec.** client.md, "The std client keeps one connection per origin": the resend covers the safe methods only, and a lost write fails with its network error, written once.

**Docs.** `GcalSendError::is_precondition_failed`, `gcal_event_delete`, `gcal_acl_rule_delete`, `gcal_calendar_delete` and `gcal_calendar_list_entry_delete`. The CHANGELOG `[Unreleased]` entry of the resend is amended in place. No test asserted a resend.

The owner question of the coroutine-v2 change (whether the layer resends writes at all) is answered and ticked in its archived tasks.md.
