//! Live microphone level meter for Settings -> Audio (0% CPU when closed).
//!
//! - Linux: dynamically loads `libpulse.so.0` (bundled in the AppImage) and opens a lightweight
//!   25 Hz mono `PA_SAMPLE_FLOAT32LE` stream with `PA_STREAM_PEAK_DETECT` against the selected
//!   source (or default when empty).
//! - Windows: COM WASAPI (`IMMDeviceEnumerator` + `IAudioClient` shared mode +
//!   `IAudioMeterInformation::GetPeakValue`) sampled every 35 ms on a stoppable worker thread.
//!
//! The meter is strictly gated by `overlay_visible && page == "settings" && settings_category == 3`.
//! Leaving Settings -> Audio or hiding the overlay stops the timer and drops the stream immediately.

use crate::MainWindow;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const MIN_DB: f32 = -60.0;
pub const MAX_DB: f32 = 0.0;

/// Convert linear peak amplitude `[0.0, 1.0+]` to clamped dBFS `[-60.0, 0.0]`.
pub fn peak_to_db(peak: f32) -> f32 {
    if !peak.is_finite() || peak <= 0.001 {
        return MIN_DB;
    }
    (20.0 * peak.log10()).clamp(MIN_DB, MAX_DB)
}

/// Fast-attack, smooth-release ballistic envelope (~180 ms decay at 40 ms ticks).
pub fn smooth_db(current: f32, target: f32) -> f32 {
    if target >= current {
        target.clamp(MIN_DB, MAX_DB)
    } else {
        (current + (target - current) * 0.28).clamp(MIN_DB, MAX_DB)
    }
}

/// Normalize UI/Core device identifier so empty/"default"/"default_input" targets system default.
pub fn normalize_device_id(device_id: &str) -> Option<&str> {
    let trimmed = device_id.trim();
    if trimmed.is_empty() || trimmed == "default" || trimmed == "default_input" {
        None
    } else {
        Some(trimmed)
    }
}

struct MeterState {
    device: String,
    _backend: PlatformMeter,
    peak_bits: Arc<AtomicU32>,
    smoothed_db: f32,
    timer: slint::Timer,
}

thread_local! {
    static ACTIVE: RefCell<Option<MeterState>> = const { RefCell::new(None) };
    static OVERLAY_VISIBLE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

pub fn set_overlay_visible(window: &MainWindow, visible: bool, device_id: &str) {
    OVERLAY_VISIBLE.with(|v| v.set(visible));
    sync(window, device_id);
}

pub fn stop(window: &MainWindow) {
    ACTIVE.with(|slot| {
        *slot.borrow_mut() = None;
    });
    if (window.get_mic_live_db() - MIN_DB).abs() > 0.01 {
        window.set_mic_live_db(MIN_DB);
    }
}

pub fn sync(window: &MainWindow, device_id: &str) {
    let visible = OVERLAY_VISIBLE.with(|v| v.get());
    let want = visible && window.get_page() == "settings" && window.get_settings_category() == 3;
    if !want {
        stop(window);
        return;
    }

    let key = device_id.trim().to_owned();
    let needs_restart = ACTIVE.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_none_or(|state| state.device != key)
    });
    if !needs_restart {
        return;
    }

    // Tear down any previous stream before opening the new device.
    ACTIVE.with(|slot| {
        *slot.borrow_mut() = None;
    });

    let peak_bits = Arc::new(AtomicU32::new(0.0f32.to_bits()));
    let Some(backend) = PlatformMeter::start(normalize_device_id(&key), peak_bits.clone()) else {
        window.set_mic_live_db(MIN_DB);
        return;
    };

    let timer = slint::Timer::default();
    let weak = window.as_weak();
    let peak_poll = peak_bits.clone();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(40),
        move || {
            let Some(w) = weak.upgrade() else { return };
            let visible = OVERLAY_VISIBLE.with(|v| v.get());
            if !visible || w.get_page() != "settings" || w.get_settings_category() != 3 {
                stop(&w);
                return;
            }
            let raw = f32::from_bits(peak_poll.swap(0.0f32.to_bits(), Ordering::Relaxed));
            let target_db = peak_to_db(raw);
            let next_db = ACTIVE.with(|slot| {
                if let Some(state) = slot.borrow_mut().as_mut() {
                    state.smoothed_db = smooth_db(state.smoothed_db, target_db);
                    state.smoothed_db
                } else {
                    MIN_DB
                }
            });
            if (w.get_mic_live_db() - next_db).abs() > 0.15 {
                w.set_mic_live_db(next_db);
            }
        },
    );

    ACTIVE.with(|slot| {
        *slot.borrow_mut() = Some(MeterState {
            device: key,
            _backend: backend,
            peak_bits,
            smoothed_db: MIN_DB,
            timer,
        });
    });
}

#[cfg(target_os = "linux")]
mod platform {
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    const PA_SAMPLE_FLOAT32LE: c_int = 5;
    const PA_CONTEXT_READY: c_int = 4;
    const PA_CONTEXT_FAILED: c_int = 5;
    const PA_CONTEXT_TERMINATED: c_int = 6;
    const PA_STREAM_READY: c_int = 2;
    const PA_STREAM_FAILED: c_int = 3;
    const PA_STREAM_TERMINATED: c_int = 4;
    const PA_STREAM_PEAK_DETECT: u32 = 0x0800;
    const PA_STREAM_ADJUST_LATENCY: u32 = 0x2000;
    const PA_STREAM_DONT_INHIBIT_AUTO_SUSPEND: u32 = 0x8000;

    #[repr(C)]
    struct PaSampleSpec {
        format: c_int,
        rate: u32,
        channels: u8,
    }

    #[repr(C)]
    struct PaBufferAttr {
        maxlength: u32,
        tlength: u32,
        prebuf: u32,
        minreq: u32,
        fragsize: u32,
    }

    struct PulseLib {
        handle: *mut c_void,
        mainloop_new: unsafe extern "C" fn() -> *mut c_void,
        mainloop_start: unsafe extern "C" fn(*mut c_void) -> c_int,
        mainloop_stop: unsafe extern "C" fn(*mut c_void),
        mainloop_free: unsafe extern "C" fn(*mut c_void),
        mainloop_lock: unsafe extern "C" fn(*mut c_void),
        mainloop_unlock: unsafe extern "C" fn(*mut c_void),
        mainloop_signal: unsafe extern "C" fn(*mut c_void, c_int),
        mainloop_wait: unsafe extern "C" fn(*mut c_void),
        mainloop_get_api: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        context_new: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
        context_set_state_cb:
            unsafe extern "C" fn(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>, *mut c_void),
        context_connect: unsafe extern "C" fn(*mut c_void, *const c_char, u32, *const c_void) -> c_int,
        context_disconnect: unsafe extern "C" fn(*mut c_void),
        context_unref: unsafe extern "C" fn(*mut c_void),
        context_get_state: unsafe extern "C" fn(*mut c_void) -> c_int,
        stream_new: unsafe extern "C" fn(*mut c_void, *const c_char, *const PaSampleSpec, *const c_void) -> *mut c_void,
        stream_set_read_cb:
            unsafe extern "C" fn(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, usize, *mut c_void)>, *mut c_void),
        stream_set_state_cb:
            unsafe extern "C" fn(*mut c_void, Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>, *mut c_void),
        stream_connect_record:
            unsafe extern "C" fn(*mut c_void, *const c_char, *const PaBufferAttr, u32) -> c_int,
        stream_peek: unsafe extern "C" fn(*mut c_void, *mut *const c_void, *mut usize) -> c_int,
        stream_drop: unsafe extern "C" fn(*mut c_void) -> c_int,
        stream_disconnect: unsafe extern "C" fn(*mut c_void) -> c_int,
        stream_unref: unsafe extern "C" fn(*mut c_void),
        stream_get_state: unsafe extern "C" fn(*mut c_void) -> c_int,
    }

    impl PulseLib {
        unsafe fn load() -> Option<Self> {
            let handle = libc::dlopen(c"libpulse.so.0".as_ptr(), libc::RTLD_LAZY);
            if handle.is_null() {
                return None;
            }
            macro_rules! sym {
                ($name:literal) => {{
                    let p = libc::dlsym(handle, $name.as_ptr() as *const c_char);
                    if p.is_null() {
                        libc::dlclose(handle);
                        return None;
                    }
                    std::mem::transmute(p)
                }};
            }
            Some(Self {
                handle,
                mainloop_new: sym!(b"pa_threaded_mainloop_new\0"),
                mainloop_start: sym!(b"pa_threaded_mainloop_start\0"),
                mainloop_stop: sym!(b"pa_threaded_mainloop_stop\0"),
                mainloop_free: sym!(b"pa_threaded_mainloop_free\0"),
                mainloop_lock: sym!(b"pa_threaded_mainloop_lock\0"),
                mainloop_unlock: sym!(b"pa_threaded_mainloop_unlock\0"),
                mainloop_signal: sym!(b"pa_threaded_mainloop_signal\0"),
                mainloop_wait: sym!(b"pa_threaded_mainloop_wait\0"),
                mainloop_get_api: sym!(b"pa_threaded_mainloop_get_api\0"),
                context_new: sym!(b"pa_context_new\0"),
                context_set_state_cb: sym!(b"pa_context_set_state_callback\0"),
                context_connect: sym!(b"pa_context_connect\0"),
                context_disconnect: sym!(b"pa_context_disconnect\0"),
                context_unref: sym!(b"pa_context_unref\0"),
                context_get_state: sym!(b"pa_context_get_state\0"),
                stream_new: sym!(b"pa_stream_new\0"),
                stream_set_read_cb: sym!(b"pa_stream_set_read_callback\0"),
                stream_set_state_cb: sym!(b"pa_stream_set_state_callback\0"),
                stream_connect_record: sym!(b"pa_stream_connect_record\0"),
                stream_peek: sym!(b"pa_stream_peek\0"),
                stream_drop: sym!(b"pa_stream_drop\0"),
                stream_disconnect: sym!(b"pa_stream_disconnect\0"),
                stream_unref: sym!(b"pa_stream_unref\0"),
                stream_get_state: sym!(b"pa_stream_get_state\0"),
            })
        }
    }

    impl Drop for PulseLib {
        fn drop(&mut self) {
            unsafe {
                libc::dlclose(self.handle);
            }
        }
    }

    struct CallbackCtx {
        mainloop: *mut c_void,
        signal_fn: unsafe extern "C" fn(*mut c_void, c_int),
        peek_fn: unsafe extern "C" fn(*mut c_void, *mut *const c_void, *mut usize) -> c_int,
        drop_fn: unsafe extern "C" fn(*mut c_void) -> c_int,
        peak_bits: Arc<AtomicU32>,
    }

    unsafe extern "C" fn state_cb(_obj: *mut c_void, userdata: *mut c_void) {
        let ctx = &*(userdata as *const CallbackCtx);
        (ctx.signal_fn)(ctx.mainloop, 0);
    }

    unsafe extern "C" fn read_cb(stream: *mut c_void, _nbytes: usize, userdata: *mut c_void) {
        let ctx = &*(userdata as *const CallbackCtx);
        let mut data: *const c_void = null();
        let mut len: usize = 0;
        if (ctx.peek_fn)(stream, &mut data, &mut len) < 0 {
            return;
        }
        if !data.is_null() && len >= std::mem::size_of::<f32>() {
            let count = len / std::mem::size_of::<f32>();
            let samples = std::slice::from_raw_parts(data as *const f32, count);
            let mut max_abs = 0.0f32;
            for &s in samples {
                let a = s.abs();
                if a.is_finite() && a > max_abs {
                    max_abs = a;
                }
            }
            loop {
                let prev = ctx.peak_bits.load(Ordering::Relaxed);
                let prev_f = f32::from_bits(prev);
                if max_abs <= prev_f {
                    break;
                }
                if ctx
                    .peak_bits
                    .compare_exchange_weak(prev, max_abs.to_bits(), Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
                {
                    break;
                }
            }
        }
        if len > 0 {
            let _ = (ctx.drop_fn)(stream);
        }
    }

    pub struct PlatformMeter {
        lib: PulseLib,
        mainloop: *mut c_void,
        context: *mut c_void,
        stream: *mut c_void,
        cb_ctx: *mut CallbackCtx,
    }

    impl PlatformMeter {
        pub fn start(device: Option<&str>, peak_bits: Arc<AtomicU32>) -> Option<Self> {
            unsafe {
                let lib = PulseLib::load()?;
                let mainloop = (lib.mainloop_new)();
                if mainloop.is_null() {
                    return None;
                }
                let api = (lib.mainloop_get_api)(mainloop);
                let context = (lib.context_new)(api, c"Shadowless Mic Meter".as_ptr());
                if context.is_null() {
                    (lib.mainloop_free)(mainloop);
                    return None;
                }

                let cb_ctx = Box::into_raw(Box::new(CallbackCtx {
                    mainloop,
                    signal_fn: lib.mainloop_signal,
                    peek_fn: lib.stream_peek,
                    drop_fn: lib.stream_drop,
                    peak_bits,
                }));

                (lib.context_set_state_cb)(context, Some(state_cb), cb_ctx as *mut c_void);
                if (lib.context_connect)(context, null(), 0, null()) < 0 {
                    (lib.context_set_state_cb)(context, None, null_mut());
                    (lib.context_unref)(context);
                    (lib.mainloop_free)(mainloop);
                    drop(Box::from_raw(cb_ctx));
                    return None;
                }

                if (lib.mainloop_start)(mainloop) < 0 {
                    (lib.context_set_state_cb)(context, None, null_mut());
                    (lib.context_disconnect)(context);
                    (lib.context_unref)(context);
                    (lib.mainloop_free)(mainloop);
                    drop(Box::from_raw(cb_ctx));
                    return None;
                }

                (lib.mainloop_lock)(mainloop);
                let ready = loop {
                    let st = (lib.context_get_state)(context);
                    if st == PA_CONTEXT_READY {
                        break true;
                    }
                    if st == PA_CONTEXT_FAILED || st == PA_CONTEXT_TERMINATED {
                        break false;
                    }
                    (lib.mainloop_wait)(mainloop);
                };
                if !ready {
                    (lib.mainloop_unlock)(mainloop);
                    (lib.mainloop_stop)(mainloop);
                    (lib.context_set_state_cb)(context, None, null_mut());
                    (lib.context_disconnect)(context);
                    (lib.context_unref)(context);
                    (lib.mainloop_free)(mainloop);
                    drop(Box::from_raw(cb_ctx));
                    return None;
                }

                let spec = PaSampleSpec {
                    format: PA_SAMPLE_FLOAT32LE,
                    rate: 25,
                    channels: 1,
                };
                let stream = (lib.stream_new)(context, c"mic-meter".as_ptr(), &spec, null());
                if stream.is_null() {
                    (lib.mainloop_unlock)(mainloop);
                    (lib.mainloop_stop)(mainloop);
                    (lib.context_set_state_cb)(context, None, null_mut());
                    (lib.context_disconnect)(context);
                    (lib.context_unref)(context);
                    (lib.mainloop_free)(mainloop);
                    drop(Box::from_raw(cb_ctx));
                    return None;
                }

                (lib.stream_set_state_cb)(stream, Some(state_cb), cb_ctx as *mut c_void);
                (lib.stream_set_read_cb)(stream, Some(read_cb), cb_ctx as *mut c_void);

                let attr = PaBufferAttr {
                    maxlength: u32::MAX,
                    tlength: u32::MAX,
                    prebuf: u32::MAX,
                    minreq: u32::MAX,
                    fragsize: 4,
                };
                let dev_c = device.and_then(|d| CString::new(d).ok());
                let dev_ptr = dev_c.as_ref().map_or(null(), |s| s.as_ptr());
                let flags = PA_STREAM_PEAK_DETECT | PA_STREAM_ADJUST_LATENCY | PA_STREAM_DONT_INHIBIT_AUTO_SUSPEND;
                let ok = (lib.stream_connect_record)(stream, dev_ptr, &attr, flags) >= 0;
                if ok {
                    let st = (lib.stream_get_state)(stream);
                    let _ = st == PA_STREAM_READY || st == PA_STREAM_FAILED || st == PA_STREAM_TERMINATED;
                }
                (lib.mainloop_unlock)(mainloop);

                if !ok {
                    (lib.mainloop_stop)(mainloop);
                    (lib.stream_set_read_cb)(stream, None, null_mut());
                    (lib.stream_set_state_cb)(stream, None, null_mut());
                    (lib.stream_unref)(stream);
                    (lib.context_set_state_cb)(context, None, null_mut());
                    (lib.context_disconnect)(context);
                    (lib.context_unref)(context);
                    (lib.mainloop_free)(mainloop);
                    drop(Box::from_raw(cb_ctx));
                    return None;
                }

                Some(Self {
                    lib,
                    mainloop,
                    context,
                    stream,
                    cb_ctx,
                })
            }
        }
    }

    impl Drop for PlatformMeter {
        fn drop(&mut self) {
            unsafe {
                (self.lib.mainloop_stop)(self.mainloop);
                (self.lib.stream_set_read_cb)(self.stream, None, null_mut());
                (self.lib.stream_set_state_cb)(self.stream, None, null_mut());
                let _ = (self.lib.stream_disconnect)(self.stream);
                (self.lib.stream_unref)(self.stream);
                (self.lib.context_set_state_cb)(self.context, None, null_mut());
                (self.lib.context_disconnect)(self.context);
                (self.lib.context_unref)(self.context);
                (self.lib.mainloop_free)(self.mainloop);
                drop(Box::from_raw(self.cb_ctx));
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    const CLSID_MMDEVICE_ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
    const IID_IMMDEVICE_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
    const IID_IAUDIO_CLIENT: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
    const IID_IAUDIO_METER_INFO: GUID = GUID::from_u128(0xc02216f6_8c67_4b5b_9d00_d008e73e0064);

    const E_CAPTURE: u32 = 1;
    const E_CONSOLE: u32 = 0;
    const AUDCLNT_SHAREMODE_SHARED: u32 = 0;

    #[repr(C)]
    struct ComObj {
        vtbl: *const *const c_void,
    }

    unsafe fn release(obj: *mut ComObj) {
        if !obj.is_null() {
            let f: unsafe extern "system" fn(*mut ComObj) -> u32 = std::mem::transmute(*(*obj).vtbl.add(2));
            let _ = f(obj);
        }
    }

    pub struct PlatformMeter {
        stop: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
    }

    impl PlatformMeter {
        pub fn start(device: Option<&str>, peak_bits: Arc<AtomicU32>) -> Option<Self> {
            let stop = Arc::new(AtomicBool::new(false));
            let stop_t = stop.clone();
            let dev_owned = device.map(str::to_owned);
            let join = thread::Builder::new()
                .name("mic-meter".into())
                .spawn(move || unsafe {
                    run_wasapi(dev_owned.as_deref(), stop_t, peak_bits);
                })
                .ok()?;
            Some(Self {
                stop,
                join: Some(join),
            })
        }
    }

    impl Drop for PlatformMeter {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    unsafe fn run_wasapi(device_id: Option<&str>, stop: Arc<AtomicBool>, peak_bits: Arc<AtomicU32>) {
        let hr = CoInitializeEx(null_mut(), COINIT_MULTITHREADED as u32);
        let initialized = hr >= 0;

        let mut enumerator: *mut ComObj = null_mut();
        let hr = CoCreateInstance(
            &CLSID_MMDEVICE_ENUMERATOR,
            null_mut(),
            CLSCTX_ALL,
            &IID_IMMDEVICE_ENUMERATOR,
            &mut enumerator as *mut *mut ComObj as *mut *mut c_void,
        );
        if hr < 0 || enumerator.is_null() {
            if initialized {
                CoUninitialize();
            }
            return;
        }

        let mut mmdevice: *mut ComObj = null_mut();
        if let Some(id) = device_id {
            let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
            let get_device: unsafe extern "system" fn(*mut ComObj, *const u16, *mut *mut ComObj) -> i32 =
                std::mem::transmute(*(*enumerator).vtbl.add(5));
            let _ = get_device(enumerator, wide.as_ptr(), &mut mmdevice);
        }
        if mmdevice.is_null() {
            let get_default: unsafe extern "system" fn(*mut ComObj, u32, u32, *mut *mut ComObj) -> i32 =
                std::mem::transmute(*(*enumerator).vtbl.add(4));
            let _ = get_default(enumerator, E_CAPTURE, E_CONSOLE, &mut mmdevice);
        }
        if mmdevice.is_null() {
            release(enumerator);
            if initialized {
                CoUninitialize();
            }
            return;
        }

        let activate: unsafe extern "system" fn(*mut ComObj, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*(*mmdevice).vtbl.add(3));

        let mut meter: *mut ComObj = null_mut();
        let _ = activate(
            mmdevice,
            &IID_IAUDIO_METER_INFO,
            CLSCTX_ALL,
            null_mut(),
            &mut meter as *mut *mut ComObj as *mut *mut c_void,
        );

        let mut client: *mut ComObj = null_mut();
        let mut started = false;
        if activate(
            mmdevice,
            &IID_IAUDIO_CLIENT,
            CLSCTX_ALL,
            null_mut(),
            &mut client as *mut *mut ComObj as *mut *mut c_void,
        ) >= 0
            && !client.is_null()
        {
            let get_mix_format: unsafe extern "system" fn(*mut ComObj, *mut *mut c_void) -> i32 =
                std::mem::transmute(*(*client).vtbl.add(8));
            let mut fmt: *mut c_void = null_mut();
            if get_mix_format(client, &mut fmt) >= 0 && !fmt.is_null() {
                let init: unsafe extern "system" fn(*mut ComObj, u32, u32, i64, i64, *const c_void, *const GUID) -> i32 =
                    std::mem::transmute(*(*client).vtbl.add(3));
                if init(client, AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, fmt, std::ptr::null()) >= 0 {
                    let start: unsafe extern "system" fn(*mut ComObj) -> i32 =
                        std::mem::transmute(*(*client).vtbl.add(10));
                    started = start(client) >= 0;
                }
                CoTaskMemFree(fmt);
            }
        }

        if !meter.is_null() {
            let get_peak: unsafe extern "system" fn(*mut ComObj, *mut f32) -> i32 =
                std::mem::transmute(*(*meter).vtbl.add(3));
            while !stop.load(Ordering::Acquire) {
                let mut peak = 0.0f32;
                if get_peak(meter, &mut peak) >= 0 && peak.is_finite() {
                    peak_bits.store(peak.max(0.0).to_bits(), Ordering::Relaxed);
                }
                thread::sleep(Duration::from_millis(35));
            }
        }

        if started && !client.is_null() {
            let stop_fn: unsafe extern "system" fn(*mut ComObj) -> i32 =
                std::mem::transmute(*(*client).vtbl.add(11));
            let _ = stop_fn(client);
        }
        release(client);
        release(meter);
        release(mmdevice);
        release(enumerator);
        if initialized {
            CoUninitialize();
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod platform {
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;
    pub struct PlatformMeter;
    impl PlatformMeter {
        pub fn start(_device: Option<&str>, _peak_bits: Arc<AtomicU32>) -> Option<Self> {
            None
        }
    }
}

use platform::PlatformMeter;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_peak_to_clamped_dbfs() {
        assert_eq!(peak_to_db(0.0), MIN_DB);
        assert_eq!(peak_to_db(0.0001), MIN_DB);
        assert!((peak_to_db(1.0) - 0.0).abs() < 0.01);
        assert!((peak_to_db(0.5) - (-6.02)).abs() < 0.05);
        assert!((peak_to_db(0.1) - (-20.0)).abs() < 0.05);
        assert_eq!(peak_to_db(2.5), MAX_DB);
        assert_eq!(peak_to_db(f32::NAN), MIN_DB);
    }

    #[test]
    fn smoothing_has_instant_attack_and_gradual_release() {
        assert_eq!(smooth_db(-50.0, -12.0), -12.0);
        let decayed = smooth_db(-12.0, -60.0);
        assert!(decayed > -60.0 && decayed < -12.0);
    }

    #[test]
    fn normalizes_default_device_ids() {
        assert_eq!(normalize_device_id(""), None);
        assert_eq!(normalize_device_id("default"), None);
        assert_eq!(normalize_device_id("default_input"), None);
        assert_eq!(normalize_device_id("alsa_input.usb"), Some("alsa_input.usb"));
    }
}
