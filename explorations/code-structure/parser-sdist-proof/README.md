# Real Parser Source-Distribution Proof

This nonshipping experiment builds a standalone source distribution, rebuilds the real
Ruff and Oxc workers from it, and runs both workers from a fresh wheel installation.
It extends the [reviewed wheel proof](../parser-packaging-proof/README.md) on native
arm64 macOS. Ordinary FDU packaging, runtime, and release gates remain unchanged.

## Source and Build Boundaries

The [runner](prove.py) stages the wheel proof’s small PyO3 project, the native worker
workspace’s exact Cargo manifest and lockfile, all its Rust modules and fixtures, the
sibling fixture directory, the worker supervisor, and the repository’s Rust toolchain
pin. It adds a private [PEP 517 backend](backend.py) and the shared atomic-write helper.
A manifest records every staged input’s SHA-256 and the source checkout’s commit.

The backend delegates source publication to pinned maturin 1.14.1’s `build_sdist` hook.
No worker executable is required or compiled at this step.
The archive audit verifies every inventoried byte and rejects native binaries, regular
or thin archives, LLVM bitcode, and known compiled-file suffixes, including versioned
shared libraries. It also rejects duplicate members, multiple archive roots, path
escapes, links, or devices.
The recursive include pattern is `worker-src/**/*`: Cargo’s package listing omits the
nested workspace, and maturin’s glob library needs a final file wildcard to include it.

For `build_wheel`, the backend first verifies the extracted source inventory and
compiles the workers with `cargo build --locked --offline --release`, the explicit
`aarch64-apple-darwin` target, and the `python,javascript` build features.
It requests only the `python-probe` and `javascript-probe` binaries.
The Rust probes’ source is carried in the archive but those binaries are not built.
The build uses two jobs and refuses any existing worker or extension target/build
directory.
Cargo must report every compiled artifact with `fresh: false`. Both executable
paths must come from the new worker target.

Only after Cargo exits does the backend call maturin’s wheel hook, passing the freshly
built executable paths to the existing `OUT_DIR` inclusion mechanism.
The small extension uses a separate target and build directory and the development
profile with debug information disabled; the parser executables use the release profile.
This ordering avoids invoking Cargo recursively inside an extension build script.

The rebuild runs under macOS `sandbox-exec`, which denies network access and reads from
the working checkout, its main checkout, the original staged source tree, and explicit
additional paths. A negative control must receive `PermissionError` when reading the
original source and any additional files supplied with `--deny-read`. The runner poisons
the inherited worker-path variables before building; the backend must replace them with
the newly compiled paths.
The installed replay uses the same denial profile and requires CPython 3.12.

## Run the Proof

Use native arm64 macOS, Rust 1.100.0, an existing Python environment containing maturin
1.14.1, uv, and CPython 3.12 for the fresh installation.
The Rust registry source cache must already contain the locked worker and extension
dependencies. The source distribution does not vendor third-party crates or a toolchain.
Follow the repository’s external scratch policy.
Both scratch and evidence directories must be new; evidence belongs outside scratch.

From the repository root, using absolute paths:

```shell
python3.12 -I -B explorations/code-structure/parser-sdist-proof/prove.py prepare \
  --scratch "$scratch_volume/parser-sdist-prepare-1" \
  --evidence "$retained_evidence/parser-sdist-prepare-1" \
  --build-python "$build_environment/bin/python" --uv "$uv"

python3.12 -I -B explorations/code-structure/parser-sdist-proof/prove.py rebuild \
  --prepared "$retained_evidence/parser-sdist-prepare-1/prepared.json" \
  --scratch "$scratch_volume/parser-sdist-rebuild-1" \
  --evidence "$retained_evidence/parser-sdist-rebuild-1" \
  --build-python "$build_environment/bin/python" --uv "$uv" \
  --install-python "$python312" \
  --deny-read "$old_worker_target" \
  --deny-read "$old_worker_target/release/python-probe" \
  --deny-read "$old_worker_target/release/javascript-probe"
```

The runner sets `TMPDIR`, `CARGO_TARGET_DIR`, `CARGO_BUILD_BUILD_DIR`, and
`UV_CACHE_DIR` inside the dedicated scratch directory, disables downloads, and pins the
Rust toolchain. The source-build backend resets compiler wrappers and keeps both Cargo
builds separate.
Build tools, the macOS SDK, and cached registry source remain available;
compiled worker artifacts and the original source inputs are unavailable to the build.

The retained evidence contains the exact source archive, its complete input inventory,
command logs, the denial profile, Cargo compilation records, the wheel, artifact-audit
results, eleven altered wheel refusals, and the installed framed replies.
The wheel audit reuses the reviewed complete native-member and `RECORD` checks.
The installed replay checks extension target identity, package-relative worker paths,
worker digests, declaration names and original-byte spans, syntax refusal, and recovery
on the same worker process.

Run the inexpensive source-boundary controls with an explicit temporary directory:

```shell
TMPDIR="$scratch_volume/unit-tmp" python3.12 -I -B \
  explorations/code-structure/parser-sdist-proof/test_backend.py
```

These controls reject changed, missing, linked, or escaping source inputs, existing
Cargo targets, a reported cached artifact, and build-setting overrides before publishing
a wheel. Archive controls include an ar-wrapped arm64 Mach-O object whose archive member
and digest are present in the source inventory, renamed compiled signatures, and opaque
compiled-file suffixes.
They do not compile Rust.

## Qualification Still Required

This is a repeatable source-build procedure, not a claim of bit-for-bit deterministic
archives or binaries.
The manifest proves which local inputs were packaged; it is not an authenticity boundary
against replacement of the whole distribution.
The build needs an installed pinned backend and a populated registry source cache.
An empty-cache online build and fully vendored offline distribution remain untested.

Only native arm64 macOS is qualified here.
The macOS 11 deployment floor is inspected, not exercised on that OS version.
Intel and universal macOS, Linux, Windows, cross builds, native CLI installation, and an
explicit Rust provider retain separate qualification work.
This tiny installed replay proves packaging and framed execution, not the complete
parser corpus or resource envelope.

Before integrating ordinary packaging, qualify each advertised target’s toolchain,
linking, artifact audit, minimum platform and Python version, source rebuild, and
installed execution.
Keep the worker build before maturin, with explicit target-matched outputs and separate
Cargo directories; extend the shared release inspector only after those results exist.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
