//! What is playing, from the same place Windows' own volume panel gets it.
use super::{icons::Image, util::Wake};
use std::{sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel}, time::Duration};
use windows::{
    Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status},
    Win32::{Graphics::Imaging::*, System::{Com::*, WinRT::CreateStreamOverRandomAccessStream}},
    core::*,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do { Previous, Toggle, Next }
#[derive(Clone, Debug, PartialEq)]
pub struct Playing { pub title: String, pub artist: String, pub playing: bool, pub previous: bool, pub next: bool }
pub enum Ask { Watch(bool), Do(Do) }
/// What is playing and, when it has changed, its picture.
pub type News = (Option<Playing>, Option<Option<Image>>);

pub fn start(tell: Sender<News>, wake: Wake) -> Sender<Ask> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        run(rx, tell, wake);
    });
    tx
}

fn run(rx: Receiver<Ask>, tell: Sender<News>, wake: Wake) {
    let mut manager: Option<Manager> = None;
    let mut last: Option<Option<Playing>> = None;
    let (mut watching, mut art_of) = (false, String::new());
    // a new song's picture comes a moment after its name
    let mut again = 0;
    loop {
        if watching {
            if manager.is_none() { manager = Manager::RequestAsync().and_then(|a| a.join()).ok() }
            let s = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
            let p = s.as_ref().and_then(|s| now(s).ok());
            let name = p.as_ref().map_or(String::new(), |p| format!("{}\n{}", p.title, p.artist));
            if name != art_of { art_of = name; again = 3 }
            let art = (again > 0).then(|| s.as_ref().and_then(|s| art(s).ok()));
            if let Some(a) = &art { again = if a.is_some() && again < 3 { 0 } else { again - 1 } }
            if art.is_some() || last.as_ref() != Some(&p) { last = Some(p.clone()); if tell.send((p, art)).is_err() { return } wake.now() }
        }
        match if watching { rx.recv_timeout(Duration::from_millis(600)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
            Ok(Ask::Watch(w)) => { watching = w; if w { last = None; art_of = "\n".into() } }
            Ok(Ask::Do(d)) => if let Some(s) = manager.as_ref().and_then(|m| m.GetCurrentSession().ok()) {
                let _ = match d { Do::Previous => s.TrySkipPreviousAsync(), Do::Toggle => s.TryTogglePlayPauseAsync(), Do::Next => s.TrySkipNextAsync() }.and_then(|a| a.join());
                std::thread::sleep(Duration::from_millis(60));
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn now(s: &Session) -> Result<Playing> {
    let (m, i) = (s.TryGetMediaPropertiesAsync()?.join()?, s.GetPlaybackInfo()?);
    let c = i.Controls()?;
    let title = m.Title()?.to_string_lossy();
    if title.trim().is_empty() { return Err(Error::empty()) }
    Ok(Playing { title, artist: m.Artist()?.to_string_lossy(), playing: i.PlaybackStatus()? == Status::Playing, previous: c.IsPreviousEnabled().unwrap_or(false), next: c.IsNextEnabled().unwrap_or(false) })
}
fn art(s: &Session) -> Result<Image> {
    let r = s.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&r)?;
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 { return Err(Error::empty()) }
        // the short side fills the square; no more points than the screen can show
        let k = (256.0 / w.min(h) as f32).min(1.0);
        let (w, h) = (((w as f32 * k) as u32).clamp(1, 1024), ((h as f32 * k) as u32).clamp(1, 1024));
        let small = f.CreateBitmapScaler()?;
        small.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let out = f.CreateFormatConverter()?;
        out.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        out.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Image { w, h, px })
    }
}
