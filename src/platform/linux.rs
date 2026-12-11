use winit::window::WindowAttributes;

/// Returns `true` when running inside a Wayland session.
pub fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

/// Applies Linux X11-specific window hints (ignored harmlessly on Wayland).
pub fn configure_window_attributes(attrs: WindowAttributes, is_toolbar: bool) -> WindowAttributes {
    if is_wayland_session() {
        return attrs;
    }

    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    let window_type = if is_toolbar {
        WindowType::Toolbar
    } else {
        WindowType::Utility
    };
    attrs.with_x11_window_type(vec![window_type])
}
