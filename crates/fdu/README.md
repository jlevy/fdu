# fdu

**Fast du replacement, with `.gitignore`-aware sizes and code and document counts, for
the command line, Python, and Rust**

fdu answers, for *every* directory in a tree at once: how big is it, how many files does
it hold, what changed most recently, and what kinds of files live in it.
One walk, many metrics, with reusable metadata and content state.
It walks a tree on several threads through each platform’s native directory interface;
[performance measurements](https://github.com/jlevy/fdu/blob/main/docs/performance-measurements.md)
compares it with other tools by build, platform, and tree.

The `fdu` crate provides the command line and re-exports the
[`fdu-core`](https://crates.io/crates/fdu-core) Rust API.

## Set Up with Any Coding Agent

Give the agent this instruction:

> Run `uvx --no-build fdu@latest --install-skill` from the project root to install fdu’s
> self-contained skill for current and future agent sessions.

The installer writes `.agents/skills/fdu/SKILL.md` and `.claude/skills/fdu/SKILL.md`.
The skill needs no prior session context; `fdu --skill` prints it.

## Install the Command Line

With [uv](https://docs.astral.sh/uv/), run the prebuilt command without a Rust toolchain
or a persistent install, or keep it on your `PATH`:

```shell
uvx --no-build fdu@latest .
uv tool install --no-build fdu
fdu .
```

`--no-build` requires a compatible wheel and fails instead of compiling from source.
The [Python package](https://pypi.org/project/fdu/) publishes wheels for GIL-enabled
CPython 3.12 and newer on Linux glibc (x86-64 and arm64), macOS (x86-64 and arm64), and
Windows x86-64. No Python version is needed in normal use.
If uv selects free-threaded CPython, such as `3.14t`, retry with `--python 3.14`.
`uv tool upgrade --no-build fdu` updates a persistent install.

To install the Rust crate from source, use Rust 1.100 or newer:

```shell
cargo install --locked fdu
fdu --help
```

`--locked` builds against the `Cargo.lock` published with the crate.
Without it Cargo re-resolves every dependency to the newest compatible release, which
bypasses the review and release cool-off
[the supply-chain policy](https://github.com/jlevy/fdu/blob/main/SUPPLY-CHAIN-SECURITY.md)
applies to the dependency set.

## Use

fdu requires a path; bare `fdu` prints help and scans nothing.

```shell
fdu .                                     # directory tree: allocated sizes, largest first
fdu . --view=code,documents               # lines of code and words; reads file contents
fdu . --view=summary                      # one total for the tree
fdu . --view=languages                    # which languages occupy space
fdu . --view=recent --limit=10            # the ten most recently changed files
fdu . --kind=file --since=24h             # files written in the last day, by folder
fdu . --view=ages                         # when the space arrived, in age bands
fdu . --view=volumes                      # how full the disk is
fdu . --ignored=exclude                   # leave out entries .gitignore rules match
fdu . --view=summary,types --format=json  # versioned machine output
fdu . --extract=graph --format=jsonl      # multi-language code-structure graph (9 dialects)
fdu --docs                                # the offline usage guide
```

`--view` chooses what is reported.
Only `code` and `documents` read file contents, since neither has anything to show
without analysis; `--view=code` or `--view=documents` gives one alone.
Every other view reads metadata and `.gitignore` files and opens no regular file for its
contents unless `--analyze`, the extra control, names an analyzer.

## As a Library

```shell
cargo add fdu
```

The default `watch` and `structure` build features add the OS-native watch layer and
in-process multi-language code-structure extraction;
`cargo add fdu --no-default-features` leaves both out, and each can be enabled
independently. The command line’s own dependencies come with `fdu` either way, so an
embedding that wants none of them depends on
[`fdu-core`](https://crates.io/crates/fdu-core) instead.
The API is documented on [docs.rs](https://docs.rs/fdu), and
[the repository README](https://github.com/jlevy/fdu#as-a-rust-library) has examples.

## Documentation

- [Usage guide](https://github.com/jlevy/fdu/blob/main/docs/usage.md): every view,
  analyzer, cache policy, selection, graph extraction, and automation contract
- [Machine output](https://github.com/jlevy/fdu/blob/main/docs/machine-output.md): JSON,
  JSON Lines, YAML, and `fdu.graph/1` schemas
- [Graph extraction guide](https://github.com/jlevy/fdu/blob/main/docs/project/guides/graph-extraction.md):
  code-structure graphs, language filters, limits, and custom extractors
- [Repository README](https://github.com/jlevy/fdu#readme): install, examples, speed,
  and comparison with other tools
- [Release notes](https://github.com/jlevy/fdu/releases) and
  [changelog](https://github.com/jlevy/fdu/blob/main/CHANGELOG.md)
- [Security policy](https://github.com/jlevy/fdu/blob/main/SECURITY.md)

License: MIT.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
