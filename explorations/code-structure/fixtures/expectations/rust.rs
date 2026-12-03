// An impl owns its method; a nested function survives, while a closure does not.
pub struct Boxed {
    pub value: usize,
}

impl Boxed {
    pub fn size(&self) -> usize {
        fn helper() -> usize {
            1
        }
        let local = || helper();
        local()
    }
}
