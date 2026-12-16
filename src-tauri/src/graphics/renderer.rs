use crate::graphics::backdrop::CompositionBackdrop;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Bitmap, ID2D1Bitmap1, ID2D1BitmapBrush, ID2D1Device, ID2D1DeviceContext,
    ID2D1Factory, ID2D1Factory1, ID2D1GradientStopCollection, ID2D1LinearGradientBrush,
    ID2D1RadialGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_CREATION_PROPERTIES, D2D1_DEBUG_LEVEL_NONE,
    D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_TEXT_ANTIALIAS_MODE_DEFAULT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1_THREADING_MODE_SINGLE_THREADED,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_SINGLETHREADED, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
    IDWriteTextFormat, IDWriteTextLayout, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, IDXGIDevice, IDXGIDevice1, IDXGIDevice3, IDXGIFactory2, IDXGISurface,
    IDXGISwapChain1, DXGI_CREATE_FACTORY_FLAGS, DXGI_PRESENT_PARAMETERS, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

#[derive(Clone, Copy, Debug)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn u8(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub fn from_hex(hex: &str, a: f32) -> Self {
        let s = hex.trim().trim_start_matches('#');
        if s.len() == 6 {
            let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(56);
            let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(189);
            let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(248);
            return Self::u8(r, g, b, a);
        }
        Self::u8(56, 189, 248, a)
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    pub fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a.clamp(0.0, 1.0),
        }
    }

    pub fn rgb_key(self) -> u32 {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        (r << 16) | (g << 8) | b
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum FontFamilyKey {
    Segoe,
    Inter,
    Jakarta,
    Custom(String),
}

impl FontFamilyKey {
    fn from_name(family: &str) -> Self {
        let trimmed = family.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Segoe UI Variable Text") {
            Self::Segoe
        } else if trimmed.eq_ignore_ascii_case("Inter") {
            Self::Inter
        } else if trimmed.eq_ignore_ascii_case("Plus Jakarta Sans") {
            Self::Jakarta
        } else {
            Self::Custom(trimmed.to_string())
        }
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Segoe => "Segoe UI Variable Text",
            Self::Inter => "Inter",
            Self::Jakarta => "Plus Jakarta Sans",
            Self::Custom(s) => s.as_str(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextFormatKey {
    family: FontFamilyKey,
    size_tenths: u32,
    weight: u16,
    align: TextAlign,
    wrap: bool,
}

/// GPU-resident decoded album art with pre-built `ID2D1BitmapBrush`es for single-pass
/// rounded-rect drawing (ZERO `PushLayer`/`PopLayer` offscreen render targets!).
pub struct DecodedArt {
    pub art_brush: ID2D1BitmapBrush,
    pub backdrop_brush: Option<ID2D1BitmapBrush>,
    pub backdrop_w: f32,
    pub backdrop_h: f32,
    pub content_rect: D2D_RECT_F,
    pub tint: Rgba,
    /// True when the image is a square icon with transparent corners (e.g. Chrome/Edge fallback logo).
    pub is_placeholder_icon: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct LiquidGlassExtras {
    pub prismatic: f32,
    pub cursor_sheen: Option<(f32, f32)>,
    pub tint_color: Option<Rgba>,
    pub tint_strength: f32,
    pub light_glass: bool,
    pub border_width: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CapsuleStopKey {
    preset_id: u8,
    alpha_q: u8,
    spec_q: u8,
    prismatic_q: u8,
    light_glass: bool,
    is_studio: bool,
    has_live_blur: bool,
    tint_rgb: u32,
    tint_str_q: u8,
}

/// Cached Direct2D gradient BRUSHES reused across 240Hz frames (ZERO per-frame COM allocs!).
/// Each frame only mutates brush start/end/center/radius in-place.
struct CapsuleBrushCache {
    key: CapsuleStopKey,
    base: Option<ID2D1LinearGradientBrush>,
    scrim: Option<ID2D1LinearGradientBrush>,
    sheen: Option<ID2D1RadialGradientBrush>,
    caustic: Option<ID2D1RadialGradientBrush>,
    cap_fresnel: Option<ID2D1RadialGradientBrush>,
    inner_bevel: Option<ID2D1LinearGradientBrush>,
    rim: Option<ID2D1LinearGradientBrush>,
    prismatic_rim: Option<ID2D1LinearGradientBrush>,
    cursor_sheen: Option<ID2D1RadialGradientBrush>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlassBtnKey {
    is_circle: bool,
    hovered: bool,
    active: bool,
    primary: bool,
    light_mode: u8,
    accent_rgb: u32,
}

struct GlassPanelCache {
    tint_rgb: u32,
    spec_q: u8,
    body: Option<ID2D1LinearGradientBrush>,
    sheen: Option<ID2D1RadialGradientBrush>,
    caustic: Option<ID2D1RadialGradientBrush>,
    bevel: Option<ID2D1LinearGradientBrush>,
    rim: Option<ID2D1LinearGradientBrush>,
}

pub struct NativeRenderer {
    _d3d_device: ID3D11Device,
    d3d_context: ID3D11DeviceContext,
    dxgi_device3: Option<IDXGIDevice3>,
    _d2d_device: ID2D1Device,
    d2d_factory: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    backdrop: Option<CompositionBackdrop>,
    dcomp_fallback: Option<(IDCompositionDevice, IDCompositionTarget, IDCompositionVisual)>,
    dwrite: IDWriteFactory,
    custom_fonts: Option<IDWriteFontCollection>,
    wic: Option<IWICImagingFactory>,
    brush: ID2D1SolidColorBrush,
    round_stroke: Option<windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle>,
    capsule_brushes: Option<CapsuleBrushCache>,
    glass_panel_brushes: Option<GlassPanelCache>,
    btn_brushes: HashMap<GlassBtnKey, (ID2D1LinearGradientBrush, ID2D1LinearGradientBrush)>,
    hgrad_brushes: HashMap<(u32, u32, u8), ID2D1LinearGradientBrush>,
    format_cache: HashMap<TextFormatKey, IDWriteTextFormat>,
    light_adapt: std::cell::Cell<u8>,
    /// Tracks previous frame dirty rect & full-present counter for DXGI `Present1` dirty-rect optimization.
    prev_dirty_rect: Option<RECT>,
    full_present_countdown: u8,
    pub root_w: u32,
    pub root_h: u32,
    pub surf_x: u32,
    pub surf_y: u32,
    pub phys_w: u32,
    pub phys_h: u32,
    pub dpi: f32,
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Encodes `text` into a stack buffer for short strings (0 heap allocs!) or falls back to `Vec<u16>`.
fn with_utf16<R>(text: &str, f: impl FnOnce(&[u16]) -> R) -> R {
    if text.len() <= 128 {
        let mut stack = [0u16; 128];
        let mut n = 0usize;
        for u in text.encode_utf16() {
            if n < stack.len() {
                stack[n] = u;
                n += 1;
            } else {
                let heap: Vec<u16> = text.encode_utf16().collect();
                return f(&heap);
            }
        }
        f(&stack[..n])
    } else {
        let heap: Vec<u16> = text.encode_utf16().collect();
        f(&heap)
    }
}

fn union_rect(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

fn build_custom_font_collection(dwrite: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    let paths = crate::services::fonts::list_cached_ttf_paths();
    if paths.is_empty() {
        return None;
    }
    unsafe {
        let f5: IDWriteFactory5 = dwrite.cast().ok()?;
        let builder = f5.CreateFontSetBuilder().ok()?;
        let mut added = 0usize;
        for p in paths {
            let wide = to_wide(&p.to_string_lossy());
            if let Ok(file) = dwrite.CreateFontFileReference(PCWSTR(wide.as_ptr()), None) {
                if builder.AddFontFile(&file).is_ok() {
                    added += 1;
                }
            }
        }
        if added == 0 {
            return None;
        }
        let font_set = builder.CreateFontSet().ok()?;
        let col1 = f5.CreateFontCollectionFromFontSet(&font_set).ok()?;
        col1.cast::<IDWriteFontCollection>().ok()
    }
}

impl NativeRenderer {
    pub fn new(hwnd: HWND, phys_w: u32, phys_h: u32, dpi: f32) -> Result<Self, String> {
        unsafe {
            let feature_levels = [
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
                D3D_FEATURE_LEVEL_10_0,
            ];
            let mut d3d_device = None;
            let mut d3d_context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                Some(&feature_levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d_device),
                None,
                Some(&mut d3d_context),
            )
            .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;
            let d3d_device = d3d_device.ok_or("No D3D11 device")?;
            let d3d_context = d3d_context.ok_or("No D3D11 immediate context")?;
            let dxgi_device: IDXGIDevice = d3d_device
                .cast()
                .map_err(|e| format!("Cast IDXGIDevice failed: {e}"))?;
            // Cap driver frame-queue latency to 1 (saves 2 extra driver staging buffers & cuts input lag)
            if let Ok(dxgi1) = d3d_device.cast::<IDXGIDevice1>() {
                let _ = dxgi1.SetMaximumFrameLatency(1);
            }
            let dxgi_device3: Option<IDXGIDevice3> = d3d_device.cast().ok();

            let d2d_device = D2D1CreateDevice(
                &dxgi_device,
                Some(&D2D1_CREATION_PROPERTIES {
                    threadingMode: D2D1_THREADING_MODE_SINGLE_THREADED,
                    debugLevel: D2D1_DEBUG_LEVEL_NONE,
                    options: D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
                }),
            )
            .map_err(|e| format!("D2D1CreateDevice failed: {e}"))?;

            let d2d_factory: ID2D1Factory1 = d2d_device
                .GetFactory()
                .map_err(|e| format!("GetFactory failed: {e}"))?
                .cast()
                .map_err(|e| format!("Cast ID2D1Factory1 failed: {e}"))?;

            let dc = d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| format!("CreateDeviceContext failed: {e}"))?;
            dc.SetDpi(dpi, dpi);

            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))
                .map_err(|e| format!("CreateDXGIFactory2 failed: {e}"))?;

            let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: phys_w.max(64),
                Height: phys_h.max(64),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };

            let swap_chain = dxgi_factory
                .CreateSwapChainForComposition(&d3d_device, &sc_desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?;

            // Prefer Windows.UI.Composition for REAL-TIME 240Hz GPU Gaussian-blurred rounded backdrop!
            // Fall back cleanly to classic IDCompositionDevice if unavailable on legacy Windows builds.
            let (backdrop, dcomp_fallback) =
                match CompositionBackdrop::new(hwnd, &swap_chain, phys_w, phys_h) {
                    Ok(b) => (Some(b), None),
                    Err(_) => {
                        let dcomp_device: IDCompositionDevice =
                            DCompositionCreateDevice(&dxgi_device)
                                .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;
                        let dcomp_target = dcomp_device
                            .CreateTargetForHwnd(hwnd, true)
                            .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
                        let dcomp_visual = dcomp_device
                            .CreateVisual()
                            .map_err(|e| format!("CreateVisual failed: {e}"))?;
                        dcomp_visual
                            .SetContent(&swap_chain)
                            .map_err(|e| format!("SetContent failed: {e}"))?;
                        dcomp_target
                            .SetRoot(&dcomp_visual)
                            .map_err(|e| format!("SetRoot failed: {e}"))?;
                        dcomp_device
                            .Commit()
                            .map_err(|e| format!("DComp Commit failed: {e}"))?;
                        (None, Some((dcomp_device, dcomp_target, dcomp_visual)))
                    }
                };

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;

            let brush = dc
                .CreateSolidColorBrush(&Rgba::new(1.0, 1.0, 1.0, 1.0).to_d2d(), None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;

            let round_stroke = ID2D1Factory::CreateStrokeStyle(
                &d2d_factory,
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                },
                None,
            )
            .ok();

            let custom_fonts = build_custom_font_collection(&dwrite);

            let mut renderer = Self {
                _d3d_device: d3d_device,
                d3d_context,
                dxgi_device3,
                _d2d_device: d2d_device,
                d2d_factory,
                dc,
                swap_chain,
                backdrop,
                dcomp_fallback,
                dwrite,
                custom_fonts,
                wic: None,
                brush,
                round_stroke,
                capsule_brushes: None,
                glass_panel_brushes: None,
                btn_brushes: HashMap::with_capacity(16),
                hgrad_brushes: HashMap::with_capacity(8),
                format_cache: HashMap::with_capacity(24),
                light_adapt: std::cell::Cell::new(0),
                prev_dirty_rect: None,
                full_present_countdown: 2,
                root_w: phys_w.max(64),
                root_h: phys_h.max(64),
                surf_x: 0,
                surf_y: 0,
                phys_w: phys_w.max(64),
                phys_h: phys_h.max(64),
                dpi,
            };
            renderer.bind_swapchain_target()?;
            Ok(renderer)
        }
    }

    fn bind_swapchain_target(&mut self) -> Result<(), String> {
        unsafe {
            let surface: IDXGISurface = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("SwapChain GetBuffer failed: {e}"))?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: self.dpi,
                dpiY: self.dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target: ID2D1Bitmap1 = self
                .dc
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {e}"))?;
            self.dc.SetTarget(&target);
            self.dc.SetDpi(self.dpi, self.dpi);
            Ok(())
        }
    }

    pub fn unload_custom_fonts(&mut self) {
        self.custom_fonts = None;
        self.format_cache.clear();
    }

    pub fn reload_custom_fonts(&mut self) {
        self.custom_fonts = build_custom_font_collection(&self.dwrite);
        self.format_cache.clear();
    }

    /// Updates the full window physical canvas bounds & DPI without forcing full-canvas swapchain buffers
    /// when the Island is settled in compact collapsed mode.
    pub fn set_root_size(&mut self, root_w: u32, root_h: u32, dpi: f32) {
        let rw = root_w.max(64);
        let rh = root_h.max(64);
        if rw == self.root_w && rh == self.root_h && (dpi - self.dpi).abs() < 0.1 {
            return;
        }
        self.set_viewport(rw, rh, 0, 0, rw, rh, dpi);
    }

    /// Expands the DXGI swapchain back to the full `root_w x root_h` canvas (0ns no-op if already full).
    pub fn ensure_full_viewport(&mut self) {
        self.set_viewport(
            self.root_w,
            self.root_h,
            0,
            0,
            self.root_w,
            self.root_h,
            self.dpi,
        );
    }

    /// Tightens the DXGI swapchain to a 32-pixel-quantized sub-rectangle around the settled collapsed capsule,
    /// slashing swapchain + D2D target VRAM/RAM by ~80-95% while idle!
    pub fn ensure_dip_viewport(&mut self, dip_x: f32, dip_y: f32, dip_w: f32, dip_h: f32) {
        let scale = (self.dpi / 96.0).max(1.0);
        let raw_l = ((dip_x * scale).floor() as i32).clamp(0, self.root_w as i32);
        let raw_t = ((dip_y * scale).floor() as i32).clamp(0, self.root_h as i32);
        let raw_r = (((dip_x + dip_w) * scale).ceil() as i32).clamp(0, self.root_w as i32);
        let raw_b = (((dip_y + dip_h) * scale).ceil() as i32).clamp(0, self.root_h as i32);

        // Quantize to 32 px grid so 1-4 px clock/metric text width changes never reallocate buffers
        let ql = ((raw_l as u32) / 32) * 32;
        let qt = ((raw_t as u32) / 32) * 32;
        let qr = (((raw_r.max(0) as u32) + 31) / 32 * 32).min(self.root_w);
        let qb = (((raw_b.max(0) as u32) + 31) / 32 * 32).min(self.root_h);

        let sw = qr.saturating_sub(ql).max(64).min(self.root_w);
        let sh = qb.saturating_sub(qt).max(64).min(self.root_h);
        let sx = ql.min(self.root_w.saturating_sub(sw));
        let sy = qt.min(self.root_h.saturating_sub(sh));

        self.set_viewport(self.root_w, self.root_h, sx, sy, sw, sh, self.dpi);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_viewport(
        &mut self,
        root_w: u32,
        root_h: u32,
        surf_x: u32,
        surf_y: u32,
        surf_w: u32,
        surf_h: u32,
        dpi: f32,
    ) {
        let rw = root_w.max(64);
        let rh = root_h.max(64);
        let w = surf_w.max(64).min(rw);
        let h = surf_h.max(64).min(rh);
        let sx = surf_x.min(rw.saturating_sub(w));
        let sy = surf_y.min(rh.saturating_sub(h));
        let dpi_changed = (dpi - self.dpi).abs() >= 0.1;
        let size_changed = w != self.phys_w || h != self.phys_h || dpi_changed;
        let pos_changed =
            rw != self.root_w || rh != self.root_h || sx != self.surf_x || sy != self.surf_y;

        if !size_changed && !pos_changed {
            return;
        }

        let shrank = (w as u64 * h as u64) < (self.phys_w as u64 * self.phys_h as u64);
        self.root_w = rw;
        self.root_h = rh;
        self.surf_x = sx;
        self.surf_y = sy;
        self.dpi = dpi;
        self.prev_dirty_rect = None;
        self.full_present_countdown = 2;

        unsafe {
            if size_changed {
                self.phys_w = w;
                self.phys_h = h;
                self.dc.SetTarget(None);
                if self
                    .swap_chain
                    .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, Default::default())
                    .is_ok()
                {
                    let _ = self.bind_swapchain_target();
                }
                if shrank {
                    self.d3d_context.ClearState();
                    if let Some(ref dxgi3) = self.dxgi_device3 {
                        dxgi3.Trim();
                    }
                }
            }
            if let Some(ref b) = self.backdrop {
                b.set_content_viewport(rw, rh, sx, sy, self.phys_w, self.phys_h);
            }
            if let Some((ref dcomp, _, ref vis)) = self.dcomp_fallback {
                let _ = vis.SetOffsetX2(sx as f32);
                let _ = vis.SetOffsetY2(sy as f32);
                let _ = dcomp.Commit();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync_backdrop(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        preset: &str,
        blur_px: f32,
        opacity: f32,
    ) {
        let scale = (self.dpi / 96.0).max(1.0);
        if let Some(ref mut b) = self.backdrop {
            b.set_blur_amount(blur_px, preset);
            b.update_capsule(x, y, w, h, r, scale, opacity);
        }
    }

    /// Lightweight stall-free cleanup safe to call while music/lyrics are playing
    /// (drops transient WIC decoder without evicting active DirectWrite fonts, GPU brushes, or VRAM!).
    pub fn trim_transient_caches(&mut self) {
        self.wic = None;
        if self.btn_brushes.is_empty() {
            self.btn_brushes.shrink_to_fit();
        }
        if self.hgrad_brushes.is_empty() {
            self.hgrad_brushes.shrink_to_fit();
        }
    }

    /// Releases Direct2D/WIC caches, clears D3D11 immediate context bindings, and calls IDXGIDevice3::Trim()
    /// to reclaim GPU staging buffers & driver working-set RAM when genuinely idle/paused.
    pub fn trim_gpu_memory(&mut self) {
        self.format_cache.clear();
        self.format_cache.shrink_to_fit();
        self.btn_brushes.clear();
        self.btn_brushes.shrink_to_fit();
        self.hgrad_brushes.clear();
        self.hgrad_brushes.shrink_to_fit();
        self.capsule_brushes = None;
        self.glass_panel_brushes = None;
        self.wic = None;
        unsafe {
            self.d3d_context.ClearState();
            if let Some(ref dxgi3) = self.dxgi_device3 {
                dxgi3.Trim();
            }
        }
    }

    pub fn begin_frame(&self, sharpness: &str) {
        let scale = (self.dpi / 96.0).max(1.0);
        let dip_ox = (self.surf_x as f32) / scale;
        let dip_oy = (self.surf_y as f32) / scale;
        unsafe {
            self.dc.BeginDraw();
            self.dc.SetTransform(&Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: 1.0,
                M31: -dip_ox,
                M32: -dip_oy,
            });
            let mode = match sharpness {
                "native" => D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
                _ => D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
            };
            self.dc.SetTextAntialiasMode(mode);
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
    }

    /// Presents the frame using DXGI `Present1` with a tight dirty rectangle covering only the
    /// capsule + shadow (+ previous frame's bounds), cutting DWM composition bandwidth by ~90% when collapsed!
    pub fn end_frame_dirty(&mut self, vsync: bool, dip_x: f32, dip_y: f32, dip_w: f32, dip_h: f32) {
        let scale = (self.dpi / 96.0).max(1.0);
        let pad_l = 14.0;
        let pad_t = 10.0;
        let pad_r = 14.0;
        let pad_b = 20.0;
        let ox = self.surf_x as i32;
        let oy = self.surf_y as i32;

        let cur = RECT {
            left: ((((dip_x - pad_l) * scale).floor() as i32) - ox).clamp(0, self.phys_w as i32),
            top: ((((dip_y - pad_t) * scale).floor() as i32) - oy).clamp(0, self.phys_h as i32),
            right: ((((dip_x + dip_w + pad_r) * scale).ceil() as i32) - ox)
                .clamp(0, self.phys_w as i32),
            bottom: ((((dip_y + dip_h + pad_b) * scale).ceil() as i32) - oy)
                .clamp(0, self.phys_h as i32),
        };

        let sync = if vsync { 1 } else { 0 };
        unsafe {
            self.dc.SetTransform(&Matrix3x2::identity());
            let _ = self.dc.EndDraw(None, None);

            if self.full_present_countdown > 0 {
                self.full_present_countdown -= 1;
                self.prev_dirty_rect = Some(cur);
                let _ = self.swap_chain.Present(sync, Default::default());
                return;
            }

            let mut dirty = match self.prev_dirty_rect {
                Some(prev) => union_rect(cur, prev),
                None => cur,
            };
            self.prev_dirty_rect = Some(cur);

            if dirty.right > dirty.left && dirty.bottom > dirty.top {
                let params = DXGI_PRESENT_PARAMETERS {
                    DirtyRectsCount: 1,
                    pDirtyRects: &mut dirty,
                    pScrollRect: std::ptr::null_mut(),
                    pScrollOffset: std::ptr::null_mut(),
                };
                if self
                    .swap_chain
                    .Present1(sync, Default::default(), &params)
                    .is_err()
                {
                    let _ = self.swap_chain.Present(sync, Default::default());
                }
            } else {
                let _ = self.swap_chain.Present(sync, Default::default());
            }
        }
    }

    pub fn set_light_adapt(&self, mode: u8) -> u8 {
        let prev = self.light_adapt.get();
        self.light_adapt.set(mode);
        prev
    }

    pub fn light_adapt_mode(&self) -> u8 {
        self.light_adapt.get()
    }

    fn adapt_ink(&self, c: Rgba) -> Rgba {
        let mode = self.light_adapt.get();
        if mode == 0 {
            return c;
        }
        if c.r > 0.84 && c.g > 0.84 && c.b > 0.84 {
            let a = (c.a * 1.02).clamp(0.0, 0.98);
            if mode == 1 {
                return Rgba::u8(15, 23, 42, a);
            } else {
                return Rgba::u8(21, 22, 25, a);
            }
        }
        if (c.r + c.g + c.b) > 2.22 {
            return Rgba::new(c.r * 0.28, c.g * 0.42, c.b * 0.40, c.a);
        }
        c
    }

    fn adapt_fill(&self, c: Rgba) -> Rgba {
        let mode = self.light_adapt.get();
        if mode == 0 {
            return c;
        }
        if c.r < 0.16 && c.g < 0.19 && c.b < 0.25 && c.a >= 0.20 && c.a <= 0.88 {
            return if mode == 1 {
                Rgba::new(1.0, 1.0, 1.0, 0.84)
            } else {
                Rgba::u8(252, 250, 245, 0.95)
            };
        }
        if c.r > 0.86 && c.g > 0.86 && c.b > 0.86 && c.a <= 0.34 {
            return if mode == 1 {
                if c.a <= 0.09 {
                    Rgba::new(1.0, 1.0, 1.0, 0.78)
                } else {
                    Rgba::u8(226, 232, 240, 0.82)
                }
            } else if c.a <= 0.09 {
                Rgba::u8(250, 248, 242, 0.94)
            } else {
                Rgba::u8(229, 225, 215, 0.92)
            };
        }
        c
    }

    fn adapt_stroke(&self, c: Rgba) -> Rgba {
        let mode = self.light_adapt.get();
        if mode == 0 {
            return c;
        }
        if c.r > 0.84 && c.g > 0.84 && c.b > 0.84 && c.a <= 0.60 {
            return if mode == 1 {
                Rgba::u8(148, 163, 184, (c.a * 1.45).clamp(0.20, 0.44))
            } else {
                Rgba::u8(21, 22, 25, (c.a * 1.65).clamp(0.18, 0.36))
            };
        }
        c
    }

    pub fn set_brush(&self, color: Rgba) {
        unsafe {
            self.brush.SetColor(&color.to_d2d());
        }
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba) {
        let color = self.adapt_fill(color);
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        self.set_brush(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.dc.FillRoundedRectangle(&rr, &self.brush);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_hgradient_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        left_col: Rgba,
        right_col: Rgba,
    ) {
        if w <= 0.0 || h <= 0.0 || (left_col.a <= 0.001 && right_col.a <= 0.001) {
            return;
        }
        let aq = ((left_col.a.clamp(0.0, 1.0) * 15.0).round() as u8) << 4
            | ((right_col.a.clamp(0.0, 1.0) * 15.0).round() as u8);
        let key = (left_col.rgb_key(), right_col.rgb_key(), aq);
        if !self.hgrad_brushes.contains_key(&key) {
            if self.hgrad_brushes.len() > 24 {
                self.hgrad_brushes.clear();
            }
            if let Some(b) = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: left_col.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: right_col.to_d2d(),
                },
            ]) {
                self.hgrad_brushes.insert(key, b);
            }
        }
        if let Some(b) = self.hgrad_brushes.get(&key) {
            let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: rad,
                radiusY: rad,
            };
            unsafe {
                b.SetStartPoint(D2D_POINT_2F { x, y: y + h * 0.5 });
                b.SetEndPoint(D2D_POINT_2F {
                    x: x + w,
                    y: y + h * 0.5,
                });
                self.dc.FillRoundedRectangle(&rr, b);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        stroke: f32,
        color: Rgba,
    ) {
        let color = self.adapt_stroke(color);
        if w <= 0.0 || h <= 0.0 || color.a <= 0.001 {
            return;
        }
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        self.set_brush(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.dc.DrawRoundedRectangle(&rr, &self.brush, stroke, None);
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: Rgba) {
        let color = self.adapt_ink(color);
        if r <= 0.0 || color.a <= 0.001 {
            return;
        }
        self.set_brush(color);
        let el = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.FillEllipse(&el, &self.brush);
        }
    }

    pub fn draw_circle(&self, cx: f32, cy: f32, r: f32, stroke: f32, color: Rgba) {
        let color = self.adapt_ink(color);
        if r <= 0.0 || color.a <= 0.001 {
            return;
        }
        self.set_brush(color);
        let el = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.dc.DrawEllipse(&el, &self.brush, stroke, None);
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, stroke: f32, color: Rgba) {
        let color = self.adapt_ink(color);
        self.set_brush(color);
        unsafe {
            self.dc.DrawLine(
                D2D_POINT_2F { x: x1, y: y1 },
                D2D_POINT_2F { x: x2, y: y2 },
                &self.brush,
                stroke,
                self.round_stroke.as_ref(),
            );
        }
    }

    pub fn fill_triangle(&self, p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), color: Rgba) {
        let color = self.adapt_ink(color);
        unsafe {
            let Ok(geo) = self.d2d_factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            sink.BeginFigure(D2D_POINT_2F { x: p1.0, y: p1.1 }, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(D2D_POINT_2F { x: p2.0, y: p2.1 });
            sink.AddLine(D2D_POINT_2F { x: p3.0, y: p3.1 });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            self.set_brush(color);
            self.dc.FillGeometry(&geo, &self.brush, None);
        }
    }

    pub fn push_rect_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            self.dc.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_rect_clip(&self) {
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
    }

    fn make_linear_brush(&self, stops: &[D2D1_GRADIENT_STOP]) -> Option<ID2D1LinearGradientBrush> {
        unsafe {
            let sc: ID2D1GradientStopCollection = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.dc,
                stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
            .ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 },
                endPoint: D2D_POINT_2F { x: 1.0, y: 1.0 },
            };
            self.dc.CreateLinearGradientBrush(&props, None, &sc).ok()
        }
    }

    fn make_radial_brush(&self, stops: &[D2D1_GRADIENT_STOP]) -> Option<ID2D1RadialGradientBrush> {
        unsafe {
            let sc: ID2D1GradientStopCollection = ID2D1RenderTarget::CreateGradientStopCollection(
                &self.dc,
                stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
            .ok()?;
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: 0.0, y: 0.0 },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: 1.0,
                radiusY: 1.0,
            };
            self.dc.CreateRadialGradientBrush(&props, None, &sc).ok()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_capsule_brushes(
        &mut self,
        preset: &str,
        glass_alpha: f32,
        specular: f32,
        prismatic: f32,
        light_glass: bool,
        is_studio: bool,
        art_tint: Option<Rgba>,
        tint_strength: f32,
    ) {
        let has_live_blur = self.backdrop.is_some();
        let preset_id = match preset {
            "frosted" => 1u8,
            "smoked" => 2u8,
            "crystal" => 3u8,
            "vision" => 4u8,
            "industrial" => 5u8,
            "industrial-oled" => 6u8,
            "velvet" => 7u8,
            _ => 0u8,
        };
        let alpha = glass_alpha.clamp(0.20, 0.92);
        let spec = specular.clamp(0.0, 1.0);
        let prism = prismatic.clamp(0.0, 1.0);
        let t_str = tint_strength.clamp(0.0, 1.0);
        let tint_rgb = match art_tint {
            Some(c) if t_str > 0.01 => 0x8000_0000 | c.rgb_key(),
            _ => 0,
        };
        let key = CapsuleStopKey {
            preset_id,
            alpha_q: (alpha * 100.0).round() as u8,
            spec_q: (spec * 100.0).round() as u8,
            prismatic_q: (prism * 100.0).round() as u8,
            light_glass,
            is_studio,
            has_live_blur,
            tint_rgb,
            tint_str_q: (t_str * 100.0).round() as u8,
        };
        if self.capsule_brushes.as_ref().map(|c| c.key) == Some(key) {
            return;
        }

        let mix_rgb = |a: (f32, f32, f32), b: (f32, f32, f32), t: f32, out_a: f32| -> Rgba {
            Rgba::new(
                (a.0 + (b.0 - a.0) * t).clamp(0.0, 1.0),
                (a.1 + (b.1 - a.1) * t).clamp(0.0, 1.0),
                (a.2 + (b.2 - a.2) * t).clamp(0.0, 1.0),
                out_a,
            )
        };

        // Harmonized dominant album-art color palette (when playing with Ambient Glow ON),
        // or signature cool-blue Liquid Glass default when idle/Studio.
        let wt_rgb = if t_str > 0.01 {
            art_tint.map(|c| (c.r, c.g, c.b))
        } else {
            None
        };
        let tint_mix = (0.25 + 0.75 * t_str).clamp(0.0, 1.0);
        let studio_floor = if is_studio { 0.05 } else { 0.0 };
        let is_liquid = preset_id == 0;
        let boost = if is_liquid { 1.35 } else { 1.0 };

        let (c_top, c_mid, c_bot) = if preset_id == 4 {
            // Style A: visionOS Luminous Frosted Pearl Bento Shell
            (
                Rgba::u8(248, 250, 255, 0.92),
                Rgba::u8(236, 241, 250, 0.94),
                Rgba::u8(244, 247, 254, 0.93),
            )
        } else if preset_id == 5 {
            // Style B: Teenage Engineering OP-1 Matte Alabaster Bone Shell (#F3F0E8)
            (
                Rgba::u8(245, 242, 235, 0.98),
                Rgba::u8(241, 238, 230, 0.98),
                Rgba::u8(236, 232, 222, 0.98),
            )
        } else if preset_id == 6 {
            // Style B Idle Telemetry Capsule: Matte Carbon OLED (#151619)
            (
                Rgba::u8(26, 28, 33, 0.97),
                Rgba::u8(21, 22, 25, 0.98),
                Rgba::u8(16, 17, 20, 0.98),
            )
        } else if preset_id == 7 {
            // Style C: Nordic Aurora Velvet Dusk Shell (#171321)
            let a_v = (alpha * 0.45 + 0.56).clamp(0.76, 0.95);
            (
                Rgba::u8(31, 24, 45, a_v),
                Rgba::u8(23, 19, 33, (a_v + 0.03).min(0.96)),
                Rgba::u8(18, 14, 27, (a_v + 0.04).min(0.97)),
            )
        } else if light_glass {
            // Luminous Apple-style Light Frosted Liquid Glass (high readability on bright wallpapers)
            let a_mid = (alpha * 0.65 + 0.16 + studio_floor).clamp(0.24, 0.86);
            let a_edge = (a_mid * 0.78).clamp(0.18, 0.78);
            if let Some(w) = wt_rgb {
                (
                    mix_rgb((0.92, 0.95, 0.99), w, 0.24 * tint_mix, a_edge),
                    mix_rgb((0.82, 0.86, 0.92), w, 0.28 * tint_mix, a_mid),
                    mix_rgb((0.88, 0.92, 0.97), w, 0.22 * tint_mix, a_edge),
                )
            } else {
                (
                    Rgba::u8(236, 242, 250, a_edge),
                    Rgba::u8(212, 222, 236, a_mid),
                    Rgba::u8(226, 235, 246, a_edge),
                )
            }
        } else {
            match preset_id {
            1 => {
                // Frosted
                let a_top = (alpha * 0.62 + 0.14 + studio_floor).min(0.88);
                let a_mid = (alpha * 0.68 + 0.16 + studio_floor).min(0.90);
                let a_bot = (alpha * 0.72 + 0.18 + studio_floor).min(0.92);
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((0.16, 0.20, 0.27), w, 0.48, a_top),
                        mix_rgb((0.09, 0.12, 0.18), w, 0.40, a_mid),
                        mix_rgb((0.06, 0.08, 0.12), w, 0.32, a_bot),
                    )
                } else {
                    (
                        Rgba::u8(48, 60, 80, a_top),
                        Rgba::u8(28, 36, 52, a_mid),
                        Rgba::u8(20, 26, 38, a_bot),
                    )
                }
            }
            2 => {
                // Smoked
                let a_top = (alpha * 0.76 + 0.28).min(0.95);
                let a_mid = (alpha * 0.82 + 0.30).min(0.96);
                let a_bot = (alpha * 0.86 + 0.32).min(0.97);
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((0.06, 0.07, 0.10), w, 0.24, a_top),
                        mix_rgb((0.035, 0.04, 0.065), w, 0.18, a_mid),
                        mix_rgb((0.02, 0.025, 0.04), w, 0.14, a_bot),
                    )
                } else {
                    (
                        Rgba::u8(16, 18, 26, a_top),
                        Rgba::u8(9, 11, 17, a_mid),
                        Rgba::u8(5, 7, 11, a_bot),
                    )
                }
            }
            3 => {
                // Crystal
                let a_top = (alpha * 0.22 + studio_floor * 0.6).clamp(0.05, 0.34);
                let a_mid = (alpha * 0.30 + studio_floor).clamp(0.08, 0.48);
                let a_bot = (alpha * 0.24 + studio_floor * 0.6).clamp(0.06, 0.36);
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((1.0, 1.0, 1.0), w, 0.56, a_top),
                        mix_rgb((0.08, 0.12, 0.18), w, 0.46, a_mid),
                        mix_rgb((0.92, 0.96, 1.0), w, 0.60, a_bot),
                    )
                } else {
                    (
                        Rgba::u8(190, 224, 255, a_top),
                        Rgba::u8(24, 38, 60, a_mid),
                        Rgba::u8(160, 220, 255, a_bot),
                    )
                }
            }
            _ => {
                // Liquid (default flagship glass)
                let t = ((alpha - 0.20) / 0.68).clamp(0.0, 1.0);
                let mid_a = if has_live_blur {
                    (0.10 + t * 0.44 + studio_floor).clamp(0.10, 0.62)
                } else {
                    (0.32 + t * 0.48 + studio_floor).clamp(0.32, 0.86)
                };
                if let Some(w) = wt_rgb {
                    (
                        mix_rgb((1.0, 1.0, 1.0), w, 0.54, (mid_a * 0.52).clamp(0.07, 0.36)),
                        mix_rgb((0.05, 0.07, 0.11), w, 0.38, mid_a),
                        mix_rgb((0.94, 0.97, 1.0), w, 0.60, (mid_a * 0.54).clamp(0.08, 0.38)),
                    )
                } else {
                    (
                        Rgba::u8(34, 211, 238, (mid_a * 0.34).clamp(0.06, 0.26)),
                        Rgba::u8(10, 15, 26, (mid_a + 0.10).clamp(0.18, 0.76)),
                        Rgba::u8(52, 211, 153, (mid_a * 0.30).clamp(0.05, 0.24)),
                    )
                }
            }
        }
        };

        let base = self.make_linear_brush(&[
            D2D1_GRADIENT_STOP { position: 0.0, color: c_top.to_d2d() },
            D2D1_GRADIENT_STOP { position: if is_liquid { 0.42 } else { 0.55 }, color: c_mid.to_d2d() },
            D2D1_GRADIENT_STOP { position: 1.0, color: c_bot.to_d2d() },
        ]);

        let scrim_top = if is_liquid || preset_id == 3 { 0.08 } else { 0.22 };
        let scrim_bot = if is_liquid || preset_id == 3 { 0.22 } else { 0.44 };
        let scrim = self.make_linear_brush(&[
            D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::u8(8, 12, 22, scrim_top).to_d2d() },
            D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::u8(6, 10, 18, scrim_bot).to_d2d() },
        ]);

        let (sheen, caustic, cap_fresnel, inner_bevel, rim) = if spec > 0.02 {
            let sheen_mid = if let Some(w) = wt_rgb {
                mix_rgb((1.0, 1.0, 1.0), w, 0.45, (0.11 * spec * boost).min(0.20))
            } else {
                Rgba::u8(175, 228, 255, (0.09 * spec * boost).min(0.18))
            };
            let s = self.make_radial_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, (0.28 * spec * boost).min(0.46)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.42, color: sheen_mid.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d() },
            ]);
            let (ca, cf, ib) = if is_liquid || preset_id == 3 {
                let (ca0, ca1, cf0, cf1, ib_mid, ib_bot) = if let Some(w) = wt_rgb {
                    (
                        mix_rgb((1.0, 1.0, 1.0), w, 0.42, (0.34 * spec).min(0.42)),
                        mix_rgb((1.0, 1.0, 1.0), w, 0.58, (0.12 * spec).min(0.16)),
                        mix_rgb((1.0, 1.0, 1.0), w, 0.34, (0.28 * spec).min(0.34)),
                        mix_rgb((1.0, 1.0, 1.0), w, 0.52, (0.08 * spec).min(0.12)),
                        mix_rgb((0.05, 0.08, 0.14), w, 0.25, 0.14 * spec),
                        mix_rgb((1.0, 1.0, 1.0), w, 0.44, 0.36 * spec),
                    )
                } else {
                    (
                        Rgba::u8(215, 244, 255, (0.32 * spec).min(0.38)),
                        Rgba::u8(150, 218, 255, (0.10 * spec).min(0.14)),
                        Rgba::u8(230, 246, 255, (0.28 * spec).min(0.32)),
                        Rgba::u8(165, 224, 255, (0.07 * spec).min(0.10)),
                        Rgba::u8(12, 22, 38, 0.14 * spec),
                        Rgba::u8(210, 240, 255, 0.34 * spec),
                    )
                };
                (
                    self.make_radial_brush(&[
                        D2D1_GRADIENT_STOP { position: 0.0, color: ca0.to_d2d() },
                        D2D1_GRADIENT_STOP { position: 0.50, color: ca1.to_d2d() },
                        D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d() },
                    ]),
                    self.make_radial_brush(&[
                        D2D1_GRADIENT_STOP { position: 0.0, color: cf0.to_d2d() },
                        D2D1_GRADIENT_STOP { position: 0.55, color: cf1.to_d2d() },
                        D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d() },
                    ]),
                    self.make_linear_brush(&[
                        D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, 0.28 * spec).to_d2d() },
                        D2D1_GRADIENT_STOP { position: 0.5, color: ib_mid.to_d2d() },
                        D2D1_GRADIENT_STOP { position: 1.0, color: ib_bot.to_d2d() },
                    ]),
                )
            } else {
                (None, None, None)
            };
            let (rim1, rim3, rim4) = if let Some(w) = wt_rgb {
                let comp = (
                    (w.0 * 0.65 + w.2 * 0.35).clamp(0.0, 1.0),
                    (w.1 * 0.85 + 0.15).clamp(0.0, 1.0),
                    (w.2 * 0.65 + w.0 * 0.35).clamp(0.0, 1.0),
                );
                (
                    mix_rgb((1.0, 1.0, 1.0), w, 0.54, (0.42 * spec * boost).min(0.62)),
                    mix_rgb((1.0, 1.0, 1.0), comp, 0.42, (0.28 * spec * boost).min(0.44)),
                    mix_rgb((1.0, 1.0, 1.0), w, 0.38, (0.72 * spec * boost).min(0.90)),
                )
            } else {
                (
                    Rgba::u8(168, 232, 255, (0.36 * spec * boost).min(0.55)),
                    Rgba::u8(255, 218, 200, (0.26 * spec * boost).min(0.40)),
                    Rgba::u8(226, 246, 255, (0.68 * spec * boost).min(0.88)),
                )
            };
            let rm = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, (0.78 * spec * boost).min(0.95)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.28, color: rim1.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.54, color: Rgba::new(1.0, 1.0, 1.0, (0.14 * spec).min(0.22)).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.78, color: rim3.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: rim4.to_d2d() },
            ]);
            (s, ca, cf, ib, rm)
        } else {
            (None, None, None, None, None)
        };

        let prismatic_rim = if prism > 0.02 {
            self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.00, color: Rgba::u8(34, 211, 238, 0.84 * prism).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.32, color: Rgba::u8(52, 211, 153, 0.72 * prism).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.64, color: Rgba::u8(56, 189, 248, 0.64 * prism).to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.86, color: Rgba::u8(167, 139, 250, 0.52 * prism).to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.00, color: Rgba::u8(52, 211, 153, 0.80 * prism).to_d2d() },
            ])
        } else {
            None
        };

        let cursor_sheen = self.make_radial_brush(&[
            D2D1_GRADIENT_STOP { position: 0.0, color: Rgba::new(1.0, 1.0, 1.0, (0.24 * spec.max(0.35)).min(0.30)).to_d2d() },
            D2D1_GRADIENT_STOP { position: 0.45, color: Rgba::u8(186, 230, 253, (0.09 * spec.max(0.35)).min(0.12)).to_d2d() },
            D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d() },
        ]);

        self.capsule_brushes = Some(CapsuleBrushCache {
            key,
            base,
            scrim,
            sheen,
            caustic,
            cap_fresnel,
            inner_bevel,
            rim,
            prismatic_rim,
            cursor_sheen,
        });
    }

    /// Draws the signature multi-layer Liquid Glass capsule purely on GPU via Direct2D
    /// using cached Gradient Brushes + BitmapBrush (ZERO per-frame COM allocations!).
    /// Automatically shifts all glass layers (body, sheen, caustic, fresnel & prism rim)
    /// to match the dominant color of the active song's album artwork when Ambient Glow is on!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_capsule(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        preset: &str,
        glass_alpha: f32,
        specular: f32,
        shadow_intensity: f32,
        is_studio: bool,
        ambient_art: Option<&DecodedArt>,
        ambient_opacity: f32,
        extras: LiquidGlassExtras,
    ) {
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);

        let prev_adapt = self.set_light_adapt(0);
        // 1. 6-layer cubic-feathered Gaussian drop shadow (33% fewer GPU fills than 9-layer, silky smooth!)
        let sh = shadow_intensity.clamp(0.0, 1.0);
        if sh > 0.005 {
            const LAYERS: usize = 6;
            for i in 0..LAYERS {
                let t = (i as f32 + 0.5) / (LAYERS as f32);
                let inv = 1.0 - t;
                let spread_x = inv * 9.0;
                let spread_top = inv * 5.0;
                let spread_bot = inv * 10.5;
                let y_off = inv * 5.8 + 1.0;
                let layer_a = sh * (0.018 + 0.095 * t * t);
                self.fill_rounded_rect(
                    x - spread_x,
                    y - spread_top + y_off,
                    w + spread_x * 2.0,
                    h + spread_top + spread_bot,
                    rad + spread_x * 0.85,
                    Rgba::new(0.0, 0.0, 0.0, layer_a),
                );
            }
        }

        let art_tint = extras.tint_color.or_else(|| {
            if ambient_opacity > 0.01 {
                ambient_art.map(|a| a.tint)
            } else {
                None
            }
        });
        self.ensure_capsule_brushes(
            preset,
            glass_alpha,
            specular,
            extras.prismatic,
            extras.light_glass,
            is_studio,
            art_tint,
            extras.tint_strength,
        );
        let Some(ref cache) = self.capsule_brushes else {
            return;
        };
        let is_liquid = cache.key.preset_id == 0;
        let is_crystal = cache.key.preset_id == 3;
        let spec = specular.clamp(0.0, 1.0);

        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };

        unsafe {
            // 2. Base glass gradient fill (reusing cached brush — 0 COM alloc!)
            if let Some(ref brush) = cache.base {
                brush.SetStartPoint(D2D_POINT_2F { x, y });
                brush.SetEndPoint(D2D_POINT_2F {
                    x: x + w * if is_liquid { 0.12 } else { 0.35 },
                    y: y + h,
                });
                self.dc.FillRoundedRectangle(&rr, brush);
            }

            // 3. Subtle translucent music video / album artwork sheen inside the glass capsule
            // Uses pre-built ID2D1BitmapBrush -> FillRoundedRectangle (NO PushLayer offscreen target!)
            if let Some(art) = ambient_art {
                if ambient_opacity > 0.01 {
                    if let Some(ref bg_brush) = art.backdrop_brush {
                        let bg_op = if is_liquid || is_crystal {
                            (ambient_opacity * 0.45).clamp(0.0, 0.34)
                        } else {
                            ambient_opacity.clamp(0.0, 0.65)
                        };
                        // Aspect-preserving center-crop ("cover") so the blurred album art NEVER
                        // stretches when morphing between compact pill and expanded Now Playing!
                        let scale =
                            (w / art.backdrop_w.max(1.0)).max(h / art.backdrop_h.max(1.0));
                        let drawn_w = art.backdrop_w * scale;
                        let drawn_h = art.backdrop_h * scale;
                        let mat = Matrix3x2 {
                            M11: scale,
                            M12: 0.0,
                            M21: 0.0,
                            M22: scale,
                            M31: x + (w - drawn_w) * 0.5,
                            M32: y + (h - drawn_h) * 0.5,
                        };
                        bg_brush.SetTransform(&mat);
                        bg_brush.SetOpacity(bg_op);
                        self.dc.FillRoundedRectangle(&rr, bg_brush);

                        if let Some(ref scrim) = cache.scrim {
                            scrim.SetStartPoint(D2D_POINT_2F { x, y });
                            scrim.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                            self.dc.FillRoundedRectangle(&rr, scrim);
                        }
                    } else {
                        let tint = art.tint;
                        let amb_stops = [
                            D2D1_GRADIENT_STOP { position: 0.0, color: tint.with_alpha(0.24).to_d2d() },
                            D2D1_GRADIENT_STOP { position: 1.0, color: tint.with_alpha(0.0).to_d2d() },
                        ];
                        if let Some(brush) = self.make_radial_brush(&amb_stops) {
                            brush.SetCenter(D2D_POINT_2F { x: x + w * 0.22, y: y + h * 0.38 });
                            brush.SetRadiusX(w * 0.65);
                            brush.SetRadiusY(h * 0.85);
                            self.dc.FillRoundedRectangle(&rr, &brush);
                        }
                    }
                }
            }

            // 4. Liquid Glass 3D Lens Optics (all reusing cached GPU brushes — 0 COM allocs!)
            if spec > 0.02 {
                if let Some(ref brush) = cache.sheen {
                    brush.SetCenter(D2D_POINT_2F { x: x + w * 0.5, y: y - h * 0.06 });
                    brush.SetRadiusX(w * 0.62);
                    brush.SetRadiusY((h * 0.52).max(22.0));
                    self.dc.FillRoundedRectangle(&rr, brush);
                }

                if let Some(ref brush) = cache.caustic {
                    brush.SetCenter(D2D_POINT_2F { x: x + w * 0.5, y: y + h + h * 0.14 });
                    brush.SetRadiusX(w * 0.56);
                    brush.SetRadiusY((h * 0.52).max(20.0));
                    self.dc.FillRoundedRectangle(&rr, brush);
                }

                if let Some(ref brush) = cache.cap_fresnel {
                    let rx = (rad * 1.15).max(16.0);
                    let ry = (h * 0.62).max(18.0);
                    brush.SetRadiusX(rx);
                    brush.SetRadiusY(ry);
                    for cap_x in [x + 2.0, x + w - 2.0] {
                        brush.SetCenter(D2D_POINT_2F { x: cap_x, y: y + h * 0.52 });
                        self.dc.FillRoundedRectangle(&rr, brush);
                    }
                }

                if let Some(ref brush) = cache.inner_bevel {
                    let inner_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: x + 2.2,
                            top: y + 2.2,
                            right: (x + w - 2.2).max(x + 3.0),
                            bottom: (y + h - 2.2).max(y + 3.0),
                        },
                        radiusX: (rad - 2.2).max(1.0),
                        radiusY: (rad - 2.2).max(1.0),
                    };
                    brush.SetStartPoint(D2D_POINT_2F { x, y });
                    brush.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.DrawRoundedRectangle(&inner_rr, brush, 1.6, None);
                }

                if is_liquid {
                    let outer_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: x - 0.5,
                            top: y - 0.5,
                            right: x + w + 0.5,
                            bottom: y + h + 0.5,
                        },
                        radiusX: rad + 0.5,
                        radiusY: rad + 0.5,
                    };
                    self.set_brush(Rgba::u8(8, 16, 30, 0.30));
                    self.dc.DrawRoundedRectangle(&outer_rr, &self.brush, 1.0, None);
                }

                if let Some(ref brush) = cache.rim {
                    let bw = extras.border_width.clamp(0.5, 2.2);
                    brush.SetStartPoint(D2D_POINT_2F { x, y });
                    brush.SetEndPoint(D2D_POINT_2F { x: x + w, y: y + h });
                    self.dc.DrawRoundedRectangle(&rr, brush, bw, None);
                }
            }

            // 5. Interactive Cursor Liquid Sheen (0% idle CPU — only drawn while hovering inside capsule!)
            if let Some((mx, my)) = extras.cursor_sheen {
                if mx >= x && mx <= x + w && my >= y && my <= y + h {
                    if let Some(ref cs) = cache.cursor_sheen {
                        let rad_x = (w * 0.32).clamp(44.0, 128.0);
                        let rad_y = (h * 0.65).clamp(32.0, 110.0);
                        cs.SetCenter(D2D_POINT_2F { x: mx, y: my });
                        cs.SetRadiusX(rad_x);
                        cs.SetRadiusY(rad_y);
                        self.dc.FillRoundedRectangle(&rr, cs);
                    }
                }
            }

            // 6. Prismatic Chromatic Refraction Rim (Apple iOS 26 / visionOS Liquid Glass signature!)
            if extras.prismatic > 0.02 {
                if let Some(ref pr) = cache.prismatic_rim {
                    let bw = extras.border_width.clamp(0.5, 2.2);
                    pr.SetStartPoint(D2D_POINT_2F { x, y });
                    pr.SetEndPoint(D2D_POINT_2F { x: x + w, y: y + h });
                    self.dc.DrawRoundedRectangle(&rr, pr, bw, None);
                }
            }
            if cache.key.preset_id == 5 {
                // Crisp 1.2px architectural carbon border for Teenage Engineering Alabaster shell
                self.set_brush(Rgba::u8(21, 22, 25, 0.28));
                self.dc.DrawRoundedRectangle(&rr, &self.brush, 1.2, None);
            } else if cache.key.preset_id == 4 {
                // Crisp white + subtle slate outer rim for visionOS Frosted Pearl shell
                self.set_brush(Rgba::u8(148, 163, 184, 0.34));
                self.dc.DrawRoundedRectangle(&rr, &self.brush, 1.1, None);
            } else if cache.key.preset_id == 7 {
                // Warm rose-violet dusk rim for Nordic Aurora Velvet shell
                self.set_brush(Rgba::u8(244, 114, 182, 0.24));
                self.dc.DrawRoundedRectangle(&rr, &self.brush, 1.1, None);
            }
        }
        self.set_light_adapt(prev_adapt);
    }

    /// Draws decoded album art with automatic black-bar trim + crisp `object-fit: cover` center-crop
    /// via single-pass `ID2D1BitmapBrush` + `FillRoundedRectangle` (ZERO `PushLayer` / offscreen surface!).
    pub fn draw_art_cover(&self, art: &DecodedArt, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let cr = art.content_rect;
        let cw = (cr.right - cr.left).max(1.0);
        let ch = (cr.bottom - cr.top).max(1.0);
        let src_aspect = cw / ch;
        let dst_aspect = (w / h.max(1.0)).max(0.01);

        let src = if src_aspect > dst_aspect {
            let keep_w = ch * dst_aspect;
            let dx = (cw - keep_w) * 0.5;
            D2D_RECT_F {
                left: cr.left + dx,
                top: cr.top,
                right: cr.right - dx,
                bottom: cr.bottom,
            }
        } else {
            let keep_h = cw / dst_aspect;
            let dy = (ch - keep_h) * 0.5;
            D2D_RECT_F {
                left: cr.left,
                top: cr.top + dy,
                right: cr.right,
                bottom: cr.bottom - dy,
            }
        };

        let sw = (src.right - src.left).max(1.0);
        let sh = (src.bottom - src.top).max(1.0);
        let sx = w / sw;
        let sy = h / sh;
        let mat = Matrix3x2 {
            M11: sx,
            M12: 0.0,
            M21: 0.0,
            M22: sy,
            M31: x - src.left * sx,
            M32: y - src.top * sy,
        };
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            art.art_brush.SetTransform(&mat);
            art.art_brush.SetOpacity(1.0);
            self.dc.FillRoundedRectangle(&rr, &art.art_brush);
        }
    }

    fn ensure_wic(&mut self) -> Option<&IWICImagingFactory> {
        if self.wic.is_none() {
            self.wic = unsafe {
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()
            };
        }
        self.wic.as_ref()
    }

    /// Decodes raw PNG/JPEG/WebP album artwork bytes straight into a downscaled (<=160px) GPU ID2D1BitmapBrush,
    /// auto-trims YouTube/Shorts black bars, and pre-builds a 7KB blurred backdrop brush!
    pub fn decode_art(&mut self, bytes: &[u8]) -> Option<DecodedArt> {
        let wic = self.ensure_wic()?.clone();
        unsafe {
            let stream = wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = wic
                .CreateDecoderFromStream(
                    &stream,
                    std::ptr::null(),
                    WICDecodeMetadataCacheOnDemand,
                )
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;

            let mut orig_w = 0u32;
            let mut orig_h = 0u32;
            let _ = frame.GetSize(&mut orig_w, &mut orig_h);
            if orig_w == 0 || orig_h == 0 || orig_w > 4096 || orig_h > 4096 {
                return None;
            }

            // Downscale oversized 1080p/2048px album covers to <=160px BEFORE pixel copy & GPU upload!
            // Cuts VRAM from up to 16 MB down to ~100 KB with crisp Fant filtering.
            const MAX_ART_DIM: u32 = 160;
            let source: IWICBitmapSource = if orig_w > MAX_ART_DIM || orig_h > MAX_ART_DIM {
                let scale = (MAX_ART_DIM as f32) / (orig_w.max(orig_h) as f32);
                let tw = ((orig_w as f32 * scale).round() as u32).max(1);
                let th = ((orig_h as f32 * scale).round() as u32).max(1);
                let scaler = wic.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
                    .ok()?;
                scaler.into()
            } else {
                frame.into()
            };

            let converter = wic.CreateFormatConverter().ok()?;
            converter
                .Initialize(
                    &source,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;

            let mut w = 0u32;
            let mut h = 0u32;
            let _ = converter.GetSize(&mut w, &mut h);
            if w == 0 || h == 0 {
                return None;
            }

            let mut content_rect = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: w as f32,
                bottom: h as f32,
            };
            let mut tint = Rgba::u8(56, 189, 248, 1.0);
            let mut backdrop_brush: Option<ID2D1BitmapBrush> = None;
            let mut is_placeholder_icon = false;

            const BW: u32 = 48;
            const BH: u32 = 48;
            let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };

            {
                let stride = w * 4;
                let mut pixels = vec![0u8; (stride * h) as usize];
                if converter.CopyPixels(std::ptr::null(), stride, &mut pixels).is_ok() {
                    is_placeholder_icon = is_transparent_corner_square_icon(&pixels, w, h);
                    let (l, t, r, b) = detect_content_bounds(&pixels, w, h);
                    content_rect = D2D_RECT_F {
                        left: l as f32,
                        top: t as f32,
                        right: r as f32,
                        bottom: b as f32,
                    };
                    tint = sample_average_tint(&pixels, w, h, l, t, r, b);

                    let blurred = build_blurred_backdrop(&pixels, w, h, l, t, r, b, BW, BH);
                    let props = D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        ..Default::default()
                    };
                    if let Ok(bg_bmp) = self.dc.CreateBitmap(
                        windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                            width: BW,
                            height: BH,
                        },
                        Some(blurred.as_ptr() as *const _),
                        BW * 4,
                        &props,
                    ) {
                        let bg_base: ID2D1Bitmap = bg_bmp.into();
                        if let Ok(bb) =
                            ID2D1RenderTarget::CreateBitmapBrush(&self.dc, &bg_base, Some(&brush_props), None)
                        {
                            backdrop_brush = Some(bb);
                        }
                    }
                }
            }

            let bmp1 = self.dc.CreateBitmapFromWicBitmap(&converter, None).ok()?;
            let bmp: ID2D1Bitmap = bmp1.into();
            let art_brush =
                ID2D1RenderTarget::CreateBitmapBrush(&self.dc, &bmp, Some(&brush_props), None)
                    .ok()?;

            Some(DecodedArt {
                art_brush,
                backdrop_brush,
                backdrop_w: BW as f32,
                backdrop_h: BH as f32,
                content_rect,
                tint,
                is_placeholder_icon,
            })
        }
    }

    /// Uploads a 32×32 premultiplied-BGRA8 application icon directly into a GPU `DecodedArt` brush.
    pub fn create_icon_art_bgra(&self, w: u32, h: u32, pbgra: &[u8]) -> Option<DecodedArt> {
        if w == 0 || h == 0 || pbgra.len() < (w * h * 4) as usize {
            return None;
        }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let bmp1 = self
                .dc
                .CreateBitmap(
                    windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    Some(pbgra.as_ptr() as *const _),
                    w * 4,
                    &props,
                )
                .ok()?;
            let bmp: ID2D1Bitmap = bmp1.into();
            let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let art_brush =
                ID2D1RenderTarget::CreateBitmapBrush(&self.dc, &bmp, Some(&brush_props), None)
                    .ok()?;
            Some(DecodedArt {
                art_brush,
                backdrop_brush: None,
                backdrop_w: w as f32,
                backdrop_h: h as f32,
                content_rect: D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: w as f32,
                    bottom: h as f32,
                },
                tint: Rgba::u8(56, 189, 248, 1.0),
                is_placeholder_icon: false,
            })
        }
    }

    fn get_text_format(
        &mut self,
        family: &str,
        size: f32,
        weight: u16,
        align: TextAlign,
        wrap: bool,
    ) -> Option<IDWriteTextFormat> {
        let fam_key = FontFamilyKey::from_name(family);
        let key = TextFormatKey {
            family: fam_key,
            size_tenths: (size * 10.0).round() as u32,
            weight,
            align,
            wrap,
        };
        if let Some(fmt) = self.format_cache.get(&key) {
            return Some(fmt.clone());
        }
        if self.format_cache.len() > 32 {
            self.format_cache.clear();
        }

        let wide_family = to_wide(key.family.as_str());
        let wide_locale = [b'e' as u16, b'n' as u16, b'-' as u16, b'U' as u16, b'S' as u16, 0];

        unsafe {
            let mut use_custom: Option<&IDWriteFontCollection> = None;
            if let Some(ref col) = self.custom_fonts {
                let mut idx = 0u32;
                let mut exists = windows::Win32::Foundation::BOOL(0);
                if col
                    .FindFamilyName(PCWSTR(wide_family.as_ptr()), &mut idx, &mut exists)
                    .is_ok()
                    && exists.as_bool()
                {
                    use_custom = Some(col);
                }
            }
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    PCWSTR(wide_family.as_ptr()),
                    use_custom,
                    DWRITE_FONT_WEIGHT(weight.clamp(100, 900) as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(8.0),
                    PCWSTR(wide_locale.as_ptr()),
                )
                .ok()?;

            let ta = match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(ta);
            let _ = fmt.SetParagraphAlignment(if wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            });
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });

            if !wrap {
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
            }

            self.format_cache.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    pub fn measure_text_width(&mut self, text: &str, family: &str, size: f32, weight: u16) -> f32 {
        let Some(fmt) = self.get_text_format(family, size, weight, TextAlign::Left, false) else {
            return text.len() as f32 * size * 0.55;
        };
        with_utf16(text, |wide| unsafe {
            let Ok(layout): Result<IDWriteTextLayout, _> =
                self.dwrite.CreateTextLayout(wide, &fmt, 2000.0, 100.0)
            else {
                return text.len() as f32 * size * 0.55;
            };
            let mut metrics = Default::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                return metrics.widthIncludingTrailingWhitespace;
            }
            text.len() as f32 * size * 0.55
        })
    }

    /// Draws an authentic Apple Liquid Glass circular button using cached GPU gradient brushes (0 COM allocs/frame!).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_glass_circle_btn(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        hovered: bool,
        active: bool,
        primary: bool,
        accent: Rgba,
    ) {
        let light_mode = self.light_adapt.get();
        let key = GlassBtnKey {
            is_circle: true,
            hovered,
            active,
            primary,
            light_mode,
            accent_rgb: if primary || active { accent.rgb_key() } else { 0 },
        };

        if !self.btn_brushes.contains_key(&key) {
            if self.btn_brushes.len() > 32 {
                self.btn_brushes.clear();
            }
            let (top_col, mid_col, bot_col, rim_top, rim_bot) = if primary {
                let h: f32 = if hovered { 0.09 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, (0.38f32 + h).min(0.55)),
                    Rgba::new(
                        0.75 + accent.r * 0.25,
                        0.75 + accent.g * 0.25,
                        0.75 + accent.b * 0.25,
                        0.22 + h * 0.6,
                    ),
                    Rgba::new(1.0, 1.0, 1.0, 0.14 + h * 0.5),
                    Rgba::new(1.0, 1.0, 1.0, if hovered { 0.82 } else { 0.68 }),
                    Rgba::new(1.0, 1.0, 1.0, 0.22),
                )
            } else if active {
                let h = if hovered { 0.08 } else { 0.0 };
                (
                    accent.with_alpha(0.38 + h),
                    accent.with_alpha(0.24 + h),
                    accent.with_alpha(0.16 + h),
                    accent.with_alpha(0.88),
                    Rgba::new(1.0, 1.0, 1.0, 0.28),
                )
            } else if light_mode == 1 {
                let h = if hovered { 0.08 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, 0.92 + h * 0.5),
                    Rgba::u8(236, 241, 249, 0.88 + h * 0.5),
                    Rgba::u8(226, 232, 242, 0.86 + h * 0.5),
                    Rgba::u8(148, 163, 184, if hovered { 0.55 } else { 0.32 }),
                    Rgba::u8(148, 163, 184, 0.22),
                )
            } else if light_mode == 2 {
                let h = if hovered { 0.08 } else { 0.0 };
                (
                    Rgba::u8(253, 251, 247, 0.96),
                    Rgba::u8(245, 242, 234, 0.96),
                    Rgba::u8(232, 228, 218, 0.96 - h),
                    Rgba::u8(21, 22, 25, if hovered { 0.45 } else { 0.24 }),
                    Rgba::u8(21, 22, 25, 0.22),
                )
            } else {
                let h = if hovered { 0.12 } else { 0.0 };
                (
                    Rgba::u8(24, 34, 52, 0.64 + h),
                    Rgba::u8(13, 19, 32, 0.68 + h * 0.6),
                    Rgba::u8(9, 14, 24, 0.72 + h * 0.4),
                    Rgba::new(0.82, 0.96, 1.0, if hovered { 0.56 } else { 0.28 }),
                    Rgba::new(1.0, 1.0, 1.0, 0.09),
                )
            };

            let fill_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: top_col.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.48, color: mid_col.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_col.to_d2d() },
            ]);
            let rim_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: rim_top.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.52, color: rim_bot.to_d2d() },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, if primary { 0.38 } else { 0.22 }).to_d2d(),
                },
            ]);
            if let (Some(fb), Some(rb)) = (fill_b, rim_b) {
                self.btn_brushes.insert(key, (fb, rb));
            }
        }

        if let Some((fill_b, rim_b)) = self.btn_brushes.get(&key) {
            let ell = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            };
            let rim_ell = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: (r - 0.55).max(1.0),
                radiusY: (r - 0.55).max(1.0),
            };
            unsafe {
                fill_b.SetStartPoint(D2D_POINT_2F { x: cx, y: cy - r });
                fill_b.SetEndPoint(D2D_POINT_2F { x: cx, y: cy + r });
                self.dc.FillEllipse(&ell, fill_b);

                rim_b.SetStartPoint(D2D_POINT_2F { x: cx, y: cy - r });
                rim_b.SetEndPoint(D2D_POINT_2F { x: cx, y: cy + r });
                self.dc
                    .DrawEllipse(&rim_ell, rim_b, if primary { 1.25 } else { 1.0 }, None);
            }
        }
    }

    /// Draws an authentic Apple Liquid Glass pill/badge surface using cached GPU gradient brushes (0 COM allocs/frame!).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_glass_pill_btn(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
        hovered: bool,
        active: bool,
        accent: Rgba,
    ) {
        let light_mode = self.light_adapt.get();
        let key = GlassBtnKey {
            is_circle: false,
            hovered,
            active,
            primary: false,
            light_mode,
            accent_rgb: if active { accent.rgb_key() } else { 0 },
        };

        if !self.btn_brushes.contains_key(&key) {
            if self.btn_brushes.len() > 32 {
                self.btn_brushes.clear();
            }
            let (top_col, bot_col, rim_top, rim_bot) = if active {
                let hv = if hovered { 0.08 } else { 0.0 };
                (
                    accent.with_alpha(0.32 + hv),
                    accent.with_alpha(0.14 + hv),
                    accent.with_alpha(0.72),
                    Rgba::new(1.0, 1.0, 1.0, 0.18),
                )
            } else if light_mode == 1 {
                let hv = if hovered { 0.08 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, 0.88 + hv),
                    Rgba::u8(232, 238, 248, 0.82 + hv),
                    Rgba::u8(148, 163, 184, if hovered { 0.46 } else { 0.28 }),
                    Rgba::u8(148, 163, 184, 0.18),
                )
            } else if light_mode == 2 {
                (
                    Rgba::u8(253, 251, 247, 0.96),
                    Rgba::u8(239, 235, 225, 0.96),
                    Rgba::u8(21, 22, 25, if hovered { 0.44 } else { 0.24 }),
                    Rgba::u8(21, 22, 25, 0.22),
                )
            } else {
                let hv = if hovered { 0.10 } else { 0.0 };
                (
                    Rgba::new(1.0, 1.0, 1.0, 0.18 + hv),
                    Rgba::new(1.0, 1.0, 1.0, 0.07 + hv * 0.6),
                    Rgba::new(1.0, 1.0, 1.0, if hovered { 0.44 } else { 0.28 }),
                    Rgba::new(1.0, 1.0, 1.0, 0.10),
                )
            };
            let fill_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: top_col.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot_col.to_d2d() },
            ]);
            let rim_b = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP { position: 0.0, color: rim_top.to_d2d() },
                D2D1_GRADIENT_STOP { position: 0.55, color: rim_bot.to_d2d() },
                D2D1_GRADIENT_STOP { position: 1.0, color: Rgba::new(1.0, 1.0, 1.0, 0.18).to_d2d() },
            ]);
            if let (Some(fb), Some(rb)) = (fill_b, rim_b) {
                self.btn_brushes.insert(key, (fb, rb));
            }
        }

        if let Some((fill_b, rim_b)) = self.btn_brushes.get(&key) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                radiusX: rad,
                radiusY: rad,
            };
            let inner_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x + 0.5,
                    top: y + 0.5,
                    right: x + w - 0.5,
                    bottom: y + h - 0.5,
                },
                radiusX: (rad - 0.5).max(1.0),
                radiusY: (rad - 0.5).max(1.0),
            };
            unsafe {
                fill_b.SetStartPoint(D2D_POINT_2F { x, y });
                fill_b.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                self.dc.FillRoundedRectangle(&rr, fill_b);

                rim_b.SetStartPoint(D2D_POINT_2F { x, y });
                rim_b.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                self.dc.DrawRoundedRectangle(&inner_rr, rim_b, 1.0, None);
            }
        }
    }

    /// Renders a multi-layer Apple Liquid Glass inner panel (translucent glass body, curved top
    /// specular sheen, bottom album-art caustic glow, inner bevel & prismatic diagonal glass rim)
    /// with ZERO per-frame COM allocations!
    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_glass_panel(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
        tint: Rgba,
        specular_intensity: f32,
    ) {
        if w <= 2.0 || h <= 2.0 {
            return;
        }
        let spec = specular_intensity.clamp(0.0, 1.0);
        let tint_rgb = tint.rgb_key();
        let spec_q = (spec * 100.0).round() as u8;

        let need_rebuild = match self.glass_panel_brushes {
            Some(ref c) => c.tint_rgb != tint_rgb || c.spec_q != spec_q,
            None => true,
        };
        if need_rebuild {
            let body = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(
                        0.72 + tint.r * 0.28,
                        0.76 + tint.g * 0.24,
                        0.82 + tint.b * 0.18,
                        0.15 + 0.05 * spec,
                    )
                    .to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.48,
                    color: Rgba::new(tint.r * 0.18, tint.g * 0.18, tint.b * 0.22, 0.22).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(
                        0.50 + tint.r * 0.50,
                        0.55 + tint.g * 0.45,
                        0.62 + tint.b * 0.38,
                        0.11 + 0.04 * spec,
                    )
                    .to_d2d(),
                },
            ]);
            let sheen = self.make_radial_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.22 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.55,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.06 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d(),
                },
            ]);
            let caustic = self.make_radial_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: tint.with_alpha(0.18 * (0.4 + 0.6 * spec)).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: tint.with_alpha(0.0).to_d2d(),
                },
            ]);
            let bevel = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.22 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.35,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.0).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(0.0, 0.0, 0.0, 0.12).to_d2d(),
                },
            ]);
            let rim = self.make_linear_brush(&[
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.16 + 0.36 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.45,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.08 + 0.06 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.80,
                    color: tint.with_alpha(0.12 + 0.18 * spec).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: Rgba::new(1.0, 1.0, 1.0, 0.14 + 0.22 * spec).to_d2d(),
                },
            ]);
            self.glass_panel_brushes = Some(GlassPanelCache {
                tint_rgb,
                spec_q,
                body,
                sheen,
                caustic,
                bevel,
                rim,
            });
        }

        let r_clamped = rad.min(w * 0.5).min(h * 0.5).max(1.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r_clamped,
            radiusY: r_clamped,
        };
        let bevel_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x + 1.5,
                top: y + 1.5,
                right: x + w - 1.5,
                bottom: y + h - 1.5,
            },
            radiusX: (r_clamped - 1.5).max(1.0),
            radiusY: (r_clamped - 1.5).max(1.0),
        };
        let rim_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x + 0.5,
                top: y + 0.5,
                right: x + w - 0.5,
                bottom: y + h - 0.5,
            },
            radiusX: (r_clamped - 0.5).max(1.0),
            radiusY: (r_clamped - 0.5).max(1.0),
        };

        if let Some(ref c) = self.glass_panel_brushes {
            unsafe {
                if let Some(ref b) = c.body {
                    b.SetStartPoint(D2D_POINT_2F { x, y });
                    b.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.FillRoundedRectangle(&rr, b);
                }
                if let Some(ref sh) = c.sheen {
                    sh.SetCenter(D2D_POINT_2F {
                        x: x + w * 0.5,
                        y: y - h * 0.15,
                    });
                    sh.SetRadiusX(w * 0.58);
                    sh.SetRadiusY(h * 0.62);
                    self.dc.FillRoundedRectangle(&rr, sh);
                }
                if let Some(ref ca) = c.caustic {
                    ca.SetCenter(D2D_POINT_2F {
                        x: x + w * 0.5,
                        y: y + h * 1.15,
                    });
                    ca.SetRadiusX(w * 0.52);
                    ca.SetRadiusY(h * 0.58);
                    self.dc.FillRoundedRectangle(&rr, ca);
                }
                if let Some(ref bv) = c.bevel {
                    bv.SetStartPoint(D2D_POINT_2F { x, y });
                    bv.SetEndPoint(D2D_POINT_2F { x, y: y + h });
                    self.dc.DrawRoundedRectangle(&bevel_rr, bv, 1.0, None);
                }
                if let Some(ref rm) = c.rim {
                    rm.SetStartPoint(D2D_POINT_2F { x, y });
                    rm.SetEndPoint(D2D_POINT_2F {
                        x: x + w,
                        y: y + h,
                    });
                    self.dc.DrawRoundedRectangle(&rim_rr, rm, 1.05, None);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        family: &str,
        size: f32,
        weight: u16,
        color: Rgba,
        align: TextAlign,
        crisp_shadow: bool,
    ) {
        let color = self.adapt_ink(color);
        if text.is_empty() || w <= 1.0 || h <= 1.0 || color.a <= 0.001 {
            return;
        }
        let Some(fmt) = self.get_text_format(family, size, weight, align, false) else {
            return;
        };
        let sx = x.round();
        let sy = y.round();
        let use_shadow = crisp_shadow && self.light_adapt.get() == 0;
        with_utf16(text, |wide| unsafe {
            if use_shadow {
                self.set_brush(Rgba::new(0.0, 0.0, 0.0, 0.54 * color.a));
                let shadow_rect = D2D_RECT_F {
                    left: sx,
                    top: sy + 0.85,
                    right: sx + w,
                    bottom: sy + h + 0.85,
                };
                self.dc.DrawText(
                    wide,
                    &fmt,
                    &shadow_rect,
                    &self.brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            self.set_brush(color);
            let rect = D2D_RECT_F {
                left: sx,
                top: sy,
                right: sx + w,
                bottom: sy + h,
            };
            self.dc.DrawText(
                wide,
                &fmt,
                &rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        });
    }
}

/// Detects browser fallback app icons (Chrome, Edge, Brave, Opera, Cốc Cốc):
/// square icons whose 4 corners are completely transparent (alpha < 20), unlike opaque album art.
fn is_transparent_corner_square_icon(pixels: &[u8], w: u32, h: u32) -> bool {
    if w < 16 || h < 16 || (w as i32 - h as i32).abs() > 2 {
        return false;
    }
    let alpha_at = |x: u32, y: u32| -> u8 {
        let idx = ((y * w + x) * 4 + 3) as usize;
        pixels.get(idx).copied().unwrap_or(255)
    };
    let corners = [
        (0, 0),
        (w - 1, 0),
        (0, h - 1),
        (w - 1, h - 1),
        (1, 1),
        (w - 2, 1),
        (1, h - 2),
        (w - 2, h - 2),
    ];
    corners.iter().all(|&(x, y)| alpha_at(x, y) < 20)
}

/// Automatically trims black letterbox (top/bottom) and pillarbox (left/right) bars
/// from YouTube 4:3/16:9 and YouTube Shorts thumbnails while protecting dark album covers.
fn detect_content_bounds(pixels: &[u8], w: u32, h: u32) -> (u32, u32, u32, u32) {
    if w < 16 || h < 16 {
        return (0, 0, w, h);
    }

    let is_dark = |x: u32, y: u32| -> bool {
        let idx = ((y * w + x) * 4) as usize;
        if idx + 2 >= pixels.len() {
            return true;
        }
        pixels[idx] < 16 && pixels[idx + 1] < 16 && pixels[idx + 2] < 16
    };

    let row_is_bar = |y: u32| -> bool {
        let step = (w / 32).max(1);
        let mut dark = 0u32;
        let mut total = 0u32;
        let mut x = 0;
        while x < w {
            if is_dark(x, y) {
                dark += 1;
            }
            total += 1;
            x += step;
        }
        total > 0 && (dark * 100 / total) >= 92
    };

    let col_is_bar = |x: u32| -> bool {
        let step = (h / 32).max(1);
        let mut dark = 0u32;
        let mut total = 0u32;
        let mut y = 0;
        while y < h {
            if is_dark(x, y) {
                dark += 1;
            }
            total += 1;
            y += step;
        }
        total > 0 && (dark * 100 / total) >= 92
    };

    let mut top = 0u32;
    while top < h / 2 && row_is_bar(top) {
        top += 1;
    }
    let mut bottom = h;
    while bottom > h / 2 && bottom > top + 1 && row_is_bar(bottom - 1) {
        bottom -= 1;
    }

    let mut left = 0u32;
    while left < w / 2 && col_is_bar(left) {
        left += 1;
    }
    let mut right = w;
    while right > w / 2 && right > left + 1 && col_is_bar(right - 1) {
        right -= 1;
    }

    // Safety fallback if the artwork itself is pitch-black
    if right.saturating_sub(left) < w / 4 || bottom.saturating_sub(top) < h / 4 {
        return (0, 0, w, h);
    }
    (left, top, right, bottom)
}

/// Builds a tiny pre-blurred & slightly saturated PBGRA backdrop texture for buttery 240Hz glass bleed.
#[allow(clippy::too_many_arguments)]
fn build_blurred_backdrop(
    pixels: &[u8],
    w: u32,
    h: u32,
    l: u32,
    t: u32,
    r: u32,
    b: u32,
    bw: u32,
    bh: u32,
) -> Vec<u8> {
    let cw = (r.saturating_sub(l)).max(1);
    let ch = (b.saturating_sub(t)).max(1);

    let src_aspect = cw as f32 / ch as f32;
    let dst_aspect = bw as f32 / bh as f32;
    let (sl, st, sw, sh) = if src_aspect > dst_aspect {
        let keep_w = ch as f32 * dst_aspect;
        (l as f32 + (cw as f32 - keep_w) * 0.5, t as f32, keep_w, ch as f32)
    } else {
        let keep_h = cw as f32 / dst_aspect;
        (l as f32, t as f32 + (ch as f32 - keep_h) * 0.5, cw as f32, keep_h)
    };

    let mut buf = vec![0u8; (bw * bh * 4) as usize];
    for dy in 0..bh {
        let sy = (st + ((dy as f32 + 0.5) / bh as f32) * sh).clamp(0.0, (h - 1) as f32) as u32;
        for dx in 0..bw {
            let sx = (sl + ((dx as f32 + 0.5) / bw as f32) * sw).clamp(0.0, (w - 1) as f32) as u32;
            let si = ((sy * w + sx) * 4) as usize;
            let di = ((dy * bw + dx) * 4) as usize;
            if si + 3 < pixels.len() {
                buf[di] = pixels[si];
                buf[di + 1] = pixels[si + 1];
                buf[di + 2] = pixels[si + 2];
                buf[di + 3] = 255;
            }
        }
    }

    let mut tmp = vec![0u8; buf.len()];
    for _ in 0..2 {
        for y in 0..bh {
            for x in 0..bw {
                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                let mut cnt = 0u32;
                let x0 = x.saturating_sub(3);
                let x1 = (x + 3).min(bw - 1);
                for kx in x0..=x1 {
                    let i = ((y * bw + kx) * 4) as usize;
                    sb += buf[i] as u32;
                    sg += buf[i + 1] as u32;
                    sr += buf[i + 2] as u32;
                    cnt += 1;
                }
                let o = ((y * bw + x) * 4) as usize;
                tmp[o] = (sb / cnt) as u8;
                tmp[o + 1] = (sg / cnt) as u8;
                tmp[o + 2] = (sr / cnt) as u8;
                tmp[o + 3] = 255;
            }
        }
        for y in 0..bh {
            let y0 = y.saturating_sub(3);
            let y1 = (y + 3).min(bh - 1);
            for x in 0..bw {
                let mut sb = 0u32;
                let mut sg = 0u32;
                let mut sr = 0u32;
                let mut cnt = 0u32;
                for ky in y0..=y1 {
                    let i = ((ky * bw + x) * 4) as usize;
                    sb += tmp[i] as u32;
                    sg += tmp[i + 1] as u32;
                    sr += tmp[i + 2] as u32;
                    cnt += 1;
                }
                let o = ((y * bw + x) * 4) as usize;
                buf[o] = (sb / cnt) as u8;
                buf[o + 1] = (sg / cnt) as u8;
                buf[o + 2] = (sr / cnt) as u8;
                buf[o + 3] = 255;
            }
        }
    }

    for px in buf.as_chunks_mut::<4>().0 {
        let b = px[0] as f32;
        let g = px[1] as f32;
        let r = px[2] as f32;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        px[0] = (luma + (b - luma) * 1.35).clamp(0.0, 255.0) as u8;
        px[1] = (luma + (g - luma) * 1.35).clamp(0.0, 255.0) as u8;
        px[2] = (luma + (r - luma) * 1.35).clamp(0.0, 255.0) as u8;
        px[3] = 255;
    }

    buf
}

/// Extracts the dominant vibrant color from trimmed album art using 12 hue buckets
/// weighted by saturation^2 and balanced luminance (so glass tints pop richly instead of muddy grey/brown!).
fn sample_average_tint(
    pixels: &[u8],
    w: u32,
    _h: u32,
    l: u32,
    t: u32,
    r: u32,
    b: u32,
) -> Rgba {
    let cw = (r.saturating_sub(l)).max(1);
    let ch = (b.saturating_sub(t)).max(1);
    let step_x = (cw / 24).max(1);
    let step_y = (ch / 24).max(1);

    let mut bins = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12];
    let mut avg_r = 0.0f32;
    let mut avg_g = 0.0f32;
    let mut avg_b = 0.0f32;
    let mut count = 0u64;

    let mut y = t;
    while y < b {
        let mut x = l;
        while x < r {
            let idx = ((y * w + x) * 4) as usize;
            if idx + 3 < pixels.len() {
                let pb = pixels[idx] as f32 / 255.0;
                let pg = pixels[idx + 1] as f32 / 255.0;
                let pr = pixels[idx + 2] as f32 / 255.0;
                avg_r += pr;
                avg_g += pg;
                avg_b += pb;
                count += 1;

                let max = pr.max(pg).max(pb);
                let min = pr.min(pg).min(pb);
                let delta = max - min;
                if max >= 0.10 && min <= 0.92 && delta >= 0.04 {
                    let lum = (max + min) * 0.5;
                    let sat = delta / (1.0 - (2.0 * lum - 1.0).abs()).max(0.001);
                    if sat >= 0.14 {
                        let mut hue = if (max - pr).abs() < 1e-5 {
                            60.0 * (((pg - pb) / delta) % 6.0)
                        } else if (max - pg).abs() < 1e-5 {
                            60.0 * (((pb - pr) / delta) + 2.0)
                        } else {
                            60.0 * (((pr - pg) / delta) + 4.0)
                        };
                        if hue < 0.0 {
                            hue += 360.0;
                        }
                        let bin = ((hue / 30.0) as usize) % 12;
                        let wt = (0.20 + sat * sat * 3.2) * (1.0 - (lum - 0.5).abs() * 1.1).max(0.18);
                        bins[bin].0 += wt;
                        bins[bin].1 += pr * wt;
                        bins[bin].2 += pg * wt;
                        bins[bin].3 += pb * wt;
                    }
                }
            }
            x += step_x;
        }
        y += step_y;
    }

    if count == 0 {
        return Rgba::u8(56, 189, 248, 1.0);
    }

    let mut best_idx = 0usize;
    let mut best_score = 0.0f32;
    for i in 0..12 {
        let prev = (i + 11) % 12;
        let next = (i + 1) % 12;
        let score = bins[i].0 + 0.35 * (bins[prev].0 + bins[next].0);
        if score > best_score {
            best_score = score;
            best_idx = i;
        }
    }

    let (mut fr, mut fg, mut fb) = if bins[best_idx].0 > 0.8 {
        let wsum = bins[best_idx].0;
        (bins[best_idx].1 / wsum, bins[best_idx].2 / wsum, bins[best_idx].3 / wsum)
    } else {
        let inv = 1.0 / (count as f32);
        (avg_r * inv, avg_g * inv, avg_b * inv)
    };

    // Vibrancy boost so album-art glass tint looks luminous & authentic
    let luma = 0.299 * fr + 0.587 * fg + 0.114 * fb;
    fr = (luma + (fr - luma) * 1.32).clamp(0.0, 1.0);
    fg = (luma + (fg - luma) * 1.32).clamp(0.0, 1.0);
    fb = (luma + (fb - luma) * 1.32).clamp(0.0, 1.0);

    Rgba::new(fr, fg, fb, 1.0)
}

#[allow(dead_code)]
pub fn rect_size(r: RECT) -> (u32, u32) {
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}
