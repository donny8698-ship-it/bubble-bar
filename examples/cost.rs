use bubble_bar::{ui, win::{glass::*, status}}; use windows::Win32::{System::Com::*, UI::{WindowsAndMessaging::*, HiDpi::*}};
fn main() { unsafe {
  let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap(); ui::register().unwrap();
  let g = Gfx::new().unwrap(); let s = status::screens()[0].all; let w = Glass::new(&g, ui::POP, windows::core::w!("cost"), (s.left, s.top), (460.0, 700.0), 1.0, WS_EX_NOACTIVATE).unwrap();
  let px = vec![200u8; 56*56*4]; let b = g.bitmap(56, 56, &px).unwrap(); let t = Theme::dark();
  let r = Rect::new(36.0, 36.0, 388.0, 600.0);
  let run = |name: &str, f: &dyn Fn(&Pen, f32)| { let mut v: Vec<f32> = (0..25).map(|i| { let k = 0.8 + i as f32 * 0.008; let t = std::time::Instant::now(); w.draw(&g, |d| f(d, k)).unwrap(); let e = t.elapsed().as_secs_f32() * 1000.0; std::thread::sleep(std::time::Duration::from_millis(9)); e }).collect(); v.sort_by(f32::total_cmp); println!("{name:32} middle {:5.2} worst {:5.2}", v[12], v[24]); };
  let grp = |d: &Pen, k: f32, a: f32, f: &dyn Fn()| d.group((200.0, 600.0), (k, k), (0.0, 0.0), a, || f());
  run("nothing", &|_, _| {}); run("shadow", &|d, _| d.shadow(Shape::new(r, 30.0, 1.0), 14.0, 0.17)); run("skin", &|d, _| d.skin(Shape::new(r, 30.0, 1.0), &t));
  run("1 picture still", &|d, _| d.image(&b, Rect::new(50.0, 50.0, 32.0, 32.0), 1.0)); run("7 pictures still", &|d, _| for i in 0..7 { d.image(&b, Rect::new(50.0, 50.0 + 60.0 * i as f32, 32.0, 32.0), 1.0) });
  run("7 pictures growing", &|d, k| grp(d, k, 1.0, &|| for i in 0..7 { d.image(&b, Rect::new(50.0, 50.0 + 60.0 * i as f32, 32.0, 32.0), 1.0) }));
  let words = |d: &Pen| for i in 0..14 { d.text(["Rust Windows taskbar", "Kindly refer the document"][i % 2], Rect::new(90.0, 50.0 + 24.0 * i as f32, 300.0, 20.0), 12.0 + (i % 3) as f32, i % 2 == 0, t.ink, Align::Left) };
  run("14 lines still", &|d, _| words(d)); run("14 lines growing", &|d, k| grp(d, k, 1.0, &|| words(d))); run("14 lines growing, fading", &|d, k| grp(d, k, 0.5, &|| words(d)));
  let han = |d: &Pen| for i in 0..7 { d.text(["三哥 Henry 中文字", "好 🎉👍😀"][i % 2], Rect::new(90.0, 50.0 + 24.0 * i as f32, 300.0, 20.0), 14.0, false, t.ink, Align::Left) };
  run("7 Chinese and emoji growing", &|d, k| grp(d, k, 1.0, &|| han(d)));
} }
