# Evidence: Code-Structure Export Encodings, 2026-11-30

Raw output of the two measurement scripts cited by the
[code structure research brief](../research-2026-11-30-code-structure-and-semantic-indexes.md).
Both measure encoding size only, on one host, once; neither is a benchmark.

## fdu List Rows

fdu 0.6.0 on this repository at the brief’s revision, then
[report_row_sizes.py](../../../../explorations/code-structure/report_row_sizes.py):

```shell
fdu . --view list --analyze=code --sort code_lines --format json --limit all \
  --ignored=exclude --cache=off > list.json
python3 -I explorations/code-structure/report_row_sizes.py list.json
```

1,477 rows; the six fields are path, kind, bytes, files, `sort_value` (code lines), and
file type. “Every field, columnar” flattens nested objects into dotted columns and keeps
the rest of the report document.

| Encoding | Raw | gzip -6 |
| --- | ---: | ---: |
| List JSON as written (indented) | 1,127,417 B | 74,551 B |
| Same JSON, whitespace removed | 727,165 B | 68,015 B |
| Same answer, every field, columnar | 395,451 B | 59,053 B |
| Six fields, row objects | 213,645 B | 25,522 B |
| Six fields, columnar | 129,523 B | 21,652 B |

## Directory Tree Encodings

[encoding_sizes.py](../../../../explorations/code-structure/encoding_sizes.py) on
`~/.rustup` (3,427 directories, 73,928 files), zstd 1.5.7 and Apple gzip, macOS arm64:

| Encoding | Raw | gzip -6 | zstd -3 | zstd -19 |
| --- | ---: | ---: | ---: | ---: |
| nested.json | 5.75 MB | 0.48 MB | 0.41 MB | 0.28 MB |
| nested-minimal.json | 3.55 MB | 0.44 MB | 0.38 MB | 0.26 MB |
| nested-positional.json | 2.47 MB | 0.41 MB | 0.37 MB | 0.26 MB |
| paths.jsonl | 9.70 MB | 0.52 MB | 0.50 MB | 0.35 MB |
| rows.json | 2.76 MB | 0.44 MB | 0.44 MB | 0.30 MB |
| columnar.json | 2.60 MB | 0.36 MB | 0.29 MB | 0.21 MB |
| tables.sqlite | 2.73 MB | 0.86 MB | 0.83 MB | 0.65 MB |

## Front-End Size

What the native front ends add to a binary, built with fdu’s release profile on macOS
arm64 with stable Rust 1.98, each variant from a clean target directory.
The probe parses each file named on its command line with the front end for its
extension, so the linker keeps every parser that is compiled in.

`Cargo.toml`:

```toml
[package]
name = "sizeprobe"
version = "0.0.0"
edition = "2024"
publish = false

[features]
ts = ["dep:oxc_parser", "dep:oxc_semantic", "dep:oxc_allocator", "dep:oxc_span"]
py = ["dep:ruff_python_parser"]
rs = ["dep:ra_ap_syntax"]

[dependencies]
oxc_parser = { version = "=0.161.0", optional = true }
oxc_semantic = { version = "=0.161.0", optional = true }
oxc_allocator = { version = "=0.161.0", optional = true }
oxc_span = { version = "=0.161.0", optional = true }
ruff_python_parser = { version = "=0.0.23", optional = true }
ra_ap_syntax = { version = "=0.0.369", optional = true }

[profile.release]
opt-level = 3
lto = true
codegen-units = 1
strip = true
```

`src/main.rs`:

```rust
use std::{env, fs, path::Path};

fn main() {
    let mut total = 0usize;
    for arg in env::args().skip(1) {
        let path = Path::new(&arg);
        let src = fs::read_to_string(path).unwrap_or_default();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        total += match ext {
            #[cfg(feature = "ts")]
            "ts" | "tsx" | "js" | "jsx" | "mjs" => ts(path, &src),
            #[cfg(feature = "py")]
            "py" => py(&src),
            #[cfg(feature = "rs")]
            "rs" => rs(&src),
            _ => src.lines().count(),
        };
    }
    println!("{total}");
}

#[cfg(feature = "ts")]
fn ts(path: &Path, src: &str) -> usize {
    let allocator = oxc_allocator::Allocator::default();
    let source_type = oxc_span::SourceType::from_path(path).unwrap_or_default();
    let parsed = oxc_parser::Parser::new(&allocator, src, source_type).parse();
    let semantic = oxc_semantic::SemanticBuilder::new().build(&parsed.program);
    semantic.semantic.scoping().symbols_len()
}

#[cfg(feature = "py")]
fn py(src: &str) -> usize {
    ruff_python_parser::parse_module(src).map(|p| p.syntax().body.len()).unwrap_or(0)
}

#[cfg(feature = "rs")]
fn rs(src: &str) -> usize {
    use ra_ap_syntax::ast::HasModuleItem;
    ra_ap_syntax::SourceFile::parse(src, ra_ap_syntax::Edition::CURRENT).tree().items().count()
}
```

Each variant was built with
`CARGO_TARGET_DIR=<fresh> cargo +stable build --release [--features ...]`, and fdu’s
command line with `cargo build --release --locked -p fdu` in a fresh target directory:

| Build | Stripped binary | gzip -9 | Clean build | Target directory |
| --- | ---: | ---: | ---: | ---: |
| Probe, no front end | 319,312 B | 145,361 B | 3 s | 0.6 MB |
| Probe, `ts` (oxc) | 1,411,440 B |  | 84 s |  |
| Probe, `py` (ruff) | 1,674,048 B |  | 74 s |  |
| Probe, `rs` (`ra_ap_syntax`) | 650,880 B |  | 65 s |  |
| Probe, all three | 3,081,024 B | 1,418,973 B | 78 s | 343 MB |
| fdu 0.6.0 command line | 4,920,704 B | 2,048,795 B | 112 s | 94 MB |

Each build ran once.
All three front ends together built in less time than oxc alone, so the clean-build
times are within run-to-run noise of one another: they say a front end costs about a
minute of clean build beside fdu’s 112 s, not what each adds.

The published fdu 0.6.0 Python native module (`_native.abi3.so`, macOS arm64) is
4,168,912 B; its wheels on PyPI are 2,180,583 B (macOS arm64) to 2,543,944 B (Windows).

Dependencies, from `cargo tree -e normal,build` over the probe with all three features
and from the cached `.crate` files: 144 crate versions, 17,396,232 B compressed, of
which 137 versions and 16,831,141 B are not in fdu’s lock file.
When this was measured, fdu’s lock file held 82 entries: the three workspace crates and
79 crates.io versions, whose `.crate` files come to 20,972,533 B, about 21 MB. Since
`main` was merged in, it holds 73 entries, 70 from crates.io.
None of the 144 is `cc`, `cmake`, `bindgen`, or a `-sys` crate.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
