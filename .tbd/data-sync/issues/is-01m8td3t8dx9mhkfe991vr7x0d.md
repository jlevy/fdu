---
type: is
id: is-01m8td3t8dx9mhkfe991vr7x0d
title: "Follow up on fdu #242 review C"
kind: task
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-02T03:35:01.642Z
updated_at: 2026-12-02T03:35:01.642Z
---
Review C approved #242 for merge (https://github.com/jlevy/fdu/pull/242#issuecomment-7333130097). Carry forward its three Low findings: guard ViewSpec::ALL against omitted variants; document the exact opened-request bounds classified by Error::is_request_bound; and explain the caller-visible effect of non_exhaustive on a named-field variant in the constructor guidance.
