//! D3D11 device on the adapter of the primary monitor, the shaders, and the two surfaces:
//! a flip-model swap chain and an offscreen texture.

use std::ffi::c_void;

use windows::Win32::Foundation::{DXGI_STATUS_OCCLUDED, HMODULE, HWND, POINT};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BUFFER_DESC,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, D3D11CreateDevice, ID3D11Buffer,
    ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11Query, ID3D11RenderTargetView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_MODE_DESC, DXGI_RATIONAL,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_FEATURE_PRESENT_ALLOW_TEARING,
    DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT, DXGI_PRESENT_ALLOW_TEARING, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH,
    DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter1, IDXGIFactory2, IDXGIFactory5, IDXGIOutput,
    IDXGISwapChain1,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::core::{BOOL, Interface, PCSTR, s};

use super::{BenchError, Context, window};
use crate::options::Load;

/// The shaders. The heavy pixel shader runs `loops` iterations per pixel. Its result changes
/// the color a little, so the compiler cannot remove the loop. The picture is a dark, slowly
/// moving gradient: it changes every frame (so the capture copies every frame) and it does
/// not flash.
const SHADERS: &str = r"
cbuffer Frame : register(b0) { float time; uint loops; float2 size; };

float4 vs_main(uint id : SV_VertexID) : SV_Position {
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
}

float3 base(float2 uv) {
    return float3(0.10 + 0.08 * sin(time * 0.7 + uv.x * 3.0),
                  0.12 + 0.06 * sin(time * 0.5 + uv.y * 2.0),
                  0.18);
}

float4 ps_light(float4 pos : SV_Position) : SV_Target {
    return float4(base(pos.xy / size), 1);
}

float4 ps_heavy(float4 pos : SV_Position) : SV_Target {
    float2 uv = pos.xy / size;
    float2 z = uv * 2.0 - 1.0;
    float acc = 0;
    [loop] for (uint i = 0; i < loops; ++i) {
        z = float2(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) * 0.5
            + float2(sin(time + i * 0.01), cos(time)) * 0.1;
        acc += dot(z, z);
    }
    return float4(base(uv) + 0.02 * frac(acc), 1);
}
";

/// Swap chain buffers (flip model needs at least 2).
const BUFFERS: u32 = 2;
/// Frames in flight on the offscreen surface, like a swap chain with a latency of 3.
const OFFSCREEN_IN_FLIGHT: usize = 3;

/// The constant buffer, 16 bytes.
#[repr(C)]
struct FrameConstants {
    time: f32,
    loops: u32,
    size: [f32; 2],
}

/// Device, context, shaders and the primary output.
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub factory: IDXGIFactory2,
    pub output: IDXGIOutput,
    pub adapter_name: String,
    pub tearing_supported: bool,
    vs: ID3D11VertexShader,
    ps_heavy: ID3D11PixelShader,
    ps_light: ID3D11PixelShader,
    constants: ID3D11Buffer,
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob, BenchError> {
    let mut code = None;
    let mut errors = None;
    // SAFETY: the source pointer and length describe SHADERS; the out pointers are valid.
    let result = unsafe {
        D3DCompile(
            SHADERS.as_ptr() as *const c_void,
            SHADERS.len(),
            s!("fn8-bench.hlsl"),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = result {
        let detail = errors
            .map(|blob: ID3DBlob| String::from_utf8_lossy(blob_bytes(&blob)).into_owned())
            .unwrap_or_else(|| e.to_string());
        return Err(BenchError::Shader(detail));
    }
    code.ok_or_else(|| BenchError::Shader("D3DCompile returned no code".into()))
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: the blob owns GetBufferSize bytes at GetBufferPointer while it lives.
    unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
    }
}

/// The adapter and output that show the primary monitor.
fn primary_output(factory: &IDXGIFactory2) -> Result<(IDXGIAdapter1, IDXGIOutput), BenchError> {
    // SAFETY: plain DXGI enumeration; it ends with DXGI_ERROR_NOT_FOUND.
    unsafe {
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut a = 0;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if output.GetDesc().ctx("IDXGIOutput::GetDesc")?.Monitor == primary {
                    return Ok((adapter, output));
                }
                o += 1;
            }
            a += 1;
        }
    }
    Err(BenchError::Unsupported(
        "no DXGI output shows the primary monitor".into(),
    ))
}

impl Gpu {
    /// Creates the device on the adapter of the primary monitor and compiles the shaders.
    pub fn new() -> Result<Gpu, BenchError> {
        // SAFETY: every call gets valid arguments and out pointers.
        unsafe {
            let factory: IDXGIFactory2 =
                CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ctx("CreateDXGIFactory2")?;
            let (adapter, output) = primary_output(&factory)?;
            let desc = adapter.GetDesc1().ctx("IDXGIAdapter1::GetDesc1")?;
            let name_len = desc
                .Description
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(desc.Description.len());
            let adapter_name = String::from_utf16_lossy(&desc.Description[..name_len]);

            let mut allow = BOOL(0);
            let tearing_supported = factory
                .cast::<IDXGIFactory5>()
                .and_then(|f5| {
                    f5.CheckFeatureSupport(
                        DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                        &mut allow as *mut BOOL as *mut c_void,
                        size_of::<BOOL>() as u32,
                    )
                })
                .is_ok()
                && allow.as_bool();

            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .ctx("D3D11CreateDevice")?;
            let device: ID3D11Device =
                device.ok_or_else(|| BenchError::Unsupported("no D3D11 device".into()))?;
            let context: ID3D11DeviceContext =
                context.ok_or_else(|| BenchError::Unsupported("no D3D11 context".into()))?;

            let vs_code = compile(s!("vs_main"), s!("vs_5_0"))?;
            let heavy_code = compile(s!("ps_heavy"), s!("ps_5_0"))?;
            let light_code = compile(s!("ps_light"), s!("ps_5_0"))?;
            let mut vs = None;
            device
                .CreateVertexShader(blob_bytes(&vs_code), None, Some(&mut vs))
                .ctx("CreateVertexShader")?;
            let mut ps_heavy = None;
            device
                .CreatePixelShader(blob_bytes(&heavy_code), None, Some(&mut ps_heavy))
                .ctx("CreatePixelShader")?;
            let mut ps_light = None;
            device
                .CreatePixelShader(blob_bytes(&light_code), None, Some(&mut ps_light))
                .ctx("CreatePixelShader")?;
            let mut constants = None;
            device
                .CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: size_of::<FrameConstants>() as u32,
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                        ..Default::default()
                    },
                    None,
                    Some(&mut constants),
                )
                .ctx("CreateBuffer")?;
            let missing = || BenchError::Unsupported("D3D11 returned no object".into());
            Ok(Gpu {
                device,
                context,
                factory,
                output,
                adapter_name,
                tearing_supported,
                vs: vs.ok_or_else(missing)?,
                ps_heavy: ps_heavy.ok_or_else(missing)?,
                ps_light: ps_light.ok_or_else(missing)?,
                constants: constants.ok_or_else(missing)?,
            })
        }
    }

    /// Draws one full-screen frame into `rtv`.
    pub fn draw(
        &self,
        rtv: &ID3D11RenderTargetView,
        size: (u32, u32),
        load: Load,
        loops: u32,
        time: f32,
    ) {
        let constants = FrameConstants {
            time,
            loops,
            size: [size.0 as f32, size.1 as f32],
        };
        let ps = match load {
            Load::Heavy => &self.ps_heavy,
            Load::Light => &self.ps_light,
        };
        // SAFETY: all objects belong to this device; the constant data is 16 valid bytes.
        unsafe {
            self.context.UpdateSubresource(
                &self.constants,
                0,
                None,
                &constants as *const FrameConstants as *const c_void,
                0,
                0,
            );
            self.context
                .OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            self.context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: size.0 as f32,
                Height: size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(ps, None);
            self.context
                .PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            self.context.Draw(3, 0);
        }
    }

    fn render_target_view(
        &self,
        texture: &ID3D11Texture2D,
    ) -> Result<ID3D11RenderTargetView, BenchError> {
        let mut rtv = None;
        // SAFETY: `texture` is a render target of this device.
        unsafe {
            self.device
                .CreateRenderTargetView(texture, None, Some(&mut rtv))
                .ctx("CreateRenderTargetView")?;
        }
        rtv.ok_or_else(|| BenchError::Unsupported("no render target view".into()))
    }
}

/// A flip-model swap chain on a window.
pub struct SwapSurface {
    pub swap_chain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    pub size: (u32, u32),
    flags: DXGI_SWAP_CHAIN_FLAG,
    present_flags: DXGI_PRESENT,
}

impl SwapSurface {
    /// A `DXGI_SWAP_EFFECT_FLIP_DISCARD` swap chain of `size` on `hwnd`. `exclusive` adds
    /// `ALLOW_MODE_SWITCH`. With tearing support, the swap chain allows tearing.
    pub fn new(
        gpu: &Gpu,
        hwnd: HWND,
        size: (u32, u32),
        exclusive: bool,
    ) -> Result<SwapSurface, BenchError> {
        let mut flags = DXGI_SWAP_CHAIN_FLAG(0);
        if gpu.tearing_supported {
            flags |= DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING;
        }
        if exclusive {
            flags |= DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH;
        }
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: BUFFERS,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            Flags: flags.0 as u32,
            ..Default::default()
        };
        // SAFETY: `desc` is valid; `hwnd` is our live window; the device is a D3D11 device.
        let swap_chain = unsafe {
            let swap_chain = gpu
                .factory
                .CreateSwapChainForHwnd(&gpu.device, hwnd, &desc, None, None)
                .ctx("CreateSwapChainForHwnd")?;
            gpu.factory
                .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)
                .ctx("MakeWindowAssociation")?;
            swap_chain
        };
        // Tearing is not allowed in exclusive fullscreen; sync interval 0 does not wait there.
        let present_flags = if gpu.tearing_supported && !exclusive {
            DXGI_PRESENT_ALLOW_TEARING
        } else {
            DXGI_PRESENT(0)
        };
        let mut surface = SwapSurface {
            swap_chain,
            rtv: None,
            size,
            flags,
            present_flags,
        };
        surface.rtv = Some(surface.back_buffer_view(gpu)?);
        Ok(surface)
    }

    /// True when `Present` uses `DXGI_PRESENT_ALLOW_TEARING`.
    pub fn tearing(&self) -> bool {
        self.present_flags == DXGI_PRESENT_ALLOW_TEARING
    }

    fn back_buffer_view(&self, gpu: &Gpu) -> Result<ID3D11RenderTargetView, BenchError> {
        // SAFETY: buffer 0 of a flip-model swap chain is its current back buffer.
        let buffer: ID3D11Texture2D =
            unsafe { self.swap_chain.GetBuffer(0) }.ctx("IDXGISwapChain::GetBuffer")?;
        gpu.render_target_view(&buffer)
    }

    /// Goes to exclusive fullscreen on the primary output in the mode closest to `size` at
    /// `refresh_hz`, and resizes the buffers to the mode.
    pub fn enter_exclusive(
        &mut self,
        gpu: &Gpu,
        size: (u32, u32),
        refresh_hz: u32,
    ) -> Result<(), BenchError> {
        let wanted = DXGI_MODE_DESC {
            Width: size.0,
            Height: size.1,
            RefreshRate: DXGI_RATIONAL {
                Numerator: refresh_hz,
                Denominator: u32::from(refresh_hz > 0),
            },
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            ..Default::default()
        };
        let mut mode = DXGI_MODE_DESC::default();
        // SAFETY: valid mode descriptions; the output belongs to the device's adapter. The
        // render target view is released before ResizeBuffers, as DXGI requires.
        unsafe {
            gpu.output
                .FindClosestMatchingMode(&wanted, &mut mode, &gpu.device)
                .ctx("FindClosestMatchingMode")?;
            self.swap_chain
                .ResizeTarget(&mode)
                .ctx("IDXGISwapChain::ResizeTarget")?;
            self.swap_chain
                .SetFullscreenState(true, &gpu.output)
                .ctx("SetFullscreenState(TRUE)")?;
            window::pump();
            self.rtv = None;
            gpu.context.OMSetRenderTargets(None, None);
            self.swap_chain
                .ResizeBuffers(0, mode.Width, mode.Height, DXGI_FORMAT_UNKNOWN, self.flags)
                .ctx("IDXGISwapChain::ResizeBuffers")?;
        }
        self.size = (mode.Width, mode.Height);
        self.rtv = Some(self.back_buffer_view(gpu)?);
        Ok(())
    }

    /// True while the swap chain is in exclusive fullscreen.
    pub fn is_fullscreen(&self) -> bool {
        let mut fullscreen = BOOL(0);
        // SAFETY: the out pointer is valid; the target output is not requested.
        let ok = unsafe {
            self.swap_chain
                .GetFullscreenState(Some(&mut fullscreen), None)
        };
        ok.is_ok() && fullscreen.as_bool()
    }

    /// Draws a frame and presents it with sync interval 0. Returns true when the window
    /// was occluded (nothing shown).
    pub fn frame(&self, gpu: &Gpu, load: Load, loops: u32, time: f32) -> Result<bool, BenchError> {
        if let Some(rtv) = &self.rtv {
            gpu.draw(rtv, self.size, load, loops, time);
        }
        // SAFETY: a plain present of our swap chain.
        let hr = unsafe { self.swap_chain.Present(0, self.present_flags) };
        hr.ok().ctx("IDXGISwapChain::Present")?;
        Ok(hr == DXGI_STATUS_OCCLUDED)
    }
}

/// A render target texture with no window. Each frame ends with an event query, and a
/// frame waits until the frame 3 before it finished, like a swap chain.
pub struct OffscreenSurface {
    rtv: ID3D11RenderTargetView,
    pub size: (u32, u32),
    queries: Vec<ID3D11Query>,
    frame: usize,
}

impl OffscreenSurface {
    /// A `size` BGRA render target.
    pub fn new(gpu: &Gpu, size: (u32, u32)) -> Result<OffscreenSurface, BenchError> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let mut texture = None;
        let mut queries = Vec::with_capacity(OFFSCREEN_IN_FLIGHT);
        // SAFETY: valid descriptions and out pointers.
        unsafe {
            gpu.device
                .CreateTexture2D(&desc, None, Some(&mut texture))
                .ctx("CreateTexture2D")?;
            for _ in 0..OFFSCREEN_IN_FLIGHT {
                let mut query = None;
                gpu.device
                    .CreateQuery(
                        &D3D11_QUERY_DESC {
                            Query: D3D11_QUERY_EVENT,
                            MiscFlags: 0,
                        },
                        Some(&mut query),
                    )
                    .ctx("CreateQuery")?;
                queries.push(query.ok_or_else(|| BenchError::Unsupported("no query".into()))?);
            }
        }
        let texture: ID3D11Texture2D =
            texture.ok_or_else(|| BenchError::Unsupported("no texture".into()))?;
        Ok(OffscreenSurface {
            rtv: gpu.render_target_view(&texture)?,
            size,
            queries,
            frame: 0,
        })
    }

    /// Draws a frame, ends it with an event query and waits for the oldest frame in flight.
    pub fn frame(
        &mut self,
        gpu: &Gpu,
        load: Load,
        loops: u32,
        time: f32,
    ) -> Result<(), BenchError> {
        gpu.draw(&self.rtv, self.size, load, loops, time);
        let slot = self.frame % OFFSCREEN_IN_FLIGHT;
        // SAFETY: the queries belong to this device; `done` is a valid BOOL for an event query.
        unsafe {
            gpu.context.End(&self.queries[slot]);
            gpu.context.Flush();
            self.frame += 1;
            if self.frame >= OFFSCREEN_IN_FLIGHT {
                let oldest = &self.queries[self.frame % OFFSCREEN_IN_FLIGHT];
                loop {
                    let mut done = BOOL(0);
                    gpu.context
                        .GetData(
                            oldest,
                            Some(&mut done as *mut BOOL as *mut c_void),
                            size_of::<BOOL>() as u32,
                            0,
                        )
                        .ctx("ID3D11DeviceContext::GetData")?;
                    if done.as_bool() {
                        break;
                    }
                    // Spin: yielding can lose a whole scheduler quantum (15.6 ms) when
                    // other threads wait for the CPU, and that would show up as frame time.
                    std::hint::spin_loop();
                }
            }
        }
        Ok(())
    }
}
