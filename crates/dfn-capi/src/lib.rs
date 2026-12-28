//! Minimal C-ABI wrapper around DeepFilterNet3_ll (pure-Rust tract backend).
//! Exposes mono 48 kHz / 480-sample frame processing for GSR's microphone DSP.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::slice;

use df::tract::{DfParams, DfTract, ReduceMask, RuntimeParams};
use ndarray::{ArrayView2, ArrayViewMut2};

pub const FRAME_LEN: usize = 480;
pub const SAMPLE_RATE: usize = 48000;

pub struct ShadowlessDfn {
    model: DfTract,
}

/// Create a mono DeepFilterNet3_ll processor with optional post-filter attenuation.
/// Returns null if initialization fails or panics.
#[no_mangle]
pub extern "C" fn shadowless_dfn_create(post_filter_beta: f32) -> *mut ShadowlessDfn {
    let result = catch_unwind(|| {
        let beta = if post_filter_beta.is_finite() && post_filter_beta > 0.0 {
            post_filter_beta.min(0.05)
        } else {
            0.0
        };
        let r_params = RuntimeParams::default_with_ch(1)
            .with_atten_lim(100.0)
            .with_post_filter(beta)
            .with_mask_reduce(ReduceMask::NONE);
        let df_params = DfParams::default();
        let model = DfTract::new(df_params, &r_params).ok()?;
        if model.hop_size != FRAME_LEN || model.sr != SAMPLE_RATE {
            return None;
        }
        Some(Box::into_raw(Box::new(ShadowlessDfn { model })))
    });
    match result {
        Ok(Some(ptr)) => ptr,
        _ => std::ptr::null_mut(),
    }
}

/// Process exactly 480 mono float32 samples (`[-1.0, 1.0]`).
/// `input` and `output` must be non-null and non-aliasing buffers of length 480.
/// Returns the frame's local SNR estimate, or -100.0 on error (copying dry input).
#[no_mangle]
pub unsafe extern "C" fn shadowless_dfn_process_480(
    state: *mut ShadowlessDfn,
    input: *const f32,
    output: *mut f32,
) -> f32 {
    if state.is_null() || input.is_null() || output.is_null() {
        return -100.0;
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        let st = &mut *state;
        let in_slice = slice::from_raw_parts(input, FRAME_LEN);
        let out_slice = slice::from_raw_parts_mut(output, FRAME_LEN);
        let Ok(in_view) = ArrayView2::from_shape((1, FRAME_LEN), in_slice) else {
            return -100.0;
        };
        let Ok(out_view) = ArrayViewMut2::from_shape((1, FRAME_LEN), out_slice) else {
            return -100.0;
        };
        match st.model.process(in_view, out_view) {
            Ok(lsnr) if lsnr.is_finite() => lsnr,
            _ => {
                out_slice.copy_from_slice(in_slice);
                -100.0
            }
        }
    }));
    result.unwrap_or_else(|_| {
        std::ptr::copy_nonoverlapping(input, output, FRAME_LEN);
        -100.0
    })
}

/// Free a `ShadowlessDfn` instance created by `shadowless_dfn_create`.
/// Safe to call with a null pointer.
#[no_mangle]
pub unsafe extern "C" fn shadowless_dfn_free(state: *mut ShadowlessDfn) {
    if state.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(Box::from_raw(state));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_process_and_free_mono_480() {
        let st = shadowless_dfn_create(0.02);
        assert!(!st.is_null(), "DeepFilterNet3_ll failed to initialize");
        let silence = [0.0f32; FRAME_LEN];
        let mut out = [1.0f32; FRAME_LEN];
        let lsnr = unsafe { shadowless_dfn_process_480(st, silence.as_ptr(), out.as_mut_ptr()) };
        assert!(lsnr.is_finite(), "expected finite lsnr, got {lsnr}");
        assert!(out.iter().all(|s| s.is_finite()), "silence output must be finite");

        let mut tone = [0.0f32; FRAME_LEN];
        for (i, s) in tone.iter_mut().enumerate() {
            *s = 0.2 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / SAMPLE_RATE as f32).sin();
        }
        let lsnr_tone = unsafe { shadowless_dfn_process_480(st, tone.as_ptr(), out.as_mut_ptr()) };
        assert!(lsnr_tone.is_finite());
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.5));

        unsafe {
            shadowless_dfn_free(st);
            shadowless_dfn_free(std::ptr::null_mut());
        }
    }
}
