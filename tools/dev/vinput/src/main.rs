//! vinput: inject pointer input through zwlr_virtual_pointer_v1 into the compositor named by WAYLAND_DISPLAY.
//! Usage: vinput [--size WxH] <cmd>...   cmds: move X Y | click X Y [left|right] | drag X1 Y1 X2 Y2 | scroll DY | down X Y | up
//! Refuses to run unless SHADOWLESS_VINPUT_OK=1 (guard against accidentally targeting a real session).
use std::{thread::sleep, time::{Duration, Instant}};
use wayland_client::{protocol::{wl_registry, wl_seat}, Connection, Dispatch, QueueHandle, globals::{registry_queue_init, GlobalListContents}};
use wayland_protocols_wlr::virtual_pointer::v1::client::{zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1};

struct S;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for S { fn event(_: &mut S, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<S>) {} }
impl Dispatch<wl_seat::WlSeat, ()> for S { fn event(_: &mut S, _: &wl_seat::WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<S>) {} }
impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for S { fn event(_: &mut S, _: &ZwlrVirtualPointerManagerV1, _: <ZwlrVirtualPointerManagerV1 as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<S>) {} }
impl Dispatch<ZwlrVirtualPointerV1, ()> for S { fn event(_: &mut S, _: &ZwlrVirtualPointerV1, _: <ZwlrVirtualPointerV1 as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<S>) {} }

fn main() {
    if std::env::var("SHADOWLESS_VINPUT_OK").as_deref() != Ok("1") { eprintln!("vinput: set SHADOWLESS_VINPUT_OK=1 (isolated sessions only)"); std::process::exit(2); }
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let (mut w, mut h) = (1280u32, 720u32);
    if a.first().map(String::as_str) == Some("--size") { let s = a.remove(1); a.remove(0); let (x, y) = s.split_once('x').unwrap(); w = x.parse().unwrap(); h = y.parse().unwrap(); }
    let conn = Connection::connect_to_env().expect("WAYLAND_DISPLAY");
    let (globals, mut q) = registry_queue_init::<S>(&conn).unwrap();
    let qh = q.handle();
    let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ()).expect("wl_seat");
    let mgr: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=2, ()).expect("zwlr_virtual_pointer_manager_v1");
    let p = mgr.create_virtual_pointer(Some(&seat), &qh, ());
    let t0 = Instant::now();
    let now = || t0.elapsed().as_millis() as u32;
    let mut st = S;
    let mut flush = |q: &mut wayland_client::EventQueue<S>, st: &mut S| { conn.flush().unwrap(); q.roundtrip(st).unwrap(); };
    // let the compositor create the pointer capability and clients rebind
    sleep(Duration::from_millis(300));
    let mv = |x: u32, y: u32| { p.motion_absolute(now(), x, y, w, h); p.frame(); };
    let btn = |down: bool| { p.button(now(), 0x110, if down { wayland_client::protocol::wl_pointer::ButtonState::Pressed } else { wayland_client::protocol::wl_pointer::ButtonState::Released }); p.frame(); };
    let n = |s: &String| s.parse::<u32>().unwrap();
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "move" => { mv(n(&a[i + 1]), n(&a[i + 2])); i += 3; }
            "click" => { mv(n(&a[i + 1]), n(&a[i + 2])); flush(&mut q, &mut st); sleep(Duration::from_millis(120)); btn(true); flush(&mut q, &mut st); sleep(Duration::from_millis(60)); btn(false); i += 3; }
            "down" => { mv(n(&a[i + 1]), n(&a[i + 2])); flush(&mut q, &mut st); sleep(Duration::from_millis(120)); btn(true); i += 3; }
            "up" => { btn(false); i += 1; }
            "drag" => {
                let (x1, y1, x2, y2) = (n(&a[i + 1]) as i32, n(&a[i + 2]) as i32, n(&a[i + 3]) as i32, n(&a[i + 4]) as i32);
                mv(x1 as u32, y1 as u32); flush(&mut q, &mut st); sleep(Duration::from_millis(120)); btn(true); flush(&mut q, &mut st);
                for s in 1..=20 { mv((x1 + (x2 - x1) * s / 20) as u32, (y1 + (y2 - y1) * s / 20) as u32); flush(&mut q, &mut st); sleep(Duration::from_millis(16)); }
                btn(false); i += 5;
            }
            "scroll" => {
                use wayland_client::protocol::wl_pointer::{Axis, AxisSource};
                let dy: i32 = a[i + 1].parse::<i32>().expect("scroll notches").clamp(-500, 500);
                // wheel notches: source + continuous value + discrete steps (compositors differ in what they forward)
                for _ in 0..dy.abs() {
                    p.axis_source(AxisSource::Wheel);
                    p.axis_discrete(now(), Axis::VerticalScroll, dy.signum() as f64 * 15.0, dy.signum());
                    p.frame();
                    flush(&mut q, &mut st);
                    sleep(Duration::from_millis(30));
                }
                i += 2;
            }
            // grim FILE: screenshot while the virtual pointer is still held (it leaves the surface when vinput exits).
            "grim" => { flush(&mut q, &mut st); sleep(Duration::from_millis(400)); let _ = std::process::Command::new("grim").args(["-c", a[i + 1].as_str()]).status(); i += 2; }
            "sleep" => { sleep(Duration::from_millis(n(&a[i + 1]) as u64)); i += 2; }
            x => panic!("unknown cmd {x}"),
        }
        flush(&mut q, &mut st);
    }
    sleep(Duration::from_millis(100));
    p.destroy();
    flush(&mut q, &mut st);
}
