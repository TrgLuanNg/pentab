pub mod canvas_renderer;
pub mod egui_renderer;
pub mod tessellator;

use std::sync::Arc;
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;

use crate::platform::{pick_surface_format_and_alpha, preferred_wgpu_backends};

pub struct WgpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl WgpuContext {
    pub async fn new(display: OwnedDisplayHandle, probe_window: Arc<Window>) -> (Self, WindowSurface) {
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display));
        desc.backends = preferred_wgpu_backends();

        let instance = wgpu::Instance::new(desc);
        let surface = instance
            .create_surface(probe_window.clone())
            .expect("create initial wgpu surface");

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: true,
            })
            .await
            .expect("find compatible GPU adapter");

        let info = adapter.get_info();
        log::info!("wgpu adapter: {} ({:?})", info.name, info.backend);

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .expect("create wgpu device");

        let caps = surface.get_capabilities(&adapter);
        let (format, alpha_mode) = pick_surface_format_and_alpha(&caps);
        log::info!("surface format: {format:?}, alpha_mode: {alpha_mode:?}");

        let size = probe_window.inner_size();
        let mut window_surface = WindowSurface {
            surface,
            format,
            alpha_mode,
            width: size.width.max(1),
            height: size.height.max(1),
        };
        window_surface.configure(&device);

        (
            Self {
                instance,
                adapter,
                device,
                queue,
            },
            window_surface,
        )
    }

    pub fn create_window_surface(&self, window: Arc<Window>) -> WindowSurface {
        let surface = self
            .instance
            .create_surface(window.clone())
            .expect("create wgpu surface for window");
        let caps = surface.get_capabilities(&self.adapter);
        let (format, alpha_mode) = pick_surface_format_and_alpha(&caps);
        let size = window.inner_size();
        let mut ws = WindowSurface {
            surface,
            format,
            alpha_mode,
            width: size.width.max(1),
            height: size.height.max(1),
        };
        ws.configure(&self.device);
        ws
    }
}

pub struct WindowSurface {
    pub surface: wgpu::Surface<'static>,
    pub format: wgpu::TextureFormat,
    pub alpha_mode: wgpu::CompositeAlphaMode,
    pub width: u32,
    pub height: u32,
}

impl WindowSurface {
    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        self.configure(device);
    }

    pub fn configure(&mut self, device: &wgpu::Device) {
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: self.format,
            width: self.width.max(1),
            height: self.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: self.alpha_mode,
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        self.surface.configure(device, &config);
    }

    pub fn acquire_frame(&mut self, device: &wgpu::Device) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => Some(frame),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.configure(device);
                Some(frame)
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.configure(device);
                None
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => None,
            wgpu::CurrentSurfaceTexture::Validation => {
                log::error!("Surface validation error during get_current_texture");
                None
            }
        }
    }
}
