use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=FDU_PROOF_TARGET");
    let target = env::var("TARGET").expect("Cargo target");
    assert_eq!(target, "aarch64-apple-darwin", "unqualified proof target");
    assert_eq!(target, env::var("FDU_PROOF_TARGET").expect("explicit proof target"));
    println!("cargo:rustc-env=FDU_PROOF_TARGET={target}");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    for (variable, name) in [
        ("FDU_PROOF_PYTHON", "fdu-parser-python"),
        ("FDU_PROOF_JAVASCRIPT", "fdu-parser-javascript"),
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
        let source = PathBuf::from(env::var_os(variable).expect("explicit prebuilt worker"));
        assert!(source.is_absolute() && source.is_file(), "worker must be an absolute file");
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, output.join(name)).expect("copy prebuilt worker into OUT_DIR");
    }
}
