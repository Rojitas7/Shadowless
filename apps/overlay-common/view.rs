//! Slint adapter and property updates shared by the native window backends.
use std::{cell::RefCell, rc::Rc};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{Model, ModelRc, VecModel};

use crate::state::{corner_axes, State};
use crate::{IndicatorView, ToastData, ToastView};

#[derive(Clone, Default)]
pub(crate) struct SoftwarePlatform(Rc<RefCell<Option<Rc<MinimalSoftwareWindow>>>>);

impl SoftwarePlatform {
    pub fn take_window(&self) -> Rc<MinimalSoftwareWindow> {
        self.0.borrow_mut().take().expect("window adapter")
    }
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        *self.0.borrow_mut() = Some(window.clone());
        Ok(window)
    }
}

pub(crate) fn update_indicator(view: &IndicatorView, state: &State) {
    let (r, g, b) = state.accent_rgb();
    view.set_accent(slint::Color::from_rgb_u8(r, g, b));
    view.set_replay(state.replay);
    view.set_recording(state.recording);
    view.set_paused(state.paused);
    view.set_mic_muted(state.mic_muted);
    view.set_feedback(state.indicator_feedback().into());
}

pub(crate) fn update_toasts(view: &ToastView, state: &State) {
    let model: Vec<_> = state
        .toasts
        .iter()
        .map(|toast| ToastData {
            id: toast.id,
            kind: toast.kind.as_str().into(),
            title: toast.title.as_str().into(),
            detail: toast.detail.as_str().into(),
            out: toast.out_since.is_some(),
        })
        .collect();
    let current = view.get_toasts();
    let same_ids = current.row_count() == model.len()
        && model
            .iter()
            .enumerate()
            .all(|(i, data)| current.row_data(i).is_some_and(|row| row.id == data.id));
    // Update in place so cards keep their animation state when they start leaving.
    if same_ids {
        if let Some(rows) = current.as_any().downcast_ref::<VecModel<ToastData>>() {
            for (i, data) in model.into_iter().enumerate() {
                if current.row_data(i).is_some_and(|row| row.out != data.out) {
                    rows.set_row_data(i, data);
                }
            }
        }
    } else {
        view.set_toasts(ModelRc::new(VecModel::from(model)));
    }
    let (bottom, left) = corner_axes(&state.cfg.npos);
    view.set_style(state.cfg.nstyle.as_str().into());
    view.set_large(state.large_toasts());
    view.set_from_bottom(bottom);
    view.set_from_left(left);
    view.set_life(state.cfg.nms as i64);
}
