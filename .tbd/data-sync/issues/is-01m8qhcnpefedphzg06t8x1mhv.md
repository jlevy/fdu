---
type: is
id: is-01m8qhcnpefedphzg06t8x1mhv
title: "PR #220 B5: retry failed registrations on more occasions than events naming them"
kind: bug
status: open
priority: 3
version: 3
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
created_at: 2026-12-01T00:52:02.894Z
updated_at: 2026-12-01T02:28:57.042Z
---
Suggestion. Retry failed entries after any later registration succeeds, or at each root reconciliation. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741

## Notes

Deferred (PR #220 review B5, disposition https://github.com/jlevy/fdu/pull/220#issuecomment-7298655200): waits on the notify 9 migration fdu-ytra, whose notes carry this item. Today a failed registration is retried when an event names it or an escalation (a root reconciliation included) covers it.
