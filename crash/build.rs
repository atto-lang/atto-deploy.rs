//! Compiles the library that `record` loads into a program.

use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/trace.c");
    println!("cargo:rerun-if-env-changed=CC");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("trace.so");
    let cc = env::var("CC").unwrap_or_else(|_| "cc".into());
    let done = Command::new(&cc)
        .args(["-std=gnu11", "-O1", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-pthread", "-o"])
        .arg(&out)
        .arg("src/trace.c")
        .status()
        .unwrap_or_else(|e| panic!("cannot run {cc}: {e}"));
    assert!(done.success(), "{cc} could not compile src/trace.c");
    println!("cargo:rustc-env=TRACE_LIBRARY={}", out.display());
}
