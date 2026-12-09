// Raw delimiters, raw identifiers, a where clause, and nested comments.
/* fn FakeRustOuter() { /* struct FakeRustInner; */ fn FakeRustAfterInner() {} } */
pub const TEXT: &str = r##"fn FakeRustRaw() {} "# still raw"##;

pub fn r#match<T>(value: T) -> T
where
    T: Copy,
{
    let quoted = "fn FakeRustString() {}";
    fn actual_after_masks() {}
    let local = || quoted.len();
    actual_after_masks();
    let _ = local();
    value
}
