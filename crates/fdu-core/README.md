# fdu-core

The Rust library behind [fdu](https://crates.io/crates/fdu).
It scans a directory tree and tracks each directory’s size, file count, most recent
change, and file types.

## Quick Start

```shell
cargo add fdu-core
```

Call `open` to check a directory against the filesystem and return an index you can
query repeatedly. With `CachePolicy::Auto`, fdu can reuse a compatible snapshot.
The default scope reads the tree’s `.gitignore` files.

```rust
use fdu_core::content::AnalysisSet;
use fdu_core::query::{Basis, Delivery, Scope};
use fdu_core::{open, CachePolicy};

fn main() -> fdu_core::Result<()> {
    let basis = Basis::new(".".into(), Scope::default(), AnalysisSet::NONE);
    let delivery = Delivery::new(CachePolicy::Auto, None);
    let (index, _) = open(&basis, &delivery)?;
    let total = index.total();
    println!("{} files, {} bytes", total.files, total.bytes);
    Ok(())
}
```

## Content Analysis and Live Updates

Set `Basis::content` to `AnalysisSet::CODE_ONLY` to count code, comment, and blank
lines, or to `AnalysisSet::WORDS_ONLY` for document metrics.
Code counts include Lean source files.
Use `Index::content_rollup` to read the analyzed totals for a directory.

Use `OpenedIndex` to query a tree during discovery and refresh it later.
Use `prepare_capture` and `PreparedCapture::write_graph` to stream `fdu.graph/1`
metadata or code-structure exports, and `structure::StructureRegistry` /
`structure::StructureExtractor` to filter or register language extractors.
The crate has no default build features: enable `watch` for native filesystem
notifications and `structure` for the built-in Python, JavaScript/JSX, TypeScript/TSX,
Rust, Lean 4, C, and C++ extractors.

## Documentation

- [Rust API reference](https://docs.rs/fdu-core)
- [Engine architecture](https://github.com/jlevy/fdu/blob/main/docs/project/architecture/fdu-engine-architecture.md)
- [Graph extraction guide](https://github.com/jlevy/fdu/blob/main/docs/project/guides/graph-extraction.md)
- [Command-line installation](https://github.com/jlevy/fdu#install-the-command-line)

Licensed under MIT.

<!-- This document follows common-doc-guidelines.md.
See github.com/jlevy/practical-prose and review guidelines before editing.
-->
