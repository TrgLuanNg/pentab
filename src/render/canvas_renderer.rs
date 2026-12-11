use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::canvas::stroke::StrokeStyle;
use crate::canvas::tools::{BoardMode, TextDraft, ToolController, ToolKind};
use crate::canvas::{CanvasItem, Document, TextAnnotation};
use crate::render::tessellator::{CanvasVertex, MeshBatch, tessellate_shape, tessellate_stroke};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CanvasUniforms {
    viewport_size: [f32; 2],
    _pad: [f32; 2],
}

enum DrawCommand {
    Normal { index_range: std::ops::Range<u32> },
    Eraser { index_range: std::ops::Range<u32> },
    Text(TextAnnotation),
}

pub struct CanvasRenderer {
    format: wgpu::TextureFormat,
    msaa_samples: u32,
    width: u32,
    height: u32,
    scale_factor: f32,

    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,

    normal_pipeline: wgpu::RenderPipeline,
    eraser_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    composite_bind_group_layout: wgpu::BindGroupLayout,
    composite_sampler: wgpu::Sampler,

    canvas_texture: wgpu::Texture,
    canvas_view: wgpu::TextureView,
    msaa_texture: Option<wgpu::Texture>,
    msaa_view: Option<wgpu::TextureView>,
    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    composite_bind_group: wgpu::BindGroup,

    egui_ctx: egui::Context,
    egui_renderer: egui_wgpu::Renderer,
    hud_egui_ctx: egui::Context,
    hud_egui_renderer: egui_wgpu::Renderer,

    cached_revision: u64,
    cached_size: (u32, u32),
}

impl CanvasRenderer {
    pub fn new(
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        scale_factor: f32,
    ) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let features = adapter.get_texture_format_features(format).flags;
        let msaa_samples = if features.sample_count_supported(4) {
            4
        } else {
            1
        };

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("canvas_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/canvas.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("canvas_uniform_buffer"),
            contents: bytemuck::bytes_of(&CanvasUniforms {
                viewport_size: [width as f32 / scale_factor, height as f32 / scale_factor],
                _pad: [0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let uniform_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("canvas_uniform_bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        has_dynamic_offset: false,
                        min_binding_size: None,
                        ty: wgpu::BufferBindingType::Uniform,
                    },
                    count: None,
                }],
            });

        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("canvas_uniform_bg"),
            layout: &uniform_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let stroke_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("canvas_stroke_pipeline_layout"),
                bind_group_layouts: &[Some(&uniform_bind_group_layout)],
                immediate_size: 0,
            });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CanvasVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2,
                1 => Float32x4,
                2 => Float32
            ],
        };

        let normal_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("canvas_normal_pipeline"),
            layout: Some(&stroke_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_stroke"),
                buffers: &[Some(vertex_layout.clone())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: msaa_samples,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_stroke"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let eraser_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("canvas_eraser_pipeline"),
            layout: Some(&stroke_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_stroke"),
                buffers: &[Some(vertex_layout)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth24Plus,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: msaa_samples,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_eraser"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let composite_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("canvas_composite_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });

        let composite_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("canvas_composite_pipeline_layout"),
                bind_group_layouts: &[Some(&composite_bind_group_layout)],
                immediate_size: 0,
            });

        let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("canvas_composite_pipeline"),
            layout: Some(&composite_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_composite"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_composite"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        let composite_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("canvas_composite_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let (
            canvas_texture,
            canvas_view,
            msaa_texture,
            msaa_view,
            depth_texture,
            depth_view,
            composite_bind_group,
        ) = create_targets(
            device,
            format,
            msaa_samples,
            width,
            height,
            &composite_bind_group_layout,
            &composite_sampler,
        );

        let egui_renderer = egui_wgpu::Renderer::new(
            device,
            format,
            egui_wgpu::RendererOptions {
                msaa_samples,
                depth_stencil_format: Some(wgpu::TextureFormat::Depth24Plus),
                ..egui_wgpu::RendererOptions::PREDICTABLE
            },
        );
        let hud_egui_renderer =
            egui_wgpu::Renderer::new(device, format, egui_wgpu::RendererOptions::PREDICTABLE);

        Self {
            format,
            msaa_samples,
            width,
            height,
            scale_factor: scale_factor.max(0.5),
            uniform_buffer,
            uniform_bind_group,
            normal_pipeline,
            eraser_pipeline,
            composite_pipeline,
            composite_bind_group_layout,
            composite_sampler,
            canvas_texture,
            canvas_view,
            msaa_texture,
            msaa_view,
            depth_texture,
            depth_view,
            composite_bind_group,
            egui_ctx: egui::Context::default(),
            egui_renderer,
            hud_egui_ctx: egui::Context::default(),
            hud_egui_renderer,
            cached_revision: 0,
            cached_size: (0, 0),
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, scale_factor: f32) {
        let width = width.max(1);
        let height = height.max(1);
        self.scale_factor = scale_factor.max(0.5);
        queue.write_buffer(
            &self.uniform_buffer,
            0,
            bytemuck::bytes_of(&CanvasUniforms {
                viewport_size: [
                    width as f32 / self.scale_factor,
                    height as f32 / self.scale_factor,
                ],
                _pad: [0.0, 0.0],
            }),
        );

        if self.width == width && self.height == height {
            return;
        }
        self.width = width;
        self.height = height;

        let (
            canvas_texture,
            canvas_view,
            msaa_texture,
            msaa_view,
            depth_texture,
            depth_view,
            composite_bind_group,
        ) = create_targets(
            device,
            self.format,
            self.msaa_samples,
            width,
            height,
            &self.composite_bind_group_layout,
            &self.composite_sampler,
        );

        self.canvas_texture = canvas_texture;
        self.canvas_view = canvas_view;
        self.msaa_texture = msaa_texture;
        self.msaa_view = msaa_view;
        self.depth_texture = depth_texture;
        self.depth_view = depth_view;
        self.composite_bind_group = composite_bind_group;
        self.cached_revision = 0;
    }

    pub fn canvas_texture(&self) -> &wgpu::Texture {
        &self.canvas_texture
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Ensures `canvas_texture` reflects `doc` plus any in-progress stroke/shape,
    /// then composites `canvas_texture` onto `surface_view`.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        doc: &Document,
        tools: &ToolController,
        overlay_visible: bool,
    ) {
        let has_active_preview = tools.active_stroke.is_some() || tools.active_shape.is_some();
        let needs_rebuild = overlay_visible
            && (has_active_preview
                || self.cached_revision != doc.revision
                || self.cached_size != (self.width, self.height));

        if needs_rebuild {
            self.rebuild_canvas_texture(device, queue, encoder, doc, tools);
            if !has_active_preview {
                self.cached_revision = doc.revision;
                self.cached_size = (self.width, self.height);
            } else {
                // Force a clean rebuild once the active stroke finishes or is cancelled.
                self.cached_revision = 0;
            }
        }

        let clear_color = if !overlay_visible {
            wgpu::Color::TRANSPARENT
        } else {
            match doc.board_mode {
                BoardMode::Transparent => wgpu::Color::TRANSPARENT,
                BoardMode::Whiteboard => wgpu::Color {
                    r: 0.97,
                    g: 0.97,
                    b: 0.98,
                    a: 1.0,
                },
                BoardMode::Blackboard => wgpu::Color {
                    r: 0.11,
                    g: 0.13,
                    b: 0.15,
                    a: 1.0,
                },
            }
        };

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("canvas_composite_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: surface_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            if overlay_visible {
                pass.set_pipeline(&self.composite_pipeline);
                pass.set_bind_group(0, &self.composite_bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }

        if overlay_visible {
            self.render_hud_overlay(device, queue, encoder, surface_view, tools);
        }
    }

    fn rebuild_canvas_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        doc: &Document,
        tools: &ToolController,
    ) {
        let mut mesh = MeshBatch::default();
        let mut commands: Vec<DrawCommand> = Vec::new();

        let total_items = doc.items.len() + usize::from(tools.active_stroke.is_some()) + usize::from(tools.active_shape.is_some());
        let depth_step = 0.95 / (total_items.max(1) as f32 + 2.0);
        let mut order_idx = 0usize;

        let mut push_item = |item: &CanvasItem| {
            order_idx += 1;
            let depth = (0.98 - order_idx as f32 * depth_step).clamp(0.01, 0.98);
            match item {
                CanvasItem::Stroke(s) => {
                    let start = mesh.indices.len() as u32;
                    tessellate_stroke(s, depth, &mut mesh);
                    let end = mesh.indices.len() as u32;
                    if end > start {
                        if s.style == StrokeStyle::Eraser {
                            commands.push(DrawCommand::Eraser {
                                index_range: start..end,
                            });
                        } else {
                            commands.push(DrawCommand::Normal {
                                index_range: start..end,
                            });
                        }
                    }
                }
                CanvasItem::Shape(sh) => {
                    let start = mesh.indices.len() as u32;
                    tessellate_shape(sh, depth, &mut mesh);
                    let end = mesh.indices.len() as u32;
                    if end > start {
                        commands.push(DrawCommand::Normal {
                            index_range: start..end,
                        });
                    }
                }
                CanvasItem::Text(txt) => {
                    commands.push(DrawCommand::Text(txt.clone()));
                }
            }
        };

        for item in &doc.items {
            push_item(item);
        }
        if let Some(stroke) = &tools.active_stroke {
            let item = CanvasItem::Stroke(stroke.clone());
            push_item(&item);
        }
        if let Some(shape) = &tools.active_shape {
            let item = CanvasItem::Shape(shape.clone());
            push_item(&item);
        }

        let vb = if !mesh.vertices.is_empty() {
            Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("canvas_vb"),
                contents: bytemuck::cast_slice(&mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };
        let ib = if !mesh.indices.is_empty() {
            Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("canvas_ib"),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            }))
        } else {
            None
        };

        // Group consecutive text annotations into batched egui passes interleaved cleanly with strokes/erasers.
        let mut first_pass = true;
        let mut idx = 0usize;

        if commands.is_empty() {
            let (view, resolve_target) = match &self.msaa_view {
                Some(msaa) => (msaa, Some(&self.canvas_view)),
                None => (&self.canvas_view, None),
            };
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("canvas_clear_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            return;
        }

        while idx < commands.len() {
            if matches!(commands[idx], DrawCommand::Text(_)) {
                let mut texts = Vec::new();
                while idx < commands.len() {
                    if let DrawCommand::Text(t) = &commands[idx] {
                        texts.push(t.clone());
                        idx += 1;
                    } else {
                        break;
                    }
                }
                let is_last = idx >= commands.len();
                self.render_texts_into_canvas(
                    device,
                    queue,
                    encoder,
                    &texts,
                    first_pass,
                    is_last,
                );
                first_pass = false;
            } else {
                let mut vector_end = idx;
                while vector_end < commands.len()
                    && !matches!(commands[vector_end], DrawCommand::Text(_))
                {
                    vector_end += 1;
                }
                let is_last = vector_end >= commands.len();
                let (view, resolve_target) = match &self.msaa_view {
                    Some(msaa) => (
                        msaa,
                        if is_last {
                            Some(&self.canvas_view)
                        } else {
                            None
                        },
                    ),
                    None => (&self.canvas_view, None),
                };

                let color_load = if first_pass {
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                } else {
                    wgpu::LoadOp::Load
                };
                let depth_load = if first_pass {
                    wgpu::LoadOp::Clear(1.0)
                } else {
                    wgpu::LoadOp::Load
                };

                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("canvas_vector_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target,
                            ops: wgpu::Operations {
                                load: color_load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &self.depth_view,
                            depth_ops: Some(wgpu::Operations {
                                load: depth_load,
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });

                    if let (Some(vb), Some(ib)) = (&vb, &ib) {
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.set_bind_group(0, &self.uniform_bind_group, &[]);

                        for cmd in &commands[idx..vector_end] {
                            match cmd {
                                DrawCommand::Normal { index_range } => {
                                    pass.set_pipeline(&self.normal_pipeline);
                                    pass.draw_indexed(index_range.clone(), 0, 0..1);
                                }
                                DrawCommand::Eraser { index_range } => {
                                    pass.set_pipeline(&self.eraser_pipeline);
                                    pass.draw_indexed(index_range.clone(), 0, 0..1);
                                }
                                DrawCommand::Text(_) => {}
                            }
                        }
                    }
                }

                first_pass = false;
                idx = vector_end;
            }
        }
    }

    fn render_texts_into_canvas(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        texts: &[TextAnnotation],
        first_pass: bool,
        is_last: bool,
    ) {
        let screen_size_pts = egui::vec2(
            self.width as f32 / self.scale_factor,
            self.height as f32 / self.scale_factor,
        );
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen_size_pts)),
            ..Default::default()
        };

        let full_output = self.egui_ctx.run_ui(raw_input, |ui| {
            let painter = ui.painter();
            for item in texts {
                painter.text(
                    egui::pos2(item.pos.x, item.pos.y),
                    egui::Align2::LEFT_TOP,
                    &item.content,
                    egui::FontId::proportional(item.font_size),
                    item.color.to_egui_color32(),
                );
            }
        });

        for (id, deltas) in &full_output.textures_delta.set {
            for delta in deltas {
                self.egui_renderer.update_texture(device, queue, *id, delta);
            }
        }

        let paint_jobs = self
            .egui_ctx
            .tessellate(full_output.shapes, self.scale_factor);
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.width, self.height],
            pixels_per_point: self.scale_factor,
        };
        let extra_cmds = self
            .egui_renderer
            .update_buffers(device, queue, encoder, &paint_jobs, &screen_desc);
        if !extra_cmds.is_empty() {
            queue.submit(extra_cmds);
        }

        let (view, resolve_target) = match &self.msaa_view {
            Some(msaa) => (
                msaa,
                if is_last {
                    Some(&self.canvas_view)
                } else {
                    None
                },
            ),
            None => (&self.canvas_view, None),
        };

        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("canvas_text_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: if first_pass {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: if first_pass {
                            wgpu::LoadOp::Clear(1.0)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.egui_renderer
                .render(&mut pass.forget_lifetime(), &paint_jobs, &screen_desc);
        }

        for id in &full_output.textures_delta.free {
            self.egui_renderer.free_texture(id);
        }
    }

    fn render_hud_overlay(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
        tools: &ToolController,
    ) {
        let show_cursor_ring = tools.active_tool != ToolKind::Cursor && tools.pointer_pos.is_some();
        let has_draft = tools.text_draft.is_some();
        if !show_cursor_ring && !has_draft {
            return;
        }

        let screen_size_pts = egui::vec2(
            self.width as f32 / self.scale_factor,
            self.height as f32 / self.scale_factor,
        );
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen_size_pts)),
            ..Default::default()
        };

        let full_output = self.hud_egui_ctx.run_ui(raw_input, |ui| {
            let painter = ui.painter();

            if let Some(draft) = &tools.text_draft {
                draw_text_draft(painter, draft);
            }

            if let Some(pos) = tools.pointer_pos
                && tools.active_tool != ToolKind::Cursor
                && tools.active_tool != ToolKind::Text
            {
                let radius = (tools.current_brush_size() * 0.5).max(3.0);
                let ring_color = if tools.active_tool == ToolKind::Eraser {
                    egui::Color32::from_rgba_unmultiplied(248, 113, 113, 210)
                } else {
                    tools.active_color.to_egui_color32()
                };
                painter.circle_stroke(
                    egui::pos2(pos.x, pos.y),
                    radius,
                    egui::Stroke::new(1.5, egui::Color32::from_black_alpha(170)),
                );
                painter.circle_stroke(
                    egui::pos2(pos.x, pos.y),
                    radius,
                    egui::Stroke::new(1.0, ring_color),
                );
            }
        });

        for (id, deltas) in &full_output.textures_delta.set {
            for delta in deltas {
                self.hud_egui_renderer
                    .update_texture(device, queue, *id, delta);
            }
        }

        let paint_jobs = self
            .hud_egui_ctx
            .tessellate(full_output.shapes, self.scale_factor);
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [self.width, self.height],
            pixels_per_point: self.scale_factor,
        };
        let extra_cmds = self
            .hud_egui_renderer
            .update_buffers(device, queue, encoder, &paint_jobs, &screen_desc);
        if !extra_cmds.is_empty() {
            queue.submit(extra_cmds);
        }

        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("canvas_hud_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: surface_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.hud_egui_renderer
                .render(&mut pass.forget_lifetime(), &paint_jobs, &screen_desc);
        }

        for id in &full_output.textures_delta.free {
            self.hud_egui_renderer.free_texture(id);
        }
    }
}

fn draw_text_draft(painter: &egui::Painter, draft: &TextDraft) {
    let display = if draft.content.is_empty() {
        "Type text... (Enter to place, Esc to cancel)".to_string()
    } else {
        format!("{}|", draft.content)
    };
    let color = if draft.content.is_empty() {
        egui::Color32::from_rgba_unmultiplied(226, 232, 240, 210)
    } else {
        draft.color.to_egui_color32()
    };

    let galley = painter.layout_no_wrap(
        display,
        egui::FontId::proportional(draft.font_size),
        color,
    );
    let bg_rect = egui::Rect::from_min_size(
        egui::pos2(draft.pos.x - 6.0, draft.pos.y - 4.0),
        galley.size() + egui::vec2(12.0, 8.0),
    );
    painter.rect_filled(bg_rect, 6.0, egui::Color32::from_black_alpha(150));
    painter.rect_stroke(
        bg_rect,
        6.0,
        egui::Stroke::new(1.0, egui::Color32::from_white_alpha(120)),
        egui::StrokeKind::Outside,
    );
    painter.galley(egui::pos2(draft.pos.x, draft.pos.y), galley, color);
}

#[allow(clippy::type_complexity)]
fn create_targets(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    msaa_samples: u32,
    width: u32,
    height: u32,
    composite_bgl: &wgpu::BindGroupLayout,
    composite_sampler: &wgpu::Sampler,
) -> (
    wgpu::Texture,
    wgpu::TextureView,
    Option<wgpu::Texture>,
    Option<wgpu::TextureView>,
    wgpu::Texture,
    wgpu::TextureView,
    wgpu::BindGroup,
) {
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };

    let canvas_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canvas_offscreen_texture"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let canvas_view = canvas_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let (msaa_texture, msaa_view) = if msaa_samples > 1 {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("canvas_msaa_texture"),
            size: extent,
            mip_level_count: 1,
            sample_count: msaa_samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (Some(tex), Some(view))
    } else {
        (None, None)
    };

    let depth_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canvas_depth_texture"),
        size: extent,
        mip_level_count: 1,
        sample_count: msaa_samples,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

    let composite_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("canvas_composite_bg"),
        layout: composite_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&canvas_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(composite_sampler),
            },
        ],
    });

    (
        canvas_texture,
        canvas_view,
        msaa_texture,
        msaa_view,
        depth_texture,
        depth_view,
        composite_bind_group,
    )
}
