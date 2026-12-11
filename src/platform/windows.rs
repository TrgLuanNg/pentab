use winit::window::WindowAttributes;

/// Applies Windows-specific attributes so the overlay and floating toolbar
/// stay out of the Windows taskbar.
pub fn configure_window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    attrs.with_skip_taskbar(true)
}
