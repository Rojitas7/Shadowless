fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        slint_build::compile("../overlay-layer/ui/overlay.slint").expect("compile overlay.slint");
    }
}
