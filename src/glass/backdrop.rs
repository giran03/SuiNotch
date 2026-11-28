//! What sits behind the glass. Without live capture that is the wallpaper: decoded once per
//! change on a worker thread, cropped to the notch's largest rectangle plus a margin, and uploaded
//! with a mip chain (the mips are the frost). Nothing is captured per frame.

use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::{E_FAIL, POINT, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};

use super::gpu::{texture_desc, Gpu};

const MIP_LEVELS: u32 = 6;
/// Room around the notch's rectangle for light bent in from outside it.
pub const MARGIN: i32 = 48;

/// A BGRA texture with mips, sampled by the glass shader.
#[derive(Clone)]
pub struct Texture {
    pub srv: ID3D11ShaderResourceView,
    pub tex: ID3D11Texture2D,
    pub w: u32,
    pub h: u32,
    levels: u32,
}

impl Texture {
    pub fn new(gpu: &Gpu, w: u32, h: u32) -> Result<Texture> {
        let (w, h) = (w.max(1), h.max(1));
        let levels = if w >= 32 && h >= 32 { MIP_LEVELS } else { 1 };
        let desc = D3D11_TEXTURE2D_DESC {
            MipLevels: levels,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            ..texture_desc(w, h)
        };
        unsafe {
            let (mut tex, mut srv) = (None, None);
            gpu.d3d.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.ok_or_else(|| Error::from(E_FAIL))?;
            gpu.d3d.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
            Ok(Texture { srv: srv.ok_or_else(|| Error::from(E_FAIL))?, tex, w, h, levels })
        }
    }

    pub fn from_pixels(gpu: &Gpu, px: &Pixels) -> Result<Texture> {
        let t = Texture::new(gpu, px.w, px.h)?;
        if px.pbgra.len() < (t.w * t.h * 4) as usize {
            return Err(Error::from(E_FAIL));
        }
        unsafe { gpu.ctx.UpdateSubresource(&t.tex, 0, None, px.pbgra.as_ptr() as *const _, t.w * 4, 0) };
        t.update_mips(gpu);
        Ok(t)
    }

    pub fn solid(gpu: &Gpu, w: u32, h: u32, bgra: [u8; 4]) -> Result<Texture> {
        Texture::from_pixels(gpu, &Pixels::solid(w, h, bgra))
    }

    pub fn update_mips(&self, gpu: &Gpu) {
        if self.levels > 1 {
            unsafe { gpu.ctx.GenerateMips(&self.srv) };
        }
    }

    /// Average brightness (0..1, in sRGB) of the pixel rectangle `area`, read from a small mip,
    /// reusing `staging` and `px` across calls.
    pub fn luma(&self, gpu: &Gpu, area: [i32; 4], staging: &mut Option<((u32, u32), ID3D11Texture2D)>, px: &mut Vec<u8>) -> Option<f32> {
        let level = 3.min(self.levels - 1);
        let (lw, lh) = ((self.w >> level).max(1), (self.h >> level).max(1));
        let at = |v: i32, max: u32| ((v.max(0) as u32) >> level).min(max);
        let (left, top) = (at(area[0], lw - 1), at(area[1], lh - 1));
        let (right, bottom) = (at(area[2], lw).max(left + 1), at(area[3], lh).max(top + 1));
        let (w, h) = (right - left, bottom - top);
        if staging.as_ref().is_none_or(|s| s.0 != (w, h)) {
            *staging = gpu.staging(w, h).ok().map(|t| ((w, h), t));
        }
        let (_, tex) = staging.as_ref()?;
        let region = D3D11_BOX { left, top, front: 0, right, bottom, back: 1 };
        unsafe { gpu.ctx.CopySubresourceRegion(tex, 0, 0, 0, 0, &self.tex, level, Some(&region)) };
        gpu.read(tex, w, h, px).ok()?;
        Some(average_luma(px))
    }
}

pub fn average_luma(bgra: &[u8]) -> f32 {
    let (mut sum, mut n) = (0.0f32, 0u32);
    for p in bgra.chunks_exact(4) {
        sum += 0.0722 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.2126 * p[2] as f32;
        n += 1;
    }
    if n == 0 {
        0.0
    } else {
        sum / n as f32 / 255.0
    }
}

/// Premultiplied BGRA pixels prepared off the UI thread.
#[derive(Debug)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub pbgra: Vec<u8>,
}

impl Pixels {
    pub fn solid(w: u32, h: u32, bgra: [u8; 4]) -> Pixels {
        Pixels { w, h, pbgra: bgra.repeat((w * h) as usize) }
    }
}

/// How Windows places the wallpaper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Center,
    Tile,
    Stretch,
    Contain,
    Fill,
    Span,
}

/// WallpaperStyle and TileWallpaper as written by Settings > Personalization.
pub fn fit_from_registry(style: u32, tile: bool) -> Fit {
    match (style, tile) {
        (0, true) => Fit::Tile,
        (0, false) => Fit::Center,
        (2, _) => Fit::Stretch,
        (6, _) => Fit::Contain,
        (22, _) => Fit::Span,
        _ => Fit::Fill,
    }
}

/// Where an `iw` x `ih` image lands on a monitor given as (x, y, w, h): x, y, w, h.
pub fn placement(fit: Fit, iw: f32, ih: f32, mon: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (mx, my, mw, mh) = mon;
    let center = |w: f32, h: f32| (mx + (mw - w) / 2.0, my + (mh - h) / 2.0, w, h);
    match fit {
        Fit::Stretch => (mx, my, mw, mh),
        Fit::Center | Fit::Tile => center(iw, ih),
        Fit::Contain => {
            let s = (mw / iw).min(mh / ih);
            center(iw * s, ih * s)
        }
        Fit::Fill | Fit::Span => {
            let s = (mw / iw).max(mh / ih);
            center(iw * s, ih * s)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Wall {
    path: String,
    fit: Fit,
    /// The monitor, or the whole desktop for Span, the image is laid out on.
    area: RECT,
    bg: [u8; 4],
    /// Windows rewrites the same file when the picture changes, so its time is part of the identity.
    modified: Option<std::time::SystemTime>,
}

impl Wall {
    /// Changes whenever the picture behind `region` would.
    pub fn signature(&self, region: RECT) -> String {
        let a = self.area;
        format!(
            "{}|{:?}|{:?}|{},{},{},{}|{:?}|{},{},{},{}",
            self.path, self.fit, self.modified, a.left, a.top, a.right, a.bottom, self.bg, region.left, region.top, region.right, region.bottom
        )
    }
}

fn reg_string(key: &str, value: &str) -> Option<String> {
    let (k, v) = (HSTRING::from(key), HSTRING::from(value));
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &k, &v, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).ok().ok()?;
    }
    let n = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

/// The wallpaper behind `monitor`, read from the registry. IDesktopWallpaper is not used: it is
/// served by Explorer, which the notch should not have to wait on.
pub fn query(monitor: RECT) -> Wall {
    let desk = r"Control Panel\Desktop";
    let path = reg_string(desk, "WallPaper").unwrap_or_default();
    let style = reg_string(desk, "WallpaperStyle").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(10);
    let tile = reg_string(desk, "TileWallpaper").is_some_and(|v| v.trim() == "1");
    let fit = fit_from_registry(style, tile);
    let bg = reg_string(r"Control Panel\Colors", "Background")
        .and_then(|v| {
            let p: Vec<u8> = v.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (p.len() == 3).then(|| [p[2], p[1], p[0], 255])
        })
        .unwrap_or([0, 0, 0, 255]);
    let area = unsafe {
        if fit == Fit::Span {
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            RECT { left: x, top: y, right: x + GetSystemMetrics(SM_CXVIRTUALSCREEN), bottom: y + GetSystemMetrics(SM_CYVIRTUALSCREEN) }
        } else {
            let c = POINT { x: (monitor.left + monitor.right) / 2, y: (monitor.top + monitor.bottom) / 2 };
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST), &mut mi);
            mi.rcMonitor
        }
    };
    let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    Wall { path, fit, area, bg, modified }
}

/// The wallpaper under the screen rectangle `region`. Runs on a worker thread.
pub fn wallpaper(region: RECT, wall: &Wall) -> Pixels {
    let w = (region.right - region.left).max(1) as u32;
    let h = (region.bottom - region.top).max(1) as u32;
    let mut out = Pixels::solid(w, h, wall.bg);
    if !wall.path.is_empty() && draw_picture(region, wall, &mut out).is_none() {
        crate::log("glass: the wallpaper could not be read, using the desktop colour");
    }
    out
}

fn draw_picture(region: RECT, wall: &Wall, out: &mut Pixels) -> Option<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = wic
            .CreateDecoderFromFilename(&HSTRING::from(wall.path.as_str()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let source: IWICBitmapSource = crate::gfx::image::to_pbgra(&wic, &windows::core::Interface::cast(&frame).ok()?)?;
        let (mut iw, mut ih) = (0u32, 0u32);
        source.GetSize(&mut iw, &mut ih).ok()?;
        if iw == 0 || ih == 0 {
            return None;
        }
        let a = wall.area;
        let mon = (a.left as f32, a.top as f32, (a.right - a.left) as f32, (a.bottom - a.top) as f32);
        let places = if wall.fit == Fit::Tile {
            // Tiles start at the monitor's top-left corner, unscaled.
            let mut v = Vec::new();
            for y in (a.top..a.bottom).step_by(ih as usize) {
                for x in (a.left..a.right).step_by(iw as usize) {
                    v.push((x as f32, y as f32, iw as f32, ih as f32));
                }
            }
            v
        } else {
            vec![placement(wall.fit, iw as f32, ih as f32, mon)]
        };
        for (px, py, pw, ph) in places {
            let (px, py) = (px.round() as i32, py.round() as i32);
            let (pw, ph) = (pw.round().max(1.0) as u32, ph.round().max(1.0) as u32);
            // The part of the placed picture inside the wanted rectangle.
            let (x0, y0) = (px.max(region.left), py.max(region.top));
            let (x1, y1) = ((px + pw as i32).min(region.right), (py + ph as i32).min(region.bottom));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let scaled: IWICBitmapSource = if (pw, ph) == (iw, ih) {
                source.clone()
            } else {
                let scaler = wic.CreateBitmapScaler().ok()?;
                scaler.Initialize(&source, pw, ph, WICBitmapInterpolationModeFant).ok()?;
                windows::core::Interface::cast(&scaler).ok()?
            };
            let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
            let mut part = vec![0u8; (cw * ch * 4) as usize];
            let rect = WICRect { X: x0 - px, Y: y0 - py, Width: cw as i32, Height: ch as i32 };
            scaled.CopyPixels(&rect, cw * 4, &mut part).ok()?;
            let (dx, dy) = ((x0 - region.left) as u32, (y0 - region.top) as u32);
            for (row, src) in part.chunks_exact((cw * 4) as usize).enumerate() {
                let at = (((dy + row as u32) * out.w + dx) * 4) as usize;
                out.pbgra[at..at + src.len()].copy_from_slice(src);
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_covers_and_contain_fits() {
        let mon = (0.0, 0.0, 1920.0, 1080.0);
        let (x, y, w, h) = placement(Fit::Fill, 1000.0, 500.0, mon);
        assert!(w >= 1920.0 && h >= 1080.0);
        assert!((x + w / 2.0 - 960.0).abs() < 0.5 && (y + h / 2.0 - 540.0).abs() < 0.5);
        let (_, _, w, h) = placement(Fit::Contain, 1000.0, 1000.0, mon);
        assert!(w <= 1920.0 && (h - 1080.0).abs() < 0.5);
    }

    #[test]
    fn registry_styles() {
        assert_eq!(fit_from_registry(10, false), Fit::Fill);
        assert_eq!(fit_from_registry(22, false), Fit::Span);
        assert_eq!(fit_from_registry(0, true), Fit::Tile);
        assert_eq!(fit_from_registry(0, false), Fit::Center);
    }

    #[test]
    fn luma_runs_from_black_to_white() {
        assert_eq!(average_luma(&[0, 0, 0, 255]), 0.0);
        assert!((average_luma(&[255; 8]) - 1.0).abs() < 0.001);
    }
}
