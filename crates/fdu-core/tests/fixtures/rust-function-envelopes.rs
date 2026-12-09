fn empty() {}

pub fn clamp(value: i64, floor: i64,) -> i64 {
    /* braces {[( )]} are trivia */
    if value < floor { floor } else { value }
}

fn masked() {
    let _ = r###"fn fake() { [ ] }"###;
    let _ = b'}';
    macro_rules! hidden { () => { fn fake() {} } }
    hidden!();
}

pub
fn split(
    value: &u8,
) -> u8 {
    *value
}
