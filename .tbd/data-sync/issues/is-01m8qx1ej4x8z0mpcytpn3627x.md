---
type: is
id: is-01m8qx1ej4x8z0mpcytpn3627x
title: "PR #237 A4: no check enforces timeout-minutes on every pull-request workflow job"
kind: bug
status: closed
priority: 3
version: 7
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qx12kxy39wa3784f82pm0m
hold: null
hold_until: null
created_at: 2026-12-01T04:15:38.052Z
updated_at: 2026-12-01T16:21:43.638Z
started_at: 2026-12-01T04:15:45.855Z
closed_at: 2026-12-01T16:21:43.638Z
close_reason: "Done on claude/fdu-ci-fast: f94019ee cherry-picked as 7ea7c156 after merging main (4ca70f9c); 60c25fe8 extends the timeout check to every workflow and gives release.yml's eight untimed jobs measured limits; 533a96a2 updates the reviewed release-job copies. make check passed at 533a96a2."
resolution: null
duplicate_of: null
---
Low. .github/workflows/ci.yml:237 (msrv) has none; sdist-newer-rust in #236. Enforce in validateWorkflowSecurity with a negative test; lands after #236 deletes msrv. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508

## Notes

Deferred: lands right after PR #236 (claude/fdu-toolchain-modern) merges, because ci.yml's msrv job has no timeout-minutes and #236 deletes it. At ab5036a0 the enforcement would refuse msrv.

Implemented and tested as commit f94019ee (on local branch claude/fdu-ci-fast-a4-held in the shared checkout, parent ab5036a0; never pushed). To land: when #236 has merged, merge origin/main into claude/fdu-ci-fast with a merge commit, cherry-pick f94019ee (or apply the diff below), confirm sdist-newer-rust has timeout-minutes (bead fdu-rwcw gives it 10; add it if main lacks it), run node --test scripts/check-supply-chain.test.mjs and make supply-chain, push, and add an A4 line to a disposition reply on #237. Mutations verified: disabling the timeout check or the job-header refusal each fails "pull-request workflows use least privilege and gate all executable jobs".

Checked 2026-12-01: the merge of ab5036a0 with #236 at e1974703 (tree 2c909776) passes without this commit; with it, the merged tree is refused only for sdist-newer-rust, which has no timeout-minutes at e1974703.

Diff of f94019ee:
 AGENTS.md                           |  5 ++--
 scripts/check-supply-chain.mjs      |  9 +++++++
 scripts/check-supply-chain.test.mjs | 42 +++++++++++++++++++++++++++++
 3 files changed, 54 insertions(+), 2 deletions(-)

diff --git a/AGENTS.md b/AGENTS.md
index bd69c15c..8a7b3a81 100644
--- a/AGENTS.md
+++ b/AGENTS.md
@@ -262,8 +262,9 @@ Given that, a hit, a miss, or an eviction changes how long a job takes and never
 checks.
 The supply-chain gate refuses a cache step in any other shape, and any cache in a
 workflow without a `pull_request` trigger.
-Each job’s timeout comes from measured run times, as `ci.yml` records; raise one only
-with a new measurement.
+Each job’s timeout comes from measured run times, as `ci.yml` records, and the
+supply-chain gate refuses a pull-request workflow job without one; raise one only with a
+new measurement.
 
 ## Performance Work
 
diff --git a/scripts/check-supply-chain.mjs b/scripts/check-supply-chain.mjs
index 1cc56859..41caf26a 100755
--- a/scripts/check-supply-chain.mjs
+++ b/scripts/check-supply-chain.mjs
@@ -599,6 +599,9 @@ export function validateWorkflowSecurity(workflows) {
       if (header) {
         currentJob = { name: header[1], body: "" };
         jobs.push(currentJob);
+      } else if (/^ {2}[^\s#]/.test(line)) {
+        // A job this reader cannot name would escape every per-job rule below.
+        fail(`${workflow.path}: write each job's name unquoted on a line of its own, not \`${line.trim()}\``);
       } else if (currentJob) {
         currentJob.body += `${line}\n`;
       }
@@ -621,6 +624,12 @@ export function validateWorkflowSecurity(workflows) {
       if (job.name !== "supply-chain" && !/^ {4}needs:\s*supply-chain\s*$/m.test(job.body)) {
         fail(`${workflow.path}: job ${job.name} must wait for the supply-chain gate`);
       }
+      // Without one, a hung job holds its runner for GitHub's six-hour default, as a
+      // supply-chain job did on 2026-11-30. The value comes from measured durations, as
+      // ci.yml records beside each; this checks only that one is set.
+      if (!/^ {4}timeout-minutes: +[1-9]\d*[ \t]*(?:#.*)?$/m.test(job.body)) {
+        fail(`${workflow.path}: job ${job.name} must set a timeout-minutes measured from its run times`);
+      }
     }
   }
 }
diff --git a/scripts/check-supply-chain.test.mjs b/scripts/check-supply-chain.test.mjs
index 1897067c..de56b347 100644
--- a/scripts/check-supply-chain.test.mjs
+++ b/scripts/check-supply-chain.test.mjs
@@ -219,6 +219,7 @@ permissions:
 jobs:
   supply-chain:
     runs-on: ubuntu-latest
+    timeout-minutes: 10 # p95 0.7 min
     steps:
       - uses: actions/checkout@${revision}
         with:
@@ -230,6 +231,7 @@ jobs:
   test:
     needs: supply-chain
     runs-on: ubuntu-latest
+    timeout-minutes: 35
     steps:
       - uses: actions/checkout@${revision}
         with:
@@ -296,6 +298,44 @@ jobs:
       ]),
     /cache writes are forbidden/,
   );
+  // Every job carries a timeout, so a hang fails in minutes rather than holding a runner
+  // for GitHub's six-hour default. A step's timeout is not the job's.
+  const untimed = valid.replace("    timeout-minutes: 35\n", "");
+  assert.throws(
+    () => validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: untimed }]),
+    /job test must set a timeout-minutes/,
+  );
+  assert.throws(
+    () =>
+      validateWorkflowSecurity([
+        {
+          path: ".github/workflows/ci.yml",
+          text: untimed.replace(
+            "      - run: npm ci --ignore-scripts",
+            "      - run: npm ci --ignore-scripts\n        timeout-minutes: 5",
+          ),
+        },
+      ]),
+    /job test must set a timeout-minutes/,
+  );
+  for (const value of ["0", "${{ inputs.minutes }}", "ten"]) {
+    assert.throws(
+      () =>
+        validateWorkflowSecurity([
+          { path: ".github/workflows/ci.yml", text: valid.replace("timeout-minutes: 35", `timeout-minutes: ${value}`) },
+        ]),
+      /job test must set a timeout-minutes/,
+      value,
+    );
+  }
+  // A job whose header the reader cannot name would escape every per-job rule.
+  assert.throws(
+    () =>
+      validateWorkflowSecurity([
+        { path: ".github/workflows/ci.yml", text: valid.replace("\n  test:\n", '\n  "test":\n') },
+      ]),
+    /write each job's name unquoted/,
+  );
 });
 
 // A pull-request workflow whose test job runs `step` before its build.
@@ -309,6 +349,7 @@ permissions:
 jobs:
   supply-chain:
     runs-on: ubuntu-latest
+    timeout-minutes: 10
     steps:
       - run: node --test scripts/check-supply-chain.test.mjs
       - run: node scripts/check-supply-chain.mjs
@@ -317,6 +358,7 @@ jobs:
   test:
     needs: supply-chain
     runs-on: ubuntu-latest
+    timeout-minutes: 10
     steps:
 ${step}
       - run: cargo test --locked
-- 
2.43.0
