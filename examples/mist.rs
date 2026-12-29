use bubble_bar::{ui, win::{glass::*, status}};
use windows::Win32::{System::Com::*, UI::{WindowsAndMessaging::*, HiDpi::*}};
fn main() { unsafe {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap(); ui::register().unwrap();
    let g = Gfx::new().unwrap(); let s = status::screens()[0].all;
    let t = std::time::Instant::now();
    match Mist::new(&g, ui::POP, (s.left, s.top), (s.right - s.left, s.bottom - s.top), true, true) { Ok(m) => { m.show(true).unwrap(); println!("shown in {:?}", t.elapsed());
        let mut q = MSG::default(); while t.elapsed().as_secs_f32() < 3.5 { while PeekMessageW(&mut q, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&q); } std::thread::sleep(std::time::Duration::from_millis(5)) } }
        Err(e) => println!("FAILED {e}") }
} }
