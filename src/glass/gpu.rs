//! The liquid-glass pass (`glass.hlsl`): one draw call for every capsule, into an offscreen
//! texture that is read back, so the notch can stay a layered window drawn by Direct2D.

use windows::core::{Error, Result};
use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use super::backdrop::Texture;

pub const MAX_SHAPES: usize = 32;

static VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vs_main.cso"));
static PS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ps_main.cso"));

/// Mirrors `cbuffer Params` in glass.hlsl (16-byte rows). Lengths are in pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub view_size: [f32; 2],
    pub tex_origin: [f32; 2],
    pub tex_size: [f32; 2],
    pub ior: f32,
    pub thickness: f32,
    pub bezel: f32,
    pub dispersion: f32,
    pub frost: f32,
    pub rim: f32,
    pub tint: [f32; 4],
    pub light: [f32; 2],
    pub saturation: f32,
    pub smooth_k: f32,
    pub shadow: f32,
    pub count: f32,
    pub solid: f32,
    /// How far past the glass its shadow fades out.
    pub shadow_reach: f32,
    /// Texture-coordinate box that holds real picture: min u, min v, max u, max v.
    pub valid: [f32; 4],
    pub reflection: f32,
    pub grain: f32,
    /// 1 adds colour fringing on a capsule as it swells under the pointer.
    pub prism: f32,
    pub _pad: f32,
    /// A dip pressed into the glass: centre x, y and radius, strength.
    pub press: [f32; 4],
    /// Second gradient tint, alpha 1 while a gradient is on.
    pub tint2: [f32; 4],
    pub grad_dir: [f32; 2],
    pub _pad2: [f32; 2],
    pub shapes: [[f32; 4]; MAX_SHAPES],
    pub shape_p: [[f32; 4]; MAX_SHAPES],
}

impl Default for Params {
    fn default() -> Self {
        // All zeroes is a valid value for a struct of floats.
        Params {
            view_size: [1.0, 1.0],
            tex_origin: [0.0; 2],
            tex_size: [1.0, 1.0],
            ior: 1.5,
            thickness: 24.0,
            bezel: 18.0,
            dispersion: 0.02,
            frost: 2.0,
            rim: 0.7,
            tint: [0.0; 4],
            light: [0.0, -1.0],
            saturation: 1.4,
            smooth_k: 8.0,
            shadow: 0.0,
            count: 0.0,
            solid: 0.0,
            shadow_reach: 19.0,
            valid: [0.0, 0.0, 1.0, 1.0],
            reflection: 1.0,
            grain: 0.0,
            prism: 0.0,
            _pad: 0.0,
            press: [0.0; 4],
            tint2: [0.0; 4],
            grad_dir: [1.0, 0.0],
            _pad2: [0.0; 2],
            shapes: [[0.0; 4]; MAX_SHAPES],
            shape_p: [[0.0; 4]; MAX_SHAPES],
        }
    }
}

impl Params {
    /// Fills the optics; `scale` converts DIPs to pixels.
    pub fn set_optics(&mut self, g: &super::Optics, scale: f32, light_deg: f32) {
        self.ior = g.ior;
        self.dispersion = g.dispersion;
        self.frost = g.frost;
        self.rim = g.rim;
        self.saturation = g.saturation;
        self.thickness = g.thickness * scale;
        self.bezel = g.bezel * scale;
        self.smooth_k = g.smooth_k * scale;
        self.solid = if g.solid { 1.0 } else { 0.0 };
        self.reflection = g.reflection;
        self.grain = g.grain;
        self.tint = [g.tint.0, g.tint.1, g.tint.2, g.tint.3];
        self.tint2 = g.tint2.map_or([0.0; 4], |c| [c.0, c.1, c.2, 1.0]);
        let grad = g.grad_angle.to_radians();
        self.grad_dir = [grad.cos(), grad.sin()];
        // 0 degrees is light from the top; screen y points down.
        let light = light_deg.to_radians();
        self.light = [light.sin(), -light.cos()];
    }

    /// Adds a capsule in pixels. `lift` scales its thickness; `flare` above zero joins it to the
    /// window's top edge with curved shoulders of that radius.
    pub fn push_shape(&mut self, rect: [f32; 4], radius: f32, lift: f32, flare: f32) {
        let i = self.count as usize;
        if i >= MAX_SHAPES || rect[2] <= 0.0 || rect[3] <= 0.0 {
            return;
        }
        self.shapes[i] = rect;
        self.shape_p[i] = [radius, lift, flare, -1.0];
        self.count += 1.0;
    }
}

pub fn texture_desc(w: u32, h: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w.max(1),
        Height: h.max(1),
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: 0,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

fn failed() -> Error {
    Error::from(E_FAIL)
}

struct Target {
    w: u32,
    h: u32,
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    staging: ID3D11Texture2D,
}

pub struct Gpu {
    pub d3d: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    /// Drawing on the graphics card rather than the CPU driver; live capture needs it.
    pub hardware: bool,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cb: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    target: Option<Target>,
}

impl Gpu {
    /// The CPU driver (WARP) costs about a megabyte and starts at once; the graphics driver costs
    /// tens of megabytes, so it is used only for live capture.
    pub fn new(hardware: bool) -> Result<Gpu> {
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
        let driver = if hardware { D3D_DRIVER_TYPE_HARDWARE } else { D3D_DRIVER_TYPE_WARP };
        unsafe {
            let (mut d3d, mut ctx) = (None, None);
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut ctx),
            )?;
            let (d3d, ctx) = (d3d.ok_or_else(failed)?, ctx.ok_or_else(failed)?);
            let mut vs = None;
            d3d.CreateVertexShader(VS, None, Some(&mut vs))?;
            let mut ps = None;
            d3d.CreatePixelShader(PS, None, Some(&mut ps))?;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<Params>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            let mut cb = None;
            d3d.CreateBuffer(&desc, None, Some(&mut cb))?;
            let sd = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            d3d.CreateSamplerState(&sd, Some(&mut sampler))?;
            Ok(Gpu {
                vs: vs.ok_or_else(failed)?,
                ps: ps.ok_or_else(failed)?,
                cb: cb.ok_or_else(failed)?,
                sampler: sampler.ok_or_else(failed)?,
                d3d,
                ctx,
                hardware,
                target: None,
            })
        }
    }

    /// A CPU-readable texture of this size.
    pub fn staging(&self, w: u32, h: u32) -> Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..texture_desc(w, h) };
        let mut tex = None;
        unsafe { self.d3d.CreateTexture2D(&desc, None, Some(&mut tex))? };
        tex.ok_or_else(failed)
    }

    /// Reads the top-left `w` x `h` of a staging texture as tightly packed rows.
    pub fn read(&self, staging: &ID3D11Texture2D, w: u32, h: u32, out: &mut Vec<u8>) -> Result<()> {
        let row = w as usize * 4;
        out.resize(row * h as usize, 0);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            for (y, dst) in out.chunks_exact_mut(row).enumerate() {
                let src = std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), row);
                dst.copy_from_slice(src);
            }
            self.ctx.Unmap(staging, 0);
        }
        Ok(())
    }

    fn target(&mut self, w: u32, h: u32) -> Result<&Target> {
        if self.target.as_ref().is_none_or(|t| t.w < w || t.h < h) {
            // Grown with room to spare, so a morphing notch does not reallocate every frame.
            let (old_w, old_h) = self.target.as_ref().map_or((0, 0), |t| (t.w, t.h));
            let (tw, th) = (w.max(old_w).div_ceil(128) * 128, h.max(old_h).div_ceil(64) * 64);
            let desc = D3D11_TEXTURE2D_DESC { BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..texture_desc(tw, th) };
            let (mut tex, mut rtv) = (None, None);
            unsafe {
                self.d3d.CreateTexture2D(&desc, None, Some(&mut tex))?;
                let tex_ref = tex.as_ref().ok_or_else(failed)?;
                self.d3d.CreateRenderTargetView(tex_ref, None, Some(&mut rtv))?;
            }
            let staging = self.staging(tw, th)?;
            self.target = Some(Target { w: tw, h: th, tex: tex.ok_or_else(failed)?, rtv: rtv.ok_or_else(failed)?, staging });
        }
        self.target.as_ref().ok_or_else(failed)
    }

    /// Shades the glass over `backdrop` and returns `w` x `h` premultiplied BGRA pixels in `out`.
    pub fn render(&mut self, params: &Params, backdrop: &Texture, w: u32, h: u32, out: &mut Vec<u8>) -> Result<()> {
        let mut p = *params;
        p.view_size = [w as f32, h as f32];
        let (rtv, tex, staging) = {
            let t = self.target(w, h)?;
            (t.rtv.clone(), t.tex.clone(), t.staging.clone())
        };
        let ctx = &self.ctx;
        unsafe {
            ctx.UpdateSubresource(&self.cb, 0, None, &p as *const Params as *const _, 0, 0);
            ctx.ClearRenderTargetView(&rtv, &[0.0; 4]);
            let vp = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0 };
            ctx.RSSetViewports(Some(&[vp]));
            ctx.OMSetRenderTargets(Some(&[Some(rtv)]), None);
            ctx.OMSetBlendState(None, None, 0xffff_ffff);
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vs, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            ctx.PSSetShader(&self.ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(backdrop.srv.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            // Capsules are quads that overlap where they are close; each pixel shades the whole merged
            // field, so drawing one twice gives the same result.
            ctx.Draw(6 * p.count as u32, 0);
            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.OMSetRenderTargets(None, None);
            let region = D3D11_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            ctx.CopySubresourceRegion(&staging, 0, 0, 0, 0, &tex, 0, Some(&region));
        }
        self.read(&staging, w, h, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_layout_matches_cbuffer() {
        assert_eq!(std::mem::size_of::<Params>(), 11 * 16 + 64 * 16);
        assert_eq!(std::mem::offset_of!(Params, valid) % 16, 0);
        assert_eq!(std::mem::offset_of!(Params, press) % 16, 0);
        assert_eq!(std::mem::offset_of!(Params, tint2) % 16, 0);
        assert_eq!(std::mem::offset_of!(Params, shapes) % 16, 0);
    }

    #[test]
    fn shapes_cap_at_the_shaders_limit() {
        let mut p = Params::default();
        for _ in 0..40 {
            p.push_shape([0.0, 0.0, 10.0, 10.0], 4.0, 1.0, 0.0);
        }
        assert_eq!(p.count as usize, MAX_SHAPES);
    }

    #[test]
    fn the_cpu_driver_draws_opaque_glass_inside_a_capsule_and_nothing_outside() {
        let mut gpu = Gpu::new(false).expect("WARP device");
        let backdrop = Texture::solid(&gpu, 256, 128, [200, 120, 40, 255]).expect("backdrop");
        let mut p = Params { tex_size: [256.0, 128.0], ..Params::default() };
        p.push_shape([20.0, 10.0, 160.0, 60.0], 20.0, 1.0, 0.0);
        let mut out = Vec::new();
        gpu.render(&p, &backdrop, 200, 100, &mut out).expect("render");
        let alpha = |x: usize, y: usize| out[(y * 200 + x) * 4 + 3];
        assert_eq!(alpha(100, 40), 255);
        assert_eq!(alpha(2, 95), 0);
        // The flat centre shows the backdrop's colour (blue is the strongest channel here).
        let centre = (40 * 200 + 100) * 4;
        assert!(out[centre] > out[centre + 2]);
    }
}
