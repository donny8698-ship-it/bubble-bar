use windows::Win32::System::Com::*;
fn main() { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
  let mut n = std::collections::BTreeMap::new(); let t = std::time::Instant::now();
  for a in bubble_bar::win::apps::list().iter().take(60) { if let Some(i) = bubble_bar::win::icons::load(&a.id, 56) { *n.entry((i.w, i.h)).or_insert(0) += 1; } }
  println!("{n:?} in {:?}", t.elapsed()); }
