use std::path::PathBuf;
use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        let ico = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/Shadowless.ico");
        if ico.is_file() {
            println!("cargo:rerun-if-changed={}", ico.display());
            if let Ok(out_dir) = std::env::var("OUT_DIR") {
                let rc_path = PathBuf::from(&out_dir).join("shadowless-icon.rc");
                let res_path = PathBuf::from(&out_dir).join("shadowless-icon.res");
                let escaped = ico.to_string_lossy().replace('\\', "/");
                if std::fs::write(&rc_path, format!("1 ICON \"{escaped}\"\n")).is_ok() {
                    let ok = Command::new("llvm-rc")
                        .arg("/fo")
                        .arg(&res_path)
                        .arg(&rc_path)
                        .status()
                        .is_ok_and(|s| s.success());
                    if ok && res_path.is_file() {
                        println!("cargo:rustc-link-arg={}", res_path.display());
                    }
                }
            }
        }
    }
}
