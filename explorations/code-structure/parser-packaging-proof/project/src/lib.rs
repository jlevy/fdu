use pyo3::prelude::*;

#[pyfunction]
fn target() -> &'static str {
    env!("FDU_PROOF_TARGET")
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(target, module)?)?;
    Ok(())
}
