egui + wgpu epic pen fork
## Building & Running

### Windows
```powershell
cargo run --release
```
Uses `wgpu` DX12 (with Vulkan fallback) for native per-pixel DWM window transparency.

### Linux (X11 & Wayland)
```bash
cargo run --release
```
- Uses `wgpu` Vulkan (with GL fallback), `tray-icon` via pure-Rust D-Bus (`ksni`), and `rfd` via `xdg-portal`—no GTK3 or AppIndicator C development headers required.
- X11: Full support (click-through, positioning, global hotkeys, system tray). Requires an active compositor (Picom, KWin, Mutter, etc.) for transparent overlay rendering.
- Wayland: Transparent overlay, click-through, toolbar dragging, tray (`ksni`), and file dialogs work; Wayland blocks third-party global hotkeys (`global-hotkey`) and app-driven window positioning, so Pentab automatically falls back to toolbar & in-app shortcuts without failing.

## In-App Shortcuts (when Draw Mode is active)

- `Esc`: Return to Cursor (passthrough) mode (or cancel active text/shape)
- `1`–`9`: Switch tools (Cursor, Pen, Highlighter, Eraser, Line, Arrow, Rect, Ellipse, Text)
- `[` / `]`: Decrease / increase brush size
- `Ctrl+Z` / `Ctrl+Y` (or `Ctrl+Shift+Z`): Undo / Redo
- `Ctrl+Shift+X`: Clear canvas
