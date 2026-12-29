//! A borderless window made of live-blurred glass shapes with Direct2D drawing on top.
//! The blur is moved and clipped by Windows' compositor; the drawing is redrawn only when asked.
use std::{collections::HashMap, mem::ManuallyDrop};
use windows::{
    Graphics::Effects::*,
    System::DispatcherQueueController,
    UI::Composition::{AnimationDirection, AnimationIterationBehavior, CompositionBackdropBrush, CompositionEffectSourceParameter, CompositionRoundedRectangleGeometry, CompositionStretch, CompositionSurfaceBrush, Compositor, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *}, Direct3D::*, Direct3D11::*, DirectWrite::*, Dwm::*, Dxgi::{Common::*, *},
        },
        System::{LibraryLoader::GetModuleHandleW, WinRT::{Composition::*, Graphics::Direct2D::*, *}},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

fn px(v: f32, scale: f32) -> i32 { (v * scale).round().max(1.0) as i32 }

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    pub fn grow(&self, d: f32) -> Self { Self::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d) }
    pub fn mid(&self) -> (f32, f32) { (self.x + self.w / 2.0, self.y + self.h / 2.0) }
    pub(crate) fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } }
}

/// Red, green, blue 0..255 and opacity 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8, pub f32);
impl Color {
    pub fn fade(self, k: f32) -> Self { Self(self.0, self.1, self.2, self.3 * k) }
    fn d2d(self) -> D2D1_COLOR_F { D2D1_COLOR_F { r: self.0 as f32 / 255.0, g: self.1 as f32 / 255.0, b: self.2 as f32 / 255.0, a: self.3 } }
}

/// Everything the windows share: graphics devices, fonts, the compositor.
/// Text, size, width, height, bold, icon font, alignment.
type TextKey = (String, u32, u32, u32, bool, bool, Align);
pub struct Gfx {
    pub comp: Compositor,
    blur: CompositionBackdropBrush,
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    util: ID2D1DeviceContext,
    pub factory: ID2D1Factory1,
    pub dwrite: IDWriteFactory,
    formats: std::cell::RefCell<HashMap<(u32, bool, bool), IDWriteTextFormat>>,
    /// Text already laid out; most of it is the same from one frame to the next.
    layouts: std::cell::RefCell<HashMap<TextKey, IDWriteTextLayout>>,
    /// Wrapped text, by its size, width and height.
    paras: std::cell::RefCell<HashMap<(String, u32, u32, u32), IDWriteTextLayout>>,
    widths: std::cell::RefCell<HashMap<(String, u32, bool), f32>>,
    /// Colour runs for the glass; making one is the slowest part of drawing it.
    stops: std::cell::RefCell<HashMap<Vec<(u32, u32)>, ID2D1GradientStopCollection>>,
    solid: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle1,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            // a thread can have only one, and it outlives a reset of the graphics card
            thread_local! { static QUEUE: std::cell::OnceCell<DispatcherQueueController> = const { std::cell::OnceCell::new() }; }
            if QUEUE.with(|q| q.get().is_none()) {
                let new = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
                QUEUE.with(|q| { let _ = q.set(new); });
            }
            let mut d3d = None;
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok() { break }
            }
            let d3d: ID3D11Device = d3d.ok_or_else(|| Error::from(E_FAIL))?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let comp = Compositor::new()?;
            let blur = comp.CreateHostBackdropBrush()?;
            let util = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let solid = util.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let round = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, ..Default::default() }, None)?;
            Ok(Self { layouts: Default::default(), paras: Default::default(), widths: Default::default(), stops: Default::default(), solid, round, comp, blur, d3d, d2d, util, factory, dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?, formats: Default::default() })
        }
    }
    /// A small picture for the compositor, worked out point by point: blue, green, red, opacity, 0 to 1 and already multiplied.
    fn picture(&self, w: u32, h: u32, f: impl Fn(f32, f32) -> [f32; 4]) -> Result<CompositionSurfaceBrush> {
        let px: Vec<u8> = (0..w * h).flat_map(|i| f(((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32)).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
        let chain = Glass::chain(self, w as i32, h as i32)?;
        unsafe {
            let t: ID3D11Texture2D = chain.GetBuffer(0)?;
            self.d3d.GetImmediateContext()?.UpdateSubresource(&t, 0, None, px.as_ptr().cast(), w * 4, 0);
            chain.Present(0, DXGI_PRESENT(0)).ok()?;
            let b = self.comp.CreateSurfaceBrushWithSurface(&self.comp.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&chain)?)?;
            b.SetStretch(CompositionStretch::Fill)?;
            Ok(b)
        }
    }
    /// False once the graphics card has been reset; everything must then be made again.
    pub fn alive(&self) -> bool { unsafe { self.d3d.GetDeviceRemovedReason().is_ok() } }

    pub fn format(&self, size: f32, bold: bool, icons: bool) -> IDWriteTextFormat {
        self.formats.borrow_mut().entry(((size * 10.0) as u32, bold, icons)).or_insert_with(|| unsafe {
            let f = self.dwrite.CreateTextFormat(if icons { w!("Segoe Fluent Icons") } else { w!("Segoe UI Variable Text") }, None,
                if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL }, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-US")).expect("font");
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if let Ok(dots) = self.dwrite.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots);
            }
            f
        }).clone()
    }
    /// A picture every window can draw.
    pub fn bitmap(&self, w: u32, h: u32, bgra: &[u8]) -> Result<ID2D1Bitmap1> {
        if w == 0 || h == 0 || bgra.len() < (w * h * 4) as usize { return Err(E_INVALIDARG.into()) }
        unsafe {
            self.util.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(bgra.as_ptr().cast()), w * 4, &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default()
            })
        }
    }
    fn paragraph(&self, text: &str, size: f32, w: f32, h: f32) -> Option<IDWriteTextLayout> {
        let key = (text.to_string(), size.to_bits(), w.to_bits(), h.to_bits());
        if let Some(l) = self.paras.borrow().get(&key) { return Some(l.clone()) }
        let t: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let l = self.dwrite.CreateTextLayout(&t, &self.format(size, false, false), w, h).ok()?;
            l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
            l.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR).ok()?;
            let mut all = self.paras.borrow_mut();
            if all.len() > 200 { all.clear() }
            all.insert(key, l.clone());
            Some(l)
        }
    }
    /// How tall text is when wrapped at this width.
    pub fn tall(&self, text: &str, size: f32, w: f32) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        self.paragraph(text, size, w, 4000.0).map_or(size * 1.4, |l| if unsafe { l.GetMetrics(&mut m) }.is_ok() { m.height.ceil() } else { size * 1.4 })
    }
    pub fn measure(&self, text: &str, size: f32, bold: bool) -> f32 {
        let k = (text.to_string(), size.to_bits(), bold);
        if let Some(w) = self.widths.borrow().get(&k) { return *w }
        let w = self.measure_new(text, size, bold);
        let mut all = self.widths.borrow_mut();
        if all.len() > 500 { all.clear() }
        all.insert(k, w);
        w
    }
    fn measure_new(&self, text: &str, size: f32, bold: bool) -> f32 {
        let t: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            match self.dwrite.CreateTextLayout(&t, &self.format(size, bold, false), 4000.0, 100.0) {
                Ok(l) if l.GetMetrics(&mut m).is_ok() => m.widthIncludingTrailingWhitespace,
                _ => t.len() as f32 * size * 0.5,
            }
        }
    }
}

/// A blurred shape: position, corner radii across and down, opacity.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Shape { pub r: Rect, pub rx: f32, pub ry: f32, pub a: f32 }
impl Shape { pub fn new(r: Rect, radius: f32, a: f32) -> Self { Self { r, rx: radius, ry: radius, a } } }

struct Pane { visual: SpriteVisual, shape: CompositionRoundedRectangleGeometry, now: Option<Shape> }

pub struct Glass {
    pub hwnd: HWND,
    /// Size in our own units; multiply by `scale` for pixels.
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    _target: DesktopWindowTarget,
    under: ContainerVisual,
    top: SpriteVisual,
    panes: Vec<Pane>,
    pane_scale: f32,
    chain: IDXGISwapChain1,
    ctx: ID2D1DeviceContext,
}

impl Glass {
    /// `class` must already be registered. The window starts hidden.
    pub fn new(g: &Gfx, class: PCWSTR, title: PCWSTR, at: (i32, i32), size: (f32, f32), scale: f32, extra: WINDOW_EX_STYLE) -> Result<Self> {
        let ((x, y), (w, h)) = (at, (px(size.0, scale), px(size.1, scale)));
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | extra, class, title, WS_POPUP, x, y, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let on = BOOL(1);
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), 4)?;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_EXCLUDED_FROM_PEEK, (&raw const on).cast(), 4);
            let target = g.comp.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
            let root = g.comp.CreateContainerVisual()?;
            let under = g.comp.CreateContainerVisual()?;
            let top = g.comp.CreateSpriteVisual()?;
            root.Children()?.InsertAtBottom(&under)?;
            root.Children()?.InsertAtTop(&top)?;
            target.SetRoot(&root)?;
            let chain = Self::chain(g, w, h)?;
            top.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&g.comp.cast::<ICompositorInterop>()?.CreateCompositionSurfaceForSwapChain(&chain)?)?)?;
            top.SetSize(Vector2 { x: w as f32, y: h as f32 })?;
            let ctx = g.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mut s = Self { hwnd, w: size.0, h: size.1, scale, _target: target, under, top, panes: vec![], pane_scale: scale, chain, ctx };
            s.retarget()?;
            Ok(s)
        }
    }
    fn chain(g: &Gfx, w: i32, h: i32) -> Result<IDXGISwapChain1> {
        unsafe {
            let f: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            f.CreateSwapChainForComposition(&g.d3d, &DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1) as u32, Height: h.max(1) as u32, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default()
            }, None)
        }
    }
    fn retarget(&mut self) -> Result<()> {
        unsafe {
            let s: IDXGISurface = self.chain.GetBuffer(0)?;
            let b = self.ctx.CreateBitmapFromDxgiSurface(&s, Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, colorContext: ManuallyDrop::new(None),
            }))?;
            self.ctx.SetTarget(&b);
            Ok(())
        }
    }
    /// Moves and resizes. `at` is in pixels on the desktop.
    pub fn place(&mut self, at: (i32, i32), size: (f32, f32), scale: f32) -> Result<()> {
        let (w, h) = (px(size.0, scale), px(size.1, scale));
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), at.0, at.1, w, h, SWP_NOACTIVATE)?; }
        let same = (px(self.w, self.scale), px(self.h, self.scale)) == (w, h);
        (self.w, self.h, self.scale) = (size.0, size.1, scale);
        if same { return Ok(()) }
        unsafe {
            self.ctx.SetTarget(None);
            self.chain.ResizeBuffers(0, w.max(1) as u32, h.max(1) as u32, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        self.top.SetSize(Vector2 { x: w as f32, y: h as f32 })?;
        self.retarget()
    }
    /// Sets the blurred shapes: position, corner radius, opacity. Cheap when nothing changed.
    pub fn panes(&mut self, g: &Gfx, want: &[Shape]) -> Result<()> {
        while self.panes.len() < want.len() {
            let v = g.comp.CreateSpriteVisual()?;
            let shape = g.comp.CreateRoundedRectangleGeometry()?;
            v.SetBrush(&g.blur)?;
            v.SetClip(&g.comp.CreateGeometricClipWithGeometry(&shape)?)?;
            self.under.Children()?.InsertAtTop(&v)?;
            self.panes.push(Pane { visual: v, shape, now: None });
        }
        let moved = std::mem::replace(&mut self.pane_scale, self.scale) != self.scale;
        for (i, p) in self.panes.iter_mut().enumerate() {
            let t = want.get(i).copied().unwrap_or_default();
            if p.now == Some(t) && !moved { continue }
            let (k, a) = (self.scale, t.a);
            let r = Rect::new(t.r.x * k, t.r.y * k, t.r.w * k, t.r.h * k);
            p.visual.SetOffset(Vector3 { x: r.x, y: r.y, z: 0.0 })?;
            p.visual.SetSize(Vector2 { x: r.w, y: r.h })?;
            p.shape.SetSize(Vector2 { x: r.w, y: r.h })?;
            p.shape.SetCornerRadius(Vector2 { x: (t.rx * k).min(r.w / 2.0), y: (t.ry * k).min(r.h / 2.0) })?;
            p.visual.SetOpacity(a)?;
            p.now = Some(t);
        }
        Ok(())
    }
    /// Draws onto a picture as large as the window, to be shown at changing sizes afterwards.
    /// Text drawn at a new size every frame is slow, Chinese and emoji most of all.
    pub fn hold(&self, g: &Gfx, f: impl FnOnce(&Pen)) -> Result<ID2D1Bitmap1> {
        unsafe {
            let window = self.ctx.GetTarget()?;
            let b = self.ctx.CreateBitmap(D2D_SIZE_U { width: px(self.w, self.scale) as u32, height: px(self.h, self.scale) as u32 }, None, 0, &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, colorContext: ManuallyDrop::new(None),
            })?;
            self.ctx.SetTarget(&b);
            self.ctx.BeginDraw();
            self.ctx.Clear(None);
            let base = Matrix3x2::scale(self.scale, self.scale);
            self.ctx.SetTransform(&base);
            f(&Pen { g, c: &self.ctx, base });
            let r = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(&window);
            r.map(|_| b)
        }
    }
    /// Redraws the window's contents.
    pub fn draw(&self, g: &Gfx, f: impl FnOnce(&Pen)) -> Result<()> {
        unsafe {
            self.ctx.BeginDraw();
            self.ctx.Clear(None);
            let base = Matrix3x2::scale(self.scale, self.scale);
            self.ctx.SetTransform(&base);
            f(&Pen { g, c: &self.ctx, base });
            self.ctx.EndDraw(None, None)?;
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
    pub fn show(&self, on: bool) { unsafe { let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }); } }
}
impl Drop for Glass { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }

/// Direct2D's "alpha mask": the blur, only as thick as the mask is opaque there.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Cut;
impl IGraphicsEffectSource_Impl for Cut_Impl {}
impl IGraphicsEffect_Impl for Cut_Impl {
    fn Name(&self) -> Result<HSTRING> { Ok(HSTRING::new()) }
    fn SetName(&self, _: &HSTRING) -> Result<()> { Ok(()) }
}
impl IGraphicsEffectD2D1Interop_Impl for Cut_Impl {
    fn GetEffectId(&self) -> Result<GUID> { Ok(CLSID_D2D1AlphaMask) }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> { Err(E_INVALIDARG.into()) }
    fn GetPropertyCount(&self) -> Result<u32> { Ok(0) }
    fn GetProperty(&self, _: u32) -> Result<windows::Foundation::IPropertyValue> { Err(E_BOUNDS.into()) }
    fn GetSource(&self, i: u32) -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(if i == 0 { h!("blur") } else { h!("mask") })?.cast() }
    fn GetSourceCount(&self) -> Result<u32> { Ok(2) }
}

fn span(seconds: f32) -> windows::Foundation::TimeSpan { windows::Foundation::TimeSpan { duration: (seconds * 1e7) as i64 } }

/// Blur over most of a screen, solid in the middle and thinning out to nothing at the edges,
/// with slow smoke in it. Windows' compositor moves it, so it costs us nothing while it is up.
pub struct Mist { pub hwnd: HWND, _target: DesktopWindowTarget, root: ContainerVisual, motion: bool }
impl Mist {
    pub fn new(g: &Gfx, class: PCWSTR, at: (i32, i32), size: (i32, i32), dark: bool, motion: bool) -> Result<Self> {
        let (w, h) = (size.0 as f32, size.1 as f32);
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, class, w!("Mist"), WS_POPUP, at.0, at.1, size.0, size.1, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let on = BOOL(1);
            DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), 4)?;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_EXCLUDED_FROM_PEEK, (&raw const on).cast(), 4);
            let target = g.comp.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)?;
            let root = g.comp.CreateContainerVisual()?;
            root.SetOpacity(0.0)?;
            target.SetRoot(&root)?;
            // the picture that says how thick the mist is at each place
            let (mw, mh) = (192u32, 108u32);
            let mask = g.picture(mw, mh, |x, y| {
                let soft = |k: f32| { let k = ((k.min(1.0 - k) - 0.015) / 0.15).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) };
                let a = soft(x) * soft(y);
                [a, a, a, a]
            })?;
            let blur = g.comp.CreateSpriteVisual()?;
            blur.SetSize(Vector2 { x: w, y: h })?;
            let cut = g.comp.CreateEffectFactory(&IGraphicsEffect::from(Cut))?.CreateBrush()?;
            cut.SetSourceParameter(h!("blur"), &g.blur)?;
            cut.SetSourceParameter(h!("mask"), &mask)?;
            blur.SetBrush(&cut)?;
            let all = root.Children()?;
            all.InsertAtBottom(&blur)?;
            // a breath of colour over the blur, just as soft at the edges
            let tint = g.comp.CreateSpriteVisual()?;
            tint.SetSize(Vector2 { x: w, y: h })?;
            let veil = g.comp.CreateMaskBrush()?;
            let c = if dark { windows::UI::Color { A: 66, R: 57, G: 61, B: 67 } } else { windows::UI::Color { A: 94, R: 255, G: 255, B: 255 } };
            veil.SetSource(&g.comp.CreateColorBrushWithColor(c)?)?;
            veil.SetMask(&mask)?;
            tint.SetBrush(&veil)?;
            all.InsertAtTop(&tint)?;
            // three clouds of smoke, drifting to and fro: left, top, width, height, seconds, way there
            let cloud = g.picture(128, 128, |x, y| {
                let k = (1.0 - ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() * 2.0).clamp(0.0, 1.0);
                let a = 0.26 * k * k * (3.0 - 2.0 * k);
                [a * 0.99, a * 0.93, a * 0.89, a]
            })?;
            for (x, y, cw, ch, s, to) in [(0.02, 0.10, 0.52, 0.56, 19.0, (0.10, 0.07)), (0.46, 0.04, 0.50, 0.60, 25.0, (-0.09, 0.08)), (0.20, 0.42, 0.62, 0.52, 31.0, (0.08, -0.06))] {
                let v = g.comp.CreateSpriteVisual()?;
                v.SetSize(Vector2 { x: w * cw, y: h * ch })?;
                let from = Vector3 { x: w * x, y: h * y, z: 0.0 };
                v.SetOffset(from)?;
                v.SetBrush(&cloud)?;
                if motion {
                    let a = g.comp.CreateVector3KeyFrameAnimation()?;
                    let ease = g.comp.CreateCubicBezierEasingFunction(Vector2 { x: 0.42, y: 0.0 }, Vector2 { x: 0.58, y: 1.0 })?;
                    a.InsertKeyFrame(0.0, from)?;
                    a.InsertKeyFrameWithEasingFunction(1.0, Vector3 { x: from.x + w * to.0, y: from.y + h * to.1, z: 0.0 }, &ease)?;
                    a.SetDuration(span(s))?;
                    a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                    a.SetDirection(AnimationDirection::Alternate)?;
                    v.StartAnimation(h!("Offset"), &a)?;
                }
                all.InsertAtTop(&v)?;
            }
            Ok(Self { hwnd, _target: target, root, motion })
        }
    }
    /// Comes up or thins out in the time the search window takes. Hide it with `gone` afterwards.
    pub fn show(&self, on: bool) -> Result<()> {
        if on { unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); } }
        let to = if on { 1.0 } else { 0.0 };
        if !self.motion { return self.root.SetOpacity(to) }
        let c = self.root.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(span(if on { 0.16 } else { 0.12 }))?;
        self.root.StartAnimation(h!("Opacity"), &a)
    }
    pub fn gone(&self) { unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); } }
}
impl Drop for Mist { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.hwnd); } } }

const EVERYWHERE: D2D_RECT_F = D2D_RECT_F { left: -1e6, top: -1e6, right: 1e6, bottom: 1e6 };

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align { Left, Center, Right }

/// Drawing helpers for one frame.
pub struct Pen<'a> { pub g: &'a Gfx, pub c: &'a ID2D1DeviceContext, base: Matrix3x2 }
impl Pen<'_> {
    /// One brush for everything, so use it before asking for the next.
    fn brush(&self, c: Color) -> &ID2D1SolidColorBrush { unsafe { self.g.solid.SetColor(&c.d2d()) } &self.g.solid }
    pub fn gradient(&self, a: (f32, f32), b: (f32, f32), stops: &[(f32, Color)]) -> ID2D1LinearGradientBrush {
        // opacity in 250 steps, so a fade reuses its colours from one time to the next
        let fine = |a: f32| (a * 250.0).round();
        let id: Vec<_> = stops.iter().map(|(p, c)| (p.to_bits(), (c.0 as u32) << 24 | (c.1 as u32) << 16 | (c.2 as u32) << 8 | fine(c.3) as u32)).collect();
        let known = self.g.stops.borrow().get(&id).cloned();
        unsafe {
            let k = known.unwrap_or_else(|| {
                let s: Vec<_> = stops.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: Color(c.0, c.1, c.2, fine(c.3) / 250.0).d2d() }).collect();
                let t: &ID2D1RenderTarget = self.c;
                let k = t.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).expect("stops");
                let mut all = self.g.stops.borrow_mut();
                if all.len() > 400 { all.clear() }
                all.insert(id, k.clone());
                k
            });
            self.c.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: a.0, y: a.1 }, endPoint: Vector2 { x: b.0, y: b.1 } }, None, &k).expect("gradient")
        }
    }
    fn rr(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT { let k = radius.min(r.w / 2.0).min(r.h / 2.0); D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: k, radiusY: k } }
    pub fn fill(&self, r: Rect, radius: f32, c: Color) { unsafe { self.c.FillRoundedRectangle(&Self::rr(r, radius), self.brush(c)) } }
    pub fn fill_with(&self, r: Rect, radius: f32, b: &ID2D1LinearGradientBrush) { unsafe { self.c.FillRoundedRectangle(&Self::rr(r, radius), b) } }
    pub fn line(&self, r: Rect, radius: f32, width: f32, b: &ID2D1LinearGradientBrush) { unsafe { self.c.DrawRoundedRectangle(&Self::rr(r, radius), b, width, None) } }
    pub fn fill_shape(&self, s: Shape, b: &ID2D1LinearGradientBrush) { unsafe { self.c.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: s.r.d2d(), radiusX: s.rx.min(s.r.w / 2.0), radiusY: s.ry.min(s.r.h / 2.0) }, b) } }
    /// Tint, sheen and the soft bright rim that make a shape read as glass.
    pub fn glass(&self, r: Rect, radius: f32, t: &Theme) { self.skin(Shape::new(r, radius, 1.0), t) }
    /// Like `glass`, with its own opacity and different roundness across and down.
    pub fn skin(&self, s: Shape, t: &Theme) {
        let r = s.r;
        let rr = |r: Rect, d: f32| D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: (s.rx - d).min(r.w / 2.0).max(0.0), radiusY: (s.ry - d).min(r.h / 2.0).max(0.0) };
        let fill = |b: &ID2D1Brush| unsafe { self.c.FillRoundedRectangle(&rr(r, 0.0), b) };
        let (tint, sheen) = (t.tint.fade(s.a), t.sheen.fade(s.a));
        fill(self.brush(tint).into());
        fill(&self.gradient((r.x, r.y), (r.x + r.w * 0.6, r.y + r.h), &[(0.0, sheen), (0.7, sheen.fade(0.0))]).into());
        // two overlapping soft strokes: no hard one-pixel line, so curves stay smooth
        let rim = |k: f32| { let k = k * s.a; self.gradient((r.x, r.y), (r.x + r.w, r.y + r.h), &[(0.0, t.rim.fade(k)), (0.35, t.rim.fade(0.28 * k)), (0.65, t.rim.fade(0.24 * k)), (1.0, t.rim.fade(0.65 * k))]) };
        unsafe {
            self.c.DrawRoundedRectangle(&rr(r.grow(-1.0), 1.0), &rim(0.30), 2.0, None);
            self.c.DrawRoundedRectangle(&rr(r.grow(-0.9), 0.9), &rim(0.55), 1.0, None);
        }
    }
    /// A soft shadow around a shape, never under it.
    pub fn shadow(&self, s: Shape, size: f32, dark: f32) {
        let mut d = 0.5;
        while d < size {
            let k = 1.0 - d / size;
            let r = s.r.grow(d);
            let rr = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: (s.rx + d).min(r.w / 2.0), radiusY: (s.ry + d).min(r.h / 2.0) };
            unsafe { self.c.DrawRoundedRectangle(&rr, self.brush(Color(0, 0, 0, dark * k * k * s.a)), 1.0, None) }
            d += 1.0;
        }
    }
    /// Draws a group stretched about a point, moved, and faded as one.
    pub fn group(&self, about: (f32, f32), stretch: (f32, f32), shift: (f32, f32), opacity: f32, f: impl FnOnce()) {
        if opacity <= 0.004 { return }
        let m = Matrix3x2::scale_around(stretch.0, stretch.1, Vector2 { x: about.0, y: about.1 }) * Matrix3x2::translation(shift.0, shift.1);
        unsafe {
            self.c.SetTransform(&(m * self.base));
            let faded = opacity < 0.996;
            if faded { self.c.PushLayer(&D2D1_LAYER_PARAMETERS1 { contentBounds: EVERYWHERE, maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity, ..Default::default() }, None) }
            f();
            if faded { self.c.PopLayer() }
            self.c.SetTransform(&self.base);
        }
    }
    /// A round vessel filled to `level` (0 to 1) with two waves at `t` seconds.
    pub fn water(&self, x: f32, y: f32, r: f32, level: f32, t: f32, c: Color) {
        if level <= 0.0 { return }
        let top = y + r - (2.0 * r * level.min(1.1)) - 5.0;
        unsafe {
            let Ok(clip) = self.g.factory.CreateEllipseGeometry(&D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: r - 1.5, radiusY: r - 1.5 }) else { return };
            self.c.PushLayer(&D2D1_LAYER_PARAMETERS1 { contentBounds: EVERYWHERE, geometricMask: ManuallyDrop::new(clip.cast().ok()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: 1.0, ..Default::default() }, None);
            for (speed, a) in [(-1.0 / 4.1, 0.42), (1.0 / 2.6, 0.62)] {
                let Ok(p) = self.g.factory.CreatePathGeometry() else { break };
                let Ok(s) = p.Open() else { break };
                s.BeginFigure(Vector2 { x: x - r, y: y + r }, D2D1_FIGURE_BEGIN_FILLED);
                for i in 0..=20 {
                    let k = i as f32 / 20.0;
                    s.AddLine(Vector2 { x: x - r + 2.0 * r * k, y: top + 5.0 + 2.5 * ((k * 2.0 + t * speed * 2.0) * std::f32::consts::TAU).sin() });
                }
                s.AddLine(Vector2 { x: x + r, y: y + r });
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                if s.Close().is_ok() { self.c.FillGeometry(&p, self.brush(c.fade(a)), None) }
            }
            self.c.PopLayer();
        }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, bold: bool, c: Color, a: Align) { self.put(s, r, size, bold, false, c, a) }
    /// Text over several lines, cut with dots at the bottom; starts at the top.
    pub fn wrapped(&self, s: &str, r: Rect, size: f32, c: Color) { if let Some(l) = self.g.paragraph(s, size, r.w, r.h) { unsafe { let rt: &ID2D1RenderTarget = self.c; rt.DrawTextLayout(Vector2 { x: r.x, y: r.y }, &l, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) } } }
    pub fn icon(&self, s: &str, r: Rect, size: f32, c: Color) { self.put(s, r, size, false, true, c, Align::Center) }
    fn put(&self, s: &str, r: Rect, size: f32, bold: bool, icons: bool, c: Color, a: Align) {
        let k: TextKey = (s.to_string(), size.to_bits(), r.w.max(0.0).to_bits(), r.h.max(0.0).to_bits(), bold, icons, a);
        let known = self.g.layouts.borrow().get(&k).cloned();
        unsafe {
            let l = if let Some(l) = known { l } else {
                let t: Vec<u16> = s.encode_utf16().collect();
                let Ok(l) = self.g.dwrite.CreateTextLayout(&t, &self.g.format(size, bold, icons), r.w.max(0.0), r.h.max(0.0)) else { return };
                let _ = l.SetTextAlignment(match a { Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING });
                let mut all = self.g.layouts.borrow_mut();
                if all.len() > 500 { all.clear() }
                all.insert(k, l.clone());
                l
            };
            let rt: &ID2D1RenderTarget = self.c;
            rt.DrawTextLayout(Vector2 { x: r.x, y: r.y }, &l, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }
    /// A held picture of the whole window, stretched about a point.
    pub fn held(&self, b: &ID2D1Bitmap1, size: (f32, f32), about: (f32, f32), stretch: (f32, f32), shift: (f32, f32), opacity: f32) {
        self.group(about, stretch, shift, 1.0, || unsafe { self.c.DrawBitmap(b, Some(&Rect::new(0.0, 0.0, size.0, size.1).d2d()), opacity, D2D1_INTERPOLATION_MODE_LINEAR, None, None) })
    }
    pub fn image(&self, b: &ID2D1Bitmap1, r: Rect, opacity: f32) { unsafe { self.c.DrawBitmap(b, Some(&r.d2d()), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) } }
    /// A picture filling a rounded shape, its longer side cut off evenly.
    pub fn picture(&self, b: &ID2D1Bitmap1, r: Rect, radius: f32) {
        unsafe {
            let s = b.GetSize();
            let k = (r.w / s.width.max(1.0)).max(r.h / s.height.max(1.0));
            let (w, h) = (s.width * k, s.height * k);
            let Ok(clip) = self.g.factory.CreateRoundedRectangleGeometry(&Self::rr(r, radius)) else { return };
            self.c.PushLayer(&D2D1_LAYER_PARAMETERS1 { contentBounds: r.d2d(), geometricMask: ManuallyDrop::new(clip.cast().ok()), maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, maskTransform: Matrix3x2::identity(), opacity: 1.0, ..Default::default() }, None);
            self.image(b, Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h), 1.0);
            self.c.PopLayer();
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Color) { unsafe { self.c.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: r, radiusY: r }, self.brush(c)) } }
    pub fn circle(&self, x: f32, y: f32, r: f32, w: f32, c: Color) { unsafe { self.c.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: r, radiusY: r }, self.brush(c), w, None) } }
    pub fn stroke(&self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) { unsafe { self.c.DrawLine(Vector2 { x: a.0, y: a.1 }, Vector2 { x: b.0, y: b.1 }, self.brush(c), w, &self.g.round) } }
    /// A filled shape with straight sides.
    pub fn poly(&self, p: &[(f32, f32)], c: Color) {
        unsafe {
            let Ok(g) = self.g.factory.CreatePathGeometry() else { return };
            let Ok(s) = g.Open() else { return };
            let v: Vec<Vector2> = p.iter().map(|p| Vector2 { x: p.0, y: p.1 }).collect();
            let Some((first, rest)) = v.split_first() else { return };
            s.BeginFigure(*first, D2D1_FIGURE_BEGIN_FILLED);
            s.AddLines(rest);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            if s.Close().is_ok() { self.c.FillGeometry(&g, self.brush(c), None) }
        }
    }
    /// Part of a ring from one angle to another, in degrees clockwise from the right.
    pub fn sweep(&self, x: f32, y: f32, r: f32, w: f32, from: f32, by: f32, c: Color) {
        if by <= 0.01 { return }
        unsafe {
            let at = |a: f32| { let (s, c) = a.to_radians().sin_cos(); Vector2 { x: x + r * c, y: y + r * s } };
            let Ok(p) = self.g.factory.CreatePathGeometry() else { return };
            let Ok(s) = p.Open() else { return };
            s.BeginFigure(at(from), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT { point: at(from + by), size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if by > 180.0 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            if s.Close().is_ok() { self.c.DrawGeometry(&p, self.brush(c), w, &self.g.round) }
        }
    }
    /// Part of a ring, clockwise from the top. `k` is 0 to 1.
    pub fn arc(&self, x: f32, y: f32, r: f32, w: f32, k: f32, c: Color) {
        if k <= 0.0 { return }
        if k >= 0.999 { return self.circle(x, y, r, w, c) }
        self.sweep(x, y, r, w, -90.0, k * 360.0, c)
    }
    pub fn clipped(&self, r: Rect, f: impl FnOnce()) { unsafe { self.c.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); f(); self.c.PopAxisAlignedClip() } }
}

#[derive(Clone, Copy, Debug)]
pub struct Theme { pub dark: bool, pub ink: Color, pub dim: Color, pub tint: Color, pub sheen: Color, pub rim: Color, pub hover: Color, pub line: Color, pub sheet: Color, pub accent: Color }
impl Theme {
    pub fn dark() -> Self {
        Self { dark: true, ink: Color(255, 255, 255, 1.0), dim: Color(255, 255, 255, 0.74), tint: Color(24, 26, 30, 0.62), sheen: Color(255, 255, 255, 0.15), rim: Color(255, 255, 255, 0.95),
            hover: Color(255, 255, 255, 0.13), line: Color(255, 255, 255, 0.13), sheet: Color(255, 255, 255, 0.06), accent: Color(76, 176, 255, 1.0) }
    }
    pub fn light() -> Self {
        Self { dark: false, ink: Color(13, 15, 18, 1.0), dim: Color(13, 15, 18, 0.76), tint: Color(246, 248, 251, 0.74), sheen: Color(255, 255, 255, 0.25), rim: Color(255, 255, 255, 1.0),
            hover: Color(10, 20, 35, 0.10), line: Color(10, 20, 35, 0.14), sheet: Color(255, 255, 255, 0.46), accent: Color(0, 103, 192, 1.0) }
    }
    /// With transparency switched off in Windows, glass becomes a plain surface.
    pub fn solid(mut self) -> Self { self.tint.3 = 1.0; self }
}

#[cfg(test)]
mod tests {
    #[test]
    fn graphics_can_be_made_again_after_a_reset() {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
        let first = super::Gfx::new().unwrap();
        let second = super::Gfx::new().unwrap();
        assert!(first.alive() && second.alive() && second.measure("Bubble", 13.0, false) > 20.0);
    }
}
