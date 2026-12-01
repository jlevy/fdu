# Supply-chain security

This repository delays new executable dependencies for at least 14 days, installs from
committed lockfiles, disables npm lifecycle scripts, pins GitHub Actions to reviewed
commits, and treats missing provenance as a hard failure.

Run `make supply-chain` before installing or updating dependencies.
The zero-dependency validator checks Cargo checksums and crate publication dates, npm
tarballs and integrities, PyPI artifact hashes and upload times, action commit
signatures and dates, toolchain manifests, runtime checksum manifests, explicit
bootstrap assets, and each tool a workflow builds with `cargo install` against their
authoritative services.
A workflow may `cargo install` only a tool the policy inventories, locked, at its
reviewed version.
It also checks that pull-request jobs use read-only permissions, do not
persist checkout credentials, do not write reusable caches, do not execute project
dependencies before the provenance job succeeds, and call no reusable workflow, whose
jobs those checks would not read.
The one cache a pull-request workflow may restore is a Rust dependency cache.
It holds no installed tools (`~/.cargo/bin`) and none of the workspace crates, but it
does hold compiled third-party build scripts and proc macros, which a later build runs
without rebuilding them from the `Cargo.lock` checksums.
It is safe only because a push to `main`, which runs reviewed and merged code, is its
one writer. A pull request cannot write it: every cache step saves only on a push to
`main` (a ref test alone would admit `pull_request_target`, which runs in `main`’s
scope), and a pull request that edits its workflow to save anyway writes a cache GitHub
scopes to that pull request, which `main` and other pull requests never restore.
The validator holds each cache step to that shape at the cache action’s reviewed
revision, refusing any step line it cannot read, and refuses every cache in a workflow
without a `pull_request` trigger, such as `release.yml`, which must also set
`cache-mode: none` so that GitHub refuses one as well.
GitHub API checks use `GITHUB_TOKEN` or `GH_TOKEN` when explicitly provided and
otherwise reuse the local GitHub CLI credential without invoking a shell or printing it.
CI passes only its read-only workflow token to the provenance step, avoiding the shared
unauthenticated API quota without broadening repository permissions.

Dependency changes must be narrow and intentional:

1. Confirm the dependency is necessary and inspect its source and ownership.
2. Select a version that has been public for at least 14 full days.
3. Regenerate only the relevant lockfile and review the source and lock diffs.
4. Run `make supply-chain`, the ecosystem audit, and `make check`.
5. Commit every changed lockfile with the manifest change.

Exceptions require a specific version, reason, prior maintainer approval, expiration,
and follow-up in `supply-chain-policy.json`. An exception can waive release age only; it
can never waive missing or mismatched checksums, integrity, timestamps, or source
provenance. Agents do not approve new exceptions.

First-party tools are exempt from release age by identity rather than by version, listed
under `firstParty` in the same file.
The cool-off exists so that a compromised upstream release is noticed by somebody else
before this repository takes it, which is not an argument that applies to a package this
project’s own authors publish.
Pinning each release separately bought no safety there and guaranteed the record would
rot: every patch needed a fresh dated exception, so the realistic outcome was an expired
one. A `firstParty` entry carries no version and waives nothing but age — integrity,
tarball, and publication-time provenance are verified on every run, for these packages
exactly as for any other.

The GitHub CLI bootstrap is never run by session startup.
In a disposable environment, invoke it explicitly with
`FDU_BOOTSTRAP_GH_CLI=1 scripts/bootstrap-gh-cli.sh`; the script refuses unsupported
platforms and verifies the downloaded asset before extraction.

The governing policy is the tbd `supply-chain-hardening` guideline and the linked
[Supply Chain Hardening guidebook](https://github.com/jlevy/supply-chain-hardening).

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
