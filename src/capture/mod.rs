use std::borrow::Cow;

use image::{Rgba, RgbaImage};
use xcap::Monitor;

use crate::canvas::tools::BoardMode;

/// Captures the active monitor background (or solid board color) and composites
/// the annotation `canvas_texture` on top.
pub fn capture_annotated_image(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    canvas_texture: &wgpu::Texture,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    board_mode: BoardMode,
    monitor_origin: (i32, i32),
) -> Result<RgbaImage, String> {
    let (width, height) = size;
    let overlay = readback_texture_rgba(device, queue, canvas_texture, width, height, format)?;

    let mut base = match board_mode {
        BoardMode::Whiteboard => RgbaImage::from_pixel(width, height, Rgba([247, 247, 250, 255])),
        BoardMode::Blackboard => RgbaImage::from_pixel(width, height, Rgba([28, 33, 38, 255])),
        BoardMode::Transparent => capture_desktop_background(width, height, monitor_origin)
            .unwrap_or_else(|| RgbaImage::from_pixel(width, height, Rgba([15, 23, 42, 255]))),
    };

    // Resize captured desktop image if monitor dimensions differ slightly due to scaling.
    if base.width() != width || base.height() != height {
        base = image::imageops::resize(
            &base,
            width,
            height,
            image::imageops::FilterType::Triangle,
        );
    }

    // `overlay` pixels are premultiplied alpha from the GPU target.
    for (dst, src) in base.pixels_mut().zip(overlay.pixels()) {
        let sa = src[3] as f32 / 255.0;
        let inv = 1.0 - sa;
        dst[0] = (src[0] as f32 + dst[0] as f32 * inv).clamp(0.0, 255.0) as u8;
        dst[1] = (src[1] as f32 + dst[1] as f32 * inv).clamp(0.0, 255.0) as u8;
        dst[2] = (src[2] as f32 + dst[2] as f32 * inv).clamp(0.0, 255.0) as u8;
        dst[3] = 255;
    }

    Ok(base)
}

pub fn copy_image_to_clipboard(img: &RgbaImage) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Clipboard error: {e}"))?;
    let data = arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: Cow::Borrowed(img.as_raw()),
    };
    clipboard
        .set_image(data)
        .map_err(|e| format!("Clipboard write failed: {e}"))
}

pub fn save_image_with_dialog(img: &RgbaImage) -> Result<Option<std::path::PathBuf>, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("PNG Image", &["png"])
        .set_file_name("pentab-capture.png")
        .save_file()
    else {
        return Ok(None);
    };

    img.save(&path)
        .map_err(|e| format!("Failed to save PNG: {e}"))?;
    Ok(Some(path))
}

fn capture_desktop_background(
    target_w: u32,
    target_h: u32,
    monitor_origin: (i32, i32),
) -> Option<RgbaImage> {
    let monitors = Monitor::all().ok()?;
    let chosen = monitors
        .into_iter()
        .min_by_key(|m| {
            let x = m.x().unwrap_or(0);
            let y = m.y().unwrap_or(0);
            (x - monitor_origin.0).abs() + (y - monitor_origin.1).abs()
        })?;
    let captured = chosen.capture_image().ok()?;
    if captured.width() == target_w && captured.height() == target_h {
        Some(captured)
    } else {
        Some(image::imageops::resize(
            &captured,
            target_w,
            target_h,
            image::imageops::FilterType::Triangle,
        ))
    }
}

fn readback_texture_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> Result<RgbaImage, String> {
    let unpadded_bpr = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;

    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("capture_readback_buffer"),
        size: (padded_bpr * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("capture_copy_encoder"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| format!("GPU poll failed: {e:?}"))?;
    rx.recv()
        .map_err(|e| format!("Readback channel closed: {e}"))?
        .map_err(|e| format!("Buffer map failed: {e:?}"))?;

    let view = slice
        .get_mapped_range()
        .map_err(|e| format!("Failed to map readback buffer: {e:?}"))?;
    let is_bgra = matches!(
        format,
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
    );

    let mut out = vec![0u8; (width * height * 4) as usize];
    for row in 0..height as usize {
        let src_start = row * padded_bpr as usize;
        let dst_start = row * unpadded_bpr as usize;
        let src_row = &view[src_start..src_start + unpadded_bpr as usize];
        let dst_row = &mut out[dst_start..dst_start + unpadded_bpr as usize];

        if is_bgra {
            let (dst_chunks, _) = dst_row.as_chunks_mut::<4>();
            let (src_chunks, _) = src_row.as_chunks::<4>();
            for (d, s) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        } else {
            dst_row.copy_from_slice(src_row);
        }
    }
    drop(view);
    buffer.unmap();

    RgbaImage::from_raw(width, height, out)
        .ok_or_else(|| "Failed to construct RgbaImage from GPU readback".to_string())
}
