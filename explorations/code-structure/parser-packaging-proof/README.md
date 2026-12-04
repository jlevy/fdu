# Real Parser Wheel Proof

This nonshipping experiment packages the existing Ruff and Oxc parser executables in a
small mixed PyO3 wheel, then exercises them from a fresh installation.
It qualifies the inclusion and replay mechanism on native arm64 macOS. Ordinary FDU
packaging, runtime, and release gates remain unchanged.

The [build script](project/build.rs) copies explicitly supplied, target-checked native
executables into Cargo’s `OUT_DIR`. [Pinned maturin 1.14.1](project/pyproject.toml)
includes them beside an abi3 extension.
Only the small extension is compiled; the parser dependency trees are not rebuilt.
The proof lockfile uses versions and checksums already in the repository lockfile, and
the build runs offline with `--locked`.

## Run the Proof

Use a native arm64 macOS host, the repository’s Rust toolchain, CPython 3.12, installed
maturin 1.14.1, and uv.
Supply the already verified `python-probe` and `javascript-probe` release executables
from the [native frontend workspace](../native-frontends/README.md).
The Cargo registry must already contain the locked extension dependencies.
The runner refuses an existing scratch or evidence directory.
Follow the repository’s external scratch policy.

From the repository root, with absolute paths in these variables:

```shell
python3.12 -I -B explorations/code-structure/parser-packaging-proof/prove.py \
  --python-probe "$worker_release/python-probe" \
  --javascript-probe "$worker_release/javascript-probe" \
  --maturin "$maturin" --uv "$uv" --python "$python312" \
  --scratch "$scratch_volume/parser-wheel-run-1" \
  --evidence "$retained_evidence/parser-wheel-run-1"
```

The runner sets separate `TMPDIR`, `CARGO_TARGET_DIR`, `CARGO_BUILD_BUILD_DIR`, and
`UV_CACHE_DIR` paths inside scratch.
It uses a fresh source copy, target directory, and install environment.
Evidence belongs outside disposable scratch.
The evidence includes `result.json`, command logs, source and worker digests, installed
parse replies, rejection reasons, and the exact wheel.
Scratch retains the build, fresh environments, and deliberately altered wheels for
inspection.

## Checks

The [artifact audit](audit.py) checks the exact wheel filename and metadata tag, one
extension, exactly two workers, executable mode, complete `RECORD` inventory, hashes,
lengths, and input digests.
It separately reads every native member’s Mach-O header and load commands: arm64
architecture, executable or shared-library type, macOS platform, deployment floor no
later than 11.0, system-library linkage, expected dynamic loader, and no unqualified
runtime search path.

The [installed facade](project/python/fdu_packaging_probe/__init__.py) verifies the
extension’s compiled target and worker byte identities, resolves package-relative
absolute paths, and replays a valid source, a syntax refusal, and a following valid
source through each real worker.
The declarations and original-byte spans must match, and the following parse must
succeed without restarting the worker.
The source filenames deliberately do not exist.
Importing the package is checked with process creation disabled.

The runner copies the current
[bounded worker supervisor](../native-frontends/supervise-worker.py) into the staged
wheel and records its digest.
Installed execution needs no source checkout.
The supervisor supplies bounded frames, correlated replies, a request deadline and a 2
MiB worker stack. These tiny parse cases qualify packaging behavior, not the complete
resource envelope or parser corpus.

| Negative control | Required rejection |
| --- | --- |
| Missing worker | Exact worker inventory |
| Executable-mode text file | Native file magic |
| Wrong architecture | Mach-O CPU type |
| One real worker substituted for the other | Expected byte identity |
| Shared library substituted for executable type | Native file type |
| Declared macOS 12 minimum | Wheel deployment floor |
| Non-system load dependency | Native linkage |
| Non-system upward dylib load in the extension | Native linkage |
| Extra native dylib in a member without a native suffix | Complete native inventory |
| Removed executable bits | Worker mode |
| Changed bytes with stale `RECORD` | Record hash |
| Text worker in a fresh install | Identity refusal before any process launch |

All altered wheels except the explicit stale-record control have their `RECORD`
recomputed. Rejection therefore cannot pass solely because the wheel hash is broken.
Each control must fail for its specified reason.

## Qualification Still Required

This proof accepts supplied native binaries.
Their recorded digests and real framed replies establish byte identity and behavior; the
workers have no authenticated protocol handshake.
The package manifest is not an authenticity boundary against an attacker who can replace
the whole wheel.
Executable metadata is inspected for the macOS 11.0 floor, but execution
on that OS version remains untested.
Universal macOS wheels, Intel macOS, Linux, Windows, native CLI installation, and the
explicit Rust provider path retain their own qualification work.

The template intentionally does not qualify a standalone source distribution: its build
script requires external prebuilt workers.
A real sdist must contain the worker Cargo manifests, lockfile, parser source, shared
protocol module, and every local dependency or generated input.
Its build must produce the target’s executable from those inputs, without consulting the
original checkout or an existing worker.

For integration, orchestrate the locked native-worker Cargo build at the Python build
boundary before invoking maturin, with a separate Cargo target and build directory.
Pass its explicit target-matched output into the inclusion step.
Avoid a nested Cargo invocation in an active extension build, which can contend for
target locks or the jobserver.
Preserve the target triple, linker configuration, deployment floor and release profile.
A clean standalone sdist rebuild must pass the same installed audit and framed replay
with the original checkout and prebuilts unavailable.

Extend the shared release inspector and ordinary packaging only when each advertised
target has native artifact inspection and execution evidence.
Keep this proof outside the normal gate until then.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
