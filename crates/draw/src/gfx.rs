//! The graphics device and the picture in a window. The picture has transparent parts, through which the
//! material of Windows 11 shows.
use crate::painter::{Painter, Shared};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows_numerics::Matrix3x2;

pub struct Gfx {
    pub(crate) factory: ID2D1Factory1,
    d3d: ID3D11Device,
    device: ID2D1Device,
    pub shared: Rc<Shared>,
    pub(crate) brush: RefCell<Option<ID2D1SolidColorBrush>>,
    dc: ID2D1DeviceContext,
    /// Tells devices apart: pictures have to be uploaded again to a new one.
    number: u64,
}

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

/// What paints: the graphics card, or the processor in its place. Loading the driver of a card takes a third of a
/// second, so it can be made on another thread and sent over.
pub struct Card(ID3D11Device);
// Nobody else keeps it, so it is only ever used by one thread at a time, which is all it asks for.
unsafe impl Send for Card {}

impl Card {
    /// `soft`: paint on the processor. Ready at once, but slower with large windows.
    pub fn new(soft: bool) -> Result<Card> {
        unsafe {
            let kinds = if soft { [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] } else { [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] };
            let mut d3d = None;
            let mut last = Error::empty();
            for kind in kinds {
                let flags =
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
                match D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None) {
                    Ok(()) => break,
                    Err(e) => last = e,
                }
            }
            Ok(Card(d3d.ok_or(last)?))
        }
    }
}

impl Gfx {
    pub fn new(soft: bool) -> Result<Rc<Gfx>> {
        Self::with(Card::new(soft)?, None)
    }
    /// The same on another card. Fonts and all measured text are kept.
    pub fn with(card: Card, old: Option<&Gfx>) -> Result<Rc<Gfx>> {
        thread_local!(static NUMBER: Cell<u64> = const { Cell::new(0) });
        unsafe {
            let d3d = card.0;
            let factory: ID2D1Factory1 = match old {
                Some(o) => o.factory.clone(),
                None => D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
            };
            let shared = match old {
                Some(o) => o.shared.clone(),
                None => Rc::new(Shared::new(&factory)?),
            };
            let device = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            NUMBER.set(NUMBER.get() + 1);
            Ok(Rc::new(Gfx { shared, factory, d3d, device, brush: RefCell::new(None), dc, number: NUMBER.get() }))
        }
    }
    pub(crate) fn generation(&self) -> u64 {
        self.number
    }
    fn paint(self: &Rc<Self>, target: &ID2D1Bitmap1, w: u32, h: u32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        unsafe {
            self.dc.SetTarget(target);
            self.dc.BeginDraw();
            let base = Matrix3x2 { M11: scale, M12: 0.0, M21: 0.0, M22: scale, M31: 0.0, M32: 0.0 };
            self.dc.SetTransform(&base);
            self.dc.Clear(None);
            draw(&mut Painter::new(&self.dc, self, base, scale, (w as f32 / scale, h as f32 / scale)));
            let r = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            r
        }
    }
    /// Paint into memory. Pixels are premultiplied BGRA.
    pub fn offscreen(self: &Rc<Self>, w: u32, h: u32, scale: f32, draw: impl FnOnce(&mut Painter)) -> Result<Vec<u8>> {
        unsafe {
            let mut props =
                D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET, ..Default::default() };
            let size = D2D_SIZE_U { width: w, height: h };
            let target = self.dc.CreateBitmap(size, None, 0, &props)?;
            props.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let read = self.dc.CreateBitmap(size, None, 0, &props)?;
            self.paint(&target, w, h, scale, draw)?;
            read.CopyFromBitmap(None, &target, None)?;
            let m = read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                out.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), w as usize * 4));
            }
            read.Unmap()?;
            Ok(out)
        }
    }
    pub fn screen(self: &Rc<Self>, window: isize, w: u32, h: u32) -> Result<Screen> {
        unsafe {
            // It belongs to no card, so the window can have another one later.
            let comp: IDCompositionDevice = DCompositionCreateDevice(None)?;
            let target = comp.CreateTargetForHwnd(HWND(window as _), true)?;
            let visual = comp.CreateVisual()?;
            target.SetRoot(&visual)?;
            let size = (w.max(1), h.max(1));
            Ok(Screen { chain: self.chain(size)?, gfx: self.clone(), size, back: None, fresh: true, comp, visual, _target: target })
        }
    }
    fn chain(&self, (w, h): (u32, u32)) -> Result<IDXGISwapChain1> {
        unsafe {
            let dxgi: IDXGIDevice1 = self.d3d.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            factory.CreateSwapChainForComposition(&self.d3d, &desc, None)
        }
    }
}

/// The picture in one window.
pub struct Screen {
    gfx: Rc<Gfx>,
    chain: IDXGISwapChain1,
    size: (u32, u32),
    back: Option<ID2D1Bitmap1>,
    /// Nothing has been painted on this chain yet, so the window does not show it either.
    fresh: bool,
    comp: IDCompositionDevice,
    visual: IDCompositionVisual,
    _target: IDCompositionTarget,
}

impl Screen {
    /// Go on with another card. The window keeps its picture until the next one is painted.
    pub fn renew(&mut self, gfx: &Rc<Gfx>) -> Result<()> {
        self.chain = gfx.chain(self.size)?;
        self.back = None;
        self.gfx = gfx.clone();
        self.fresh = true;
        Ok(())
    }
    pub fn resize(&mut self, w: u32, h: u32) -> Result<()> {
        let size = (w.max(1), h.max(1));
        if size != self.size {
            self.back = None;
            unsafe { self.chain.ResizeBuffers(0, size.0, size.1, DXGI_FORMAT_UNKNOWN, Default::default())? };
            self.size = size;
        }
        Ok(())
    }
    /// Paint everything and show it. With `wait`, not before the screen is ready for the next picture.
    /// An error means that the device is gone and a new one is needed.
    pub fn paint(&mut self, scale: f32, wait: bool, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        unsafe {
            if self.back.is_none() {
                let surface: IDXGISurface = self.chain.GetBuffer(0)?;
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: FORMAT,
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                };
                self.back = Some(self.gfx.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?);
            }
            self.gfx.paint(self.back.as_ref().unwrap(), self.size.0, self.size.1, scale, draw)?;
            self.chain.Present(wait as u32, Default::default()).ok()?;
            if std::mem::take(&mut self.fresh) {
                self.visual.SetContent(&self.chain)?;
                self.comp.Commit()?;
            }
            Ok(())
        }
    }
    /// Wait until the device has nothing left to do. Only to measure.
    pub fn finish(&self) {
        unsafe {
            let mut q = None;
            let d = &self.gfx.d3d;
            if d.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut q)).is_ok() {
                if let (Some(q), Ok(c)) = (q, d.GetImmediateContext()) {
                    c.End(&q);
                    let mut done = windows::core::BOOL(0);
                    while c.GetData(&q, Some(&mut done as *mut _ as _), 4, 0).is_ok() && !done.as_bool() {
                        std::thread::yield_now();
                    }
                }
            }
        }
    }
    /// Give back what is only kept for speed. For windows nobody looks at.
    pub fn trim(&self) {
        unsafe {
            self.gfx.device.ClearResources(0);
            if let Ok(d) = self.gfx.d3d.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
}
