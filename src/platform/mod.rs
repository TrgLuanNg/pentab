pub mod hotkeys;
pub mod tray;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

use winit::window::{Window, WindowAttributes, WindowLevel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Canvas,
    Toolbar,
}


pub fn preferred_wgpu_backends() -> wgpu::Backends {
    if let Some(env_backends) = wgpu::Backends::from_env() {
        return env_backends;
    }
    #[cfg(target_os = "windows")]
    {
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN
    }
    #[cfg(target_os = "linux")]
    {
        wgpu::Backends::VULKAN | wgpu::Backends::GL
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        wgpu::Backends::PRIMARY
    }
}

/// Selects a non-sRGB 8-bit format (preferred by `egui-wgpu` and consistent
/// across transparent compositors) and the best transparency alpha mode.
pub fn pick_surface_format_and_alpha(
    caps: &wgpu::SurfaceCapabilities,
) -> (wgpu::TextureFormat, wgpu::CompositeAlphaMode) {
    let preferred_formats = [
        wgpu::TextureFormat::Bgra8Unorm,
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ];

    let format = preferred_formats
        .iter()
        .copied()
        .find(|f| caps.formats.contains(f))
        .unwrap_or(caps.formats[0]);

    let alpha_priority = [
        wgpu::CompositeAlphaMode::PreMultiplied,
        wgpu::CompositeAlphaMode::PostMultiplied,
        wgpu::CompositeAlphaMode::Inherit,
        wgpu::CompositeAlphaMode::Auto,
    ];

    let alpha_mode = alpha_priority
        .iter()
        .copied()
        .find(|m| caps.alpha_modes.contains(m))
        .unwrap_or(caps.alpha_modes[0]);

    (format, alpha_mode)
}

/// Builds cross-platform `WindowAttributes` for either the transparent overlay
/// canvas or the floating toolbar.
pub fn build_window_attributes(kind: WindowKind, title: &str) -> WindowAttributes {
    let mut attrs = Window::default_attributes()
        .with_title(title)
        .with_transparent(true)
        .with_decorations(false)
        .with_window_level(WindowLevel::AlwaysOnTop);

    if kind == WindowKind::Toolbar {
        attrs = attrs.with_resizable(false);
    }

    #[cfg(target_os = "windows")]
    {
        let _ = kind;
        attrs = windows::configure_window_attributes(attrs);
    }

    #[cfg(target_os = "linux")]
    {
        attrs = linux::configure_window_attributes(attrs, kind == WindowKind::Toolbar);
    }

    attrs
}

/// Returns whether the current session is Linux Wayland.
pub fn is_wayland() -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::is_wayland_session()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Applies outer window position on platforms that permit app-driven placement.
pub fn try_set_outer_position(window: &Window, x: i32, y: i32) {
    if is_wayland() {
        return;
    }
    window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
}
