//! Makes the small library that goes into Explorer, see `explorer/explorer.rs`. It becomes part of the program.
use std::path::Path;
use std::process::Command;

fn main() {
    const SOURCE: &str = "explorer/explorer.rs";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed=build.rs");
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    let out = Path::new(&var("OUT_DIR")).join("explorer.dll");
    let made = var("CARGO_CFG_TARGET_ENV") == "msvc"
        && Command::new(var("RUSTC"))
            .args(["--edition=2024", "--crate-type=cdylib", "--crate-name=explorer", "-Cpanic=abort", "-Copt-level=s", "-Cdebuginfo=0", "-Cstrip=symbols"])
            .args(["-Clink-arg=/ENTRY:entry", "-Clink-arg=/NODEFAULTLIB", "-Clink-arg=/DEBUG:NONE", "-Clink-arg=/Brepro"])
            .arg(format!("--target={}", var("TARGET")))
            .arg("-o")
            .arg(&out)
            .arg(SOURCE)
            .status()
            .is_ok_and(|s| s.success());
    if !made {
        // Without it Alt+Tab stays with Windows over programs that run as administrator.
        println!("cargo:warning=no library for Explorer");
        std::fs::write(&out, []).expect("the folder for what is built can be written to");
    }
}
