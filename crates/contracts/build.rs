// Refuse a Cargo target directory outside this checkout (docs/release/BUILD_INTEGRITY_040.md). Cargo's
// fingerprints of workspace crates use relative paths, so a target shared by two worktrees can hand one
// worktree the other's binaries. Every Shadowless build (workspace, app, release, CI) depends on this crate.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_DIR");
    println!("cargo:rerun-if-env-changed=CARGO_BUILD_TARGET_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let checkout = Path::new(&manifest).ancestors().nth(2).expect("crates/contracts sits two levels below the checkout");
    let out = env::var("OUT_DIR").expect("OUT_DIR");
    let (checkout, out) = (fs::canonicalize(checkout).unwrap(), fs::canonicalize(out).unwrap());
    if !out.starts_with(&checkout) {
        panic!(
            "Cargo target directory {} is outside this checkout {}: shared targets reuse other worktrees' \
             binaries. Unset CARGO_TARGET_DIR/--target-dir and build inside the checkout.",
            out.display(),
            checkout.display()
        );
    }
}
