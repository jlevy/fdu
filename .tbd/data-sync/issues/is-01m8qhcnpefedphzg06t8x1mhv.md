---
type: is
id: is-01m8qhcnpefedphzg06t8x1mhv
title: "PR #220 B5: retry failed registrations on more occasions than events naming them"
kind: bug
status: open
priority: 3
version: 2
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
created_at: 2026-12-01T00:52:02.894Z
updated_at: 2026-12-01T01:10:04.197Z
---
Suggestion. Retry failed entries after any later registration succeeds, or at each root reconciliation. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741

## Notes

Deferred (PR #220 review B5): waits on the notify 9 migration fdu-ytra, whose notes carry this item. Today a failed registration is retried when an event names it or an escalation (a root reconciliation included) covers it.
