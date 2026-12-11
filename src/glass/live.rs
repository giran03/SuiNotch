//! Live Glass: DXGI Desktop Duplication of the rectangle behind the notch. The notch must be
//! excluded from capture before this runs, or it would refract itself.
//!
//! On a rotated screen the duplicated surface stays in the panel's own orientation while window
//! rectangles are in desktop orientation, so the region is found in surface space and turned upright.

use std::time::{Duration, Instant};

use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

use super::backdrop::Texture;
use super::gpu::Gpu;

const BACKOFF_SECS: [u64; 5] = [1, 2, 5, 10, 30];
const FINGERPRINT_SEED: u64 = 0xcbf2_9ce4_8422_2325;

/// Timer period for polling at `max_fps`, capped at 30 fps on battery.
pub fn poll_ms(on_battery: bool, max_fps: u32) -> u32 {
    let fps = max_fps.clamp(15, 60);
    let fps = if on_battery { fps.min(30) } else { fps };
    if fps >= 60 {
        15
    } else {
        1000 / fps
    }
}

/// How the panel is turned relative to the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    None,
    Quarter,
    Half,
    ThreeQuarter,
}

impl Turn {
    fn of(r: DXGI_MODE_ROTATION) -> Turn {
        match r {
            DXGI_MODE_ROTATION_ROTATE90 => Turn::Quarter,
            DXGI_MODE_ROTATION_ROTATE180 => Turn::Half,
            DXGI_MODE_ROTATION_ROTATE270 => Turn::ThreeQuarter,
            _ => Turn::None,
        }
    }

    /// Where the monitor-local desktop rectangle `r` lies on the surface of a monitor that is
    /// `w` x `h` on the desktop.
    fn to_surface(self, r: RECT, w: i32, h: i32) -> RECT {
        match self {
            Turn::None => r,
            Turn::Quarter => RECT { left: r.top, top: w - r.right, right: r.bottom, bottom: w - r.left },
            Turn::Half => RECT { left: w - r.right, top: h - r.bottom, right: w - r.left, bottom: h - r.top },
            Turn::ThreeQuarter => RECT { left: h - r.bottom, top: r.left, right: h - r.top, bottom: r.right },
        }
    }

    /// The surface pixel that shows desktop pixel (x, y) of a `w` x `h` crop.
    fn source_pixel(self, x: usize, y: usize, w: usize, h: usize) -> (usize, usize) {
        match self {
            Turn::None => (x, y),
            Turn::Quarter => (y, w - 1 - x),
            Turn::Half => (w - 1 - x, h - 1 - y),
            Turn::ThreeQuarter => (h - 1 - y, x),
        }
    }
}

/// Folds `bytes` into a running fingerprint, eight at a time (change detection only).
fn fingerprint(mut hash: u64, bytes: &[u8]) -> u64 {
    let step = |h: u64, v: u64| (h ^ v).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23);
    let mut words = bytes.chunks_exact(8);
    for w in &mut words {
        hash = step(hash, u64::from_le_bytes(w.try_into().unwrap_or_default()));
    }
    words.remainder().iter().fold(hash, |h, &b| step(h, u64::from(b)))
}

/// The part of `want` on the monitor, monitor-local, and where it lands in a picture of `want`.
fn crop(monitor: RECT, want: RECT) -> Option<(u32, u32, RECT)> {
    let on = RECT {
        left: want.left.max(monitor.left),
        top: want.top.max(monitor.top),
        right: want.right.min(monitor.right),
        bottom: want.bottom.min(monitor.bottom),
    };
    if on.right <= on.left || on.bottom <= on.top {
        return None;
    }
    let local = RECT { left: on.left - monitor.left, top: on.top - monitor.top, right: on.right - monitor.left, bottom: on.bottom - monitor.top };
    Some(((on.left - want.left) as u32, (on.top - want.top) as u32, local))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poll {
    Updated,
    Unchanged,
    /// Access was lost; drop the capture and try again later.
    Lost,
}

#[derive(Default)]
pub struct Backoff {
    failures: usize,
    next_try: Option<Instant>,
}

impl Backoff {
    pub fn ready(&self, now: Instant) -> bool {
        self.next_try.is_none_or(|t| now >= t)
    }

    pub fn failed(&mut self, now: Instant) {
        let secs = BACKOFF_SECS[self.failures.min(BACKOFF_SECS.len() - 1)];
        self.failures += 1;
        self.next_try = Some(now + Duration::from_secs(secs));
    }

    pub fn reset(&mut self) {
        *self = Backoff::default();
    }
}

pub struct Capture {
    dup: IDXGIOutputDuplication,
    monitor: RECT,
    want: RECT,
    turn: Turn,
    pub backdrop: Texture,
    /// False until the first frame has been copied; before that the picture is empty.
    pub filled: bool,
    last_frame: Option<ID3D11Texture2D>,
    probe: Option<((u32, u32), ID3D11Texture2D)>,
    seen: Option<u64>,
    pixels: Vec<u8>,
    upright: Vec<u8>,
    dirty_buf: Vec<RECT>,
    move_buf: Vec<DXGI_OUTDUPL_MOVE_RECT>,
}

impl Capture {
    /// A live picture of the screen rectangle `want` on `monitor`. None when duplication is not
    /// available, which includes the CPU driver.
    pub fn new(gpu: &Gpu, monitor: RECT, want: RECT) -> Option<Capture> {
        if !gpu.hardware {
            return None;
        }
        let backdrop = Texture::new(gpu, (want.right - want.left) as u32, (want.bottom - want.top) as u32).ok()?;
        unsafe {
            let dxgi: IDXGIDevice = gpu.d3d.cast().ok()?;
            let adapter = dxgi.GetAdapter().ok()?;
            let mut i = 0;
            while let Ok(output) = adapter.EnumOutputs(i) {
                i += 1;
                let Ok(desc) = output.GetDesc() else { continue };
                if desc.DesktopCoordinates != monitor {
                    continue;
                }
                let dup = output.cast::<IDXGIOutput1>().ok()?.DuplicateOutput(&gpu.d3d).ok()?;
                let turn = Turn::of(dup.GetDesc().Rotation);
                return Some(Capture { dup, monitor, want, turn, backdrop, filled: false, last_frame: None, probe: None, seen: None, pixels: Vec::new(), upright: Vec::new(), dirty_buf: Vec::new(), move_buf: Vec::new() });
            }
        }
        None
    }

    pub fn monitor(&self) -> RECT {
        self.monitor
    }

    /// Updates the captured sub-rectangle without recreating DXGI desktop duplication.
    pub fn retarget(&mut self, gpu: &Gpu, want: RECT) -> bool {
        if self.want == want {
            return false;
        }
        let nw = (want.right - want.left).max(1) as u32;
        let nh = (want.bottom - want.top).max(1) as u32;
        if nw != self.backdrop.w || nh != self.backdrop.h {
            if let Ok(tex) = Texture::new(gpu, nw, nh) {
                self.backdrop = tex;
            } else {
                return false;
            }
        }
        self.want = want;
        self.seen = None;
        if let Some(frame) = self.last_frame.clone() {
            if self.copy(gpu, &frame) {
                self.filled = true;
            }
        }
        true
    }

    fn cache_frame(&mut self, gpu: &Gpu, tex: &ID3D11Texture2D) {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { tex.GetDesc(&mut desc) };
        let needs_new = self.last_frame.as_ref().is_none_or(|f| {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            unsafe { f.GetDesc(&mut d) };
            d.Width != desc.Width || d.Height != desc.Height || d.Format != desc.Format
        });
        if needs_new {
            let cache_desc = D3D11_TEXTURE2D_DESC {
                Width: desc.Width,
                Height: desc.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: desc.Format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: 0,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut created = None;
            if unsafe { gpu.d3d.CreateTexture2D(&cache_desc, None, Some(&mut created)) }.is_ok() {
                self.last_frame = created;
            }
        }
        if let Some(dst) = self.last_frame.as_ref() {
            unsafe { gpu.ctx.CopyResource(dst, tex) };
        }
    }

    /// Takes the next desktop frame, if there is one, and copies what changed behind the notch.
    pub fn poll(&mut self, gpu: &Gpu) -> Poll {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        if let Err(e) = unsafe { self.dup.AcquireNextFrame(0, &mut info, &mut resource) } {
            return if e.code() == DXGI_ERROR_WAIT_TIMEOUT { Poll::Unchanged } else { Poll::Lost };
        }
        // The first frame is taken whatever it reports: it holds the whole screen. A frame with no
        // present time carries only pointer movement.
        let mut wanted = !self.filled || info.LastPresentTime != 0;
        if wanted && self.filled && info.TotalMetadataBufferSize > 0 {
            wanted = self.frame_intersects(&info);
        }
        let mut changed = false;
        if let Some(tex) = resource.and_then(|r| r.cast::<ID3D11Texture2D>().ok()) {
            if !self.filled || info.LastPresentTime != 0 {
                self.cache_frame(gpu, &tex);
            }
            if wanted {
                changed = self.copy(gpu, &tex);
            }
        }
        unsafe {
            let _ = self.dup.ReleaseFrame();
        }
        if changed {
            self.filled = true;
            Poll::Updated
        } else {
            Poll::Unchanged
        }
    }

    fn frame_intersects(&mut self, info: &DXGI_OUTDUPL_FRAME_INFO) -> bool {
        let Some((_, _, local)) = crop(self.monitor, self.want) else { return false };
        let (mw, mh) = (self.monitor.right - self.monitor.left, self.monitor.bottom - self.monitor.top);
        let side = self.turn.to_surface(local, mw, mh);
        let intersects = |r: &RECT| r.left < side.right && r.right > side.left && r.top < side.bottom && r.bottom > side.top;
        let move_sz = std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>() as u32;
        let rect_sz = std::mem::size_of::<RECT>() as u32;
        let max_moves = (info.TotalMetadataBufferSize / move_sz).max(1) as usize;
        if self.move_buf.len() < max_moves {
            self.move_buf.resize(max_moves, DXGI_OUTDUPL_MOVE_RECT::default());
        }
        let mut needed = 0u32;
        if unsafe { self.dup.GetFrameMoveRects((self.move_buf.len() * move_sz as usize) as u32, self.move_buf.as_mut_ptr(), &mut needed) }.is_err() {
            return true;
        }
        let move_count = (needed / move_sz) as usize;
        if self.move_buf[..move_count].iter().any(|m| intersects(&m.DestinationRect)) {
            return true;
        }
        let max_dirty = (info.TotalMetadataBufferSize / rect_sz).max(1) as usize;
        if self.dirty_buf.len() < max_dirty {
            self.dirty_buf.resize(max_dirty, RECT::default());
        }
        needed = 0;
        if unsafe { self.dup.GetFrameDirtyRects((self.dirty_buf.len() * rect_sz as usize) as u32, self.dirty_buf.as_mut_ptr(), &mut needed) }.is_err() {
            return true;
        }
        let dirty_count = (needed / rect_sz) as usize;
        self.dirty_buf[..dirty_count].iter().any(intersects)
    }

    /// Copies the crop into the backdrop when its pixels differ from last time. Windows also reports
    /// the notch's own redraws as changes although it is excluded from the picture, so without this
    /// comparison every redraw would cause the next one, for ever.
    fn copy(&mut self, gpu: &Gpu, tex: &ID3D11Texture2D) -> bool {
        let Some((dx, dy, local)) = crop(self.monitor, self.want) else { return false };
        let (mw, mh) = (self.monitor.right - self.monitor.left, self.monitor.bottom - self.monitor.top);
        let side = self.turn.to_surface(local, mw, mh);
        let (sw, sh) = ((side.right - side.left) as u32, (side.bottom - side.top) as u32);
        if self.probe.as_ref().is_none_or(|p| p.0 != (sw, sh)) {
            self.probe = gpu.staging(sw, sh).ok().map(|t| ((sw, sh), t));
            self.seen = None;
        }
        let Some((_, probe)) = self.probe.as_ref() else { return false };
        let region = D3D11_BOX { left: side.left as u32, top: side.top as u32, front: 0, right: side.right as u32, bottom: side.bottom as u32, back: 1 };
        unsafe { gpu.ctx.CopySubresourceRegion(probe, 0, 0, 0, 0, tex, 0, Some(&region)) };
        if gpu.read(probe, sw, sh, &mut self.pixels).is_err() {
            return false;
        }
        // Every fourth row is enough to notice a change.
        let hash = self.pixels.chunks_exact(sw as usize * 4).step_by(4).fold(FINGERPRINT_SEED, fingerprint);
        if self.seen == Some(hash) {
            return false;
        }
        self.seen = Some(hash);
        if self.turn == Turn::None {
            unsafe { gpu.ctx.CopySubresourceRegion(&self.backdrop.tex, 0, dx, dy, 0, tex, 0, Some(&region)) };
        } else {
            let (w, h) = ((local.right - local.left) as u32, (local.bottom - local.top) as u32);
            self.upright.resize((w * h * 4) as usize, 0);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let (sx, sy) = self.turn.source_pixel(x, y, w as usize, h as usize);
                    let (from, to) = ((sy * sw as usize + sx) * 4, (y * w as usize + x) * 4);
                    self.upright[to..to + 4].copy_from_slice(&self.pixels[from..from + 4]);
                }
            }
            let dst = D3D11_BOX { left: dx, top: dy, front: 0, right: dx + w, bottom: dy + h, back: 1 };
            unsafe { gpu.ctx.UpdateSubresource(&self.backdrop.tex, 0, Some(&dst), self.upright.as_ptr() as *const _, w * 4, 0) };
        }
        self.backdrop.update_mips(gpu);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cropping_clamps_to_the_monitor() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let (dx, dy, r) = crop(mon, RECT { left: -48, top: -48, right: 900, bottom: 400 }).unwrap();
        assert_eq!((dx, dy), (48, 48));
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 0, 900, 400));
        assert!(crop(mon, RECT { left: 2000, top: 0, right: 2100, bottom: 10 }).is_none());
    }

    #[test]
    fn rotated_pixels_stay_inside_the_surface_crop() {
        let (w, h) = (6, 4);
        for turn in [Turn::None, Turn::Quarter, Turn::Half, Turn::ThreeQuarter] {
            let side = turn.to_surface(RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }, w as i32, h as i32);
            let (sw, sh) = ((side.right - side.left) as usize, (side.bottom - side.top) as usize);
            let mut seen = std::collections::HashSet::new();
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = turn.source_pixel(x, y, w, h);
                    assert!(sx < sw && sy < sh, "{turn:?}");
                    seen.insert((sx, sy));
                }
            }
            assert_eq!(seen.len(), w * h, "{turn:?}");
        }
    }

    #[test]
    fn quarter_turn_follows_the_dxgi_mapping() {
        let s = Turn::Quarter.to_surface(RECT { left: 10, top: 20, right: 30, bottom: 50 }, 1080, 2560);
        assert_eq!((s.left, s.top, s.right, s.bottom), (20, 1050, 50, 1070));
    }

    #[test]
    fn retries_back_off_and_reset() {
        let t0 = Instant::now();
        let mut b = Backoff::default();
        assert!(b.ready(t0));
        b.failed(t0);
        assert!(!b.ready(t0 + Duration::from_millis(500)));
        assert!(b.ready(t0 + Duration::from_secs(1)));
        for _ in 0..8 {
            b.failed(t0);
        }
        assert!(!b.ready(t0 + Duration::from_secs(29)));
        b.reset();
        assert!(b.ready(t0));
    }

    #[test]
    #[ignore = "needs a graphics card and an unlocked desktop; the picture stays in memory"]
    fn duplication_fills_the_backdrop_on_the_graphics_device() {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
        use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
        let monitor = unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY), &mut mi);
            mi.rcMonitor
        };
        let gpu = Gpu::new(true).expect("graphics device");
        let centre = (monitor.left + monitor.right) / 2;
        let want = RECT { left: centre - 400, top: monitor.top - 48, right: centre + 400, bottom: monitor.top + 400 };
        let mut capture = Capture::new(&gpu, monitor, want).expect("desktop duplication");
        let started = Instant::now();
        while !capture.filled && started.elapsed() < Duration::from_secs(5) {
            assert_ne!(capture.poll(&gpu), Poll::Lost);
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(capture.filled, "no frame arrived");
        assert!(capture.backdrop.luma(&gpu, [0, 60, 800, 200], &mut None, &mut Vec::new()).is_some());
    }
}
