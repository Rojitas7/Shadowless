//! Glue between Settings → Input / About and the worker (view state from `system_page`).

use crate::system_page::{self, Device, SystemStatus};
use crate::worker::Command;
use crate::{localize, staging, MainWindow};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Default)]
struct State {
    devices: Vec<Device>,
    selected: BTreeSet<String>,
    offered: Option<String>,
    diagnostics: Option<PathBuf>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn send(command: Command) -> bool {
    if !shadowless_client::INPUT_OVERLAY &&
        matches!(command, Command::InputGrant(_) | Command::InputRevoke | Command::InputRetry)
    {
        return false;
    }
    staging::current_actions().is_some_and(|actions| actions.try_send(command).is_ok())
}

fn render_devices(window: &MainWindow) {
    let rows: Vec<crate::InputDeviceRow> = STATE.with(|s| {
        let s = s.borrow();
        s.devices.iter().map(|d| crate::InputDeviceRow {
            name: d.name.clone().into(),
            kind: d.class.clone().into(),
            triple: d.triple.clone().into(),
            readable: d.readable,
            selected: s.selected.contains(&d.triple),
        }).collect()
    });
    window.set_input_devices(ModelRc::new(VecModel::from(rows)));
}

pub(crate) fn apply(window: &MainWindow, status: SystemStatus) {
    let update = system_page::update_view(status.update.as_ref());
    window.set_update_status(localize(window, &update.status));
    window.set_update_action(update.action.into());
    window.set_update_action_label(localize(window, &update.action_label));
    window.set_update_busy(update.busy);
    // The footer version pill lights up while an offered update waits for confirmation.
    window.set_update_available(status.update.as_ref().is_some_and(|u| u.state == "available"));
    let input = system_page::input_view(status.input.as_ref());
    window.set_input_status(localize(window, &input.status));
    window.set_input_problem(localize(window, &input.problem));
    window.set_input_can_grant(input.can_grant);
    window.set_input_show_revoke(input.show_revoke);
    window.set_input_can_revoke(input.can_revoke);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.offered = status.update.as_ref().filter(|u| u.state == "available").and_then(|u| u.version.clone());
        // A device that disappeared cannot stay selected.
        let present: BTreeSet<String> = status.devices.iter().map(|d| d.triple.clone()).collect();
        s.selected.retain(|t| present.contains(t));
        s.devices = status.devices;
    });
    render_devices(window);
}

pub(crate) fn access_done(window: &MainWindow, message: &str) {
    window.set_input_access_note(localize(window, message));
}

pub(crate) fn diagnostics_done(window: &MainWindow, result: Result<PathBuf, String>) {
    window.set_diag_busy(false);
    match result {
        Ok(path) => {
            window.set_diag_status(localize(window, &format!("Saved {}", path.display())));
            window.set_diag_done(true);
            STATE.with(|s| s.borrow_mut().diagnostics = Some(path));
        }
        Err(why) => {
            window.set_diag_status(localize(window, &format!("Diagnostics were not exported: {why}")));
            window.set_diag_done(false);
        }
    }
}

pub(crate) fn wire(window: &MainWindow) {
    window.set_input_overlay(shadowless_client::INPUT_OVERLAY);
    // Settings → Input preview: built-in layout geometry only, no device involved. Unknown ids give an empty preview.
    window.on_input_layout_keys(|id| {
        let keys: Vec<crate::HudKey> = shadowless_input::Layout::builtin(id.as_str())
            .map(|l| crate::input_playback::hud_keys(&l).into_iter().map(|(_, k)| k).collect())
            .unwrap_or_default();
        ModelRc::new(VecModel::from(keys))
    });
    window.on_input_layout_dim(|id, dim| {
        shadowless_input::Layout::builtin(id.as_str())
            .map(|l| if dim.as_str() == "h" { l.height } else { l.width } as f32)
            .unwrap_or(0.0)
    });
    window.on_refresh_system(|| {
        send(Command::RefreshSystem);
    });
    let weak = window.as_weak();
    window.on_update_run(move |action| {
        let Some(window) = weak.upgrade() else { return };
        let command = match action.as_str() {
            "check" => Some(Command::UpdateCheck),
            // Only the version the last status offered, after the confirmation step in the page.
            "install" => STATE.with(|s| s.borrow().offered.clone()).map(Command::UpdateInstall),
            _ => None,
        };
        if let Some(command) = command {
            if send(command) {
                window.set_update_busy(true);
            }
        }
    });
    let weak = window.as_weak();
    window.on_input_toggle_device(move |index| {
        let Some(window) = weak.upgrade() else { return };
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(triple) = s.devices.get(index as usize).map(|d| d.triple.clone()) {
                if !s.selected.remove(&triple) {
                    s.selected.insert(triple);
                }
            }
        });
        render_devices(&window);
    });
    let weak = window.as_weak();
    window.on_input_grant(move || {
        let Some(window) = weak.upgrade() else { return };
        let triples: Vec<String> = STATE.with(|s| s.borrow().selected.iter().cloned().collect());
        if triples.is_empty() {
            window.set_input_access_note(localize(&window, "Select at least one device first."));
            return;
        }
        window.set_input_access_note(localize(&window, "Waiting for the system authorization dialog…"));
        send(Command::InputGrant(triples));
    });
    let weak = window.as_weak();
    window.on_input_revoke(move || {
        let Some(window) = weak.upgrade() else { return };
        window.set_input_access_note(localize(&window, "Waiting for the system authorization dialog…"));
        send(Command::InputRevoke);
    });
    window.on_input_retry(|| {
        send(Command::InputRetry);
    });
    let weak = window.as_weak();
    window.on_export_diagnostics(move || {
        let Some(window) = weak.upgrade() else { return };
        if window.get_diag_busy() { return; }
        let start = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        crate::dialogs::pick(&window, start, |window, picked| match picked {
            Ok(Some(folder)) if std::path::Path::new(&folder).is_dir() => {
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                let path = system_page::diagnostics_destination(std::path::Path::new(&folder), &stamp);
                if send(Command::DiagnosticsExport(path)) {
                    window.set_diag_busy(true);
                    window.set_diag_done(false);
                    window.set_diag_status(localize(window, "Exporting diagnostics…"));
                }
            }
            Ok(Some(folder)) => window.set_diag_status(localize(window, &format!("Not a folder: {folder}"))),
            Ok(None) => {}
            Err(why) => window.set_diag_status(localize(window, &why)),
        });
    });
    let weak = window.as_weak();
    window.on_show_diagnostics(move || {
        if let Some(path) = STATE.with(|s| s.borrow().diagnostics.clone()) {
            crate::show_in_folder(&path);
            #[cfg(windows)]
            if let Some(window) = weak.upgrade() {
                crate::hide_windows_for_external_app(&window);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::{PointerEventButton, WindowEvent};
    use slint::{LogicalPosition, LogicalSize};

    #[test]
    fn disabled_input_tab_is_omitted_from_settings() {
        i_slint_backend_testing::init_no_event_loop();
        let window = MainWindow::new().unwrap();
        wire(&window);
        window.window().set_size(LogicalSize::new(1100., 700.));
        window.set_page("settings".into());
        // The row after Shortcuts opens About when the Input tab is omitted.
        let position = LogicalPosition::new(80., 408.);
        let button = PointerEventButton::Left;
        window.window().dispatch_event(WindowEvent::PointerPressed { position, button });
        window.window().dispatch_event(WindowEvent::PointerReleased { position, button });
        assert_eq!(window.get_settings_category(), 7);
    }
}
