//! Passive Shadowless overlay for Windows.

#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
#[path = "../../overlay-common/state.rs"]
mod state;

#[cfg(windows)]
slint::include_modules!();
#[cfg(windows)]
mod pipe;
#[cfg(windows)]
#[path = "../../overlay-common/view.rs"]
mod view;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match win::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("overlay-win: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("overlay-win runs on Windows. On Linux, use overlay-layer.");
}
