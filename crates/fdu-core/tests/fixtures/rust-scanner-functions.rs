// The native oracle sees declarations, not function bait in token trees or literals.
#[doc = stringify!(fn FakeAttribute() {})]
pub fn outer() {
    let _ = r###"fn FakeRaw() {}"###;
    /* outer /* fn FakeNested() {} */ fn FakeComment() {} */
    fn r#match<T>(value: T) -> T {
        value
    }
    let _: fn(u8) -> u8 = |value| value;
    macro_rules! masked {
        () => {
            fn FakeExpansion() {}
        };
    }
    masked!();
    fn r#fn() {}
}

macro_rules! discard {
    ($($token:tt)*) => {};
}
discard! { fn FakeInvocation() {} }

fn after_masks() {}
