use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/codex-more.ico");
    println!("cargo:rerun-if-changed=app-icon.rc");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("app-icon.res");
    let rc = Command::new("rc.exe")
        .arg("/nologo").arg("/fo").arg(&out).arg("app-icon.rc").status()
        .expect("Run from an MSVC developer shell with the Windows SDK installed");
    assert!(rc.success(), "Windows icon resource compiler failed");
    println!("cargo:rustc-link-arg={}", out.display());
}