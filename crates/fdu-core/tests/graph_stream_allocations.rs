//! Allocation controls for preparing an inventory and walking its retained names.
//!
//! Counts measure cumulative requested allocations on the calling thread. They do
//! not measure peak live heap. Serializer behavior is exercised by `graph_sink_probe`.

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use fdu_core::counters::{self, Counts};
use fdu_core::{Attrs, EntryKind, Index, IndexHandle, Observation, Op};

#[global_allocator]
static ALLOCATOR: counters::alloc::CountingAlloc<std::alloc::System> = counters::system_allocator();

static COUNTER_LOCK: Mutex<()> = Mutex::new(());

struct DisableCounters;

impl Drop for DisableCounters {
    fn drop(&mut self) {
        counters::enable(false);
        counters::reset();
    }
}

fn measure<T>(operation: impl FnOnce() -> T) -> (T, Counts) {
    let _guard = COUNTER_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let _disable = DisableCounters;
    counters::reset();
    counters::enable(true);
    let result = operation();
    let counts = counters::thread_snapshot();
    counters::enable(false);
    (result, counts)
}

fn fixture(files: usize) -> Index {
    let mut index = Index::new("/graph-allocation-fixture");
    index
        .apply(&Observation::new(
            (0..files)
                .map(|number| Op::Upsert {
                    path: format!("source-file-{number:05}-with-an-ordinary-name.rs").into(),
                    kind: EntryKind::File,
                    attrs: Attrs { size: 1, allocated: 1, ..Attrs::default() },
                })
                .collect(),
        ))
        .expect("build retained fixture");
    index
}

#[derive(Default)]
struct Discard {
    bytes: usize,
}

impl Write for Discard {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes = self.bytes.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn write_names<'a>(names: impl Iterator<Item = &'a str>, out: &mut impl Write) -> usize {
    let mut rows = 0;
    for name in names {
        serde_json::to_writer(&mut *out, name).expect("write escaped name");
        out.write_all(b"\n").expect("record boundary");
        rows += 1;
    }
    rows
}

#[test]
fn snapshot_copy_cost_grows_while_an_existing_arc_preparation_stays_constant() {
    let [small, large] = [64, 1_024].map(|files| Arc::new(fixture(files)));
    let (_, small_shared) = measure(|| Arc::clone(&small));
    let (_, large_shared) = measure(|| Arc::clone(&large));
    assert_eq!(small_shared.allocs, large_shared.allocs);
    assert_eq!(small_shared.bytes_allocated, large_shared.bytes_allocated);

    let [small, large] = [small, large]
        .map(|index| IndexHandle::new(Arc::try_unwrap(index).expect("exclusive fixture")));
    let (small_snapshot, small_copy) = measure(|| small.snapshot().expect("small snapshot"));
    let (large_snapshot, large_copy) = measure(|| large.snapshot().expect("large snapshot"));
    assert_eq!(small_snapshot.total().files, 64);
    assert_eq!(large_snapshot.total().files, 1_024);
    assert!(small_copy.bytes_allocated > small_shared.bytes_allocated);
    assert!(large_copy.bytes_allocated > small_copy.bytes_allocated);
    assert!(large_copy.allocs > small_copy.allocs);
}

#[test]
fn a_retained_name_walk_avoids_the_materialized_name_copy_control() {
    for files in [64, 1_024] {
        let index = fixture(files);
        let mut streamed = Discard::default();
        let (streamed_rows, walk) = measure(|| {
            write_names(
                index
                    .children(Path::new(""))
                    .expect("root children")
                    .map(|(name, _)| name.to_str().expect("ASCII fixture name")),
                &mut streamed,
            )
        });
        let mut copied = Discard::default();
        let (copied_rows, materialized) = measure(|| {
            let names: Vec<_> = index
                .children(Path::new(""))
                .expect("root children")
                .map(|(name, _)| name.to_str().expect("ASCII fixture name").to_owned())
                .collect();
            write_names(names.iter().map(String::as_str), &mut copied)
        });
        assert_eq!(streamed_rows, files);
        assert_eq!(copied_rows, files);
        assert_eq!(streamed.bytes, copied.bytes);
        assert_eq!(walk.allocs, 0, "borrowed name traversal builds no row buffer");
        assert_eq!(walk.bytes_allocated, 0);
        assert!(materialized.allocs >= u64::try_from(files).expect("file count"));
        assert!(materialized.bytes_allocated > walk.bytes_allocated);
    }
}
