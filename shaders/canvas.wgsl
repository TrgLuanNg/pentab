struct CanvasUniforms {
    viewport_size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: CanvasUniforms;

struct StrokeVertexIn {
    @location(0) pos: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) depth: f32,
};

struct StrokeVertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_stroke(in: StrokeVertexIn) -> StrokeVertexOut {
    var out: StrokeVertexOut;
    let ndc_x = (in.pos.x / max(uniforms.viewport_size.x, 1.0)) * 2.0 - 1.0;
    let ndc_y = 1.0 - (in.pos.y / max(uniforms.viewport_size.y, 1.0)) * 2.0;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, in.depth, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_stroke(in: StrokeVertexOut) -> @location(0) vec4<f32> {
    // Premultiplied alpha output for clean compositing over transparent desktop.
    return vec4<f32>(in.color.rgb * in.color.a, in.color.a);
}

@fragment
fn fs_eraser(in: StrokeVertexOut) -> @location(0) vec4<f32> {
    // Destination-out blend expects src alpha in .a while rgb is multiplied by 0.
    return vec4<f32>(0.0, 0.0, 0.0, in.color.a);
}

// ---------------------------------------------------------------------------
// Fullscreen composite pass (offscreen canvas_texture -> window surface)
// ---------------------------------------------------------------------------

struct CompositeOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_composite(@builtin(vertex_index) vid: u32) -> CompositeOut {
    var out: CompositeOut;
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    out.clip_pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@group(0) @binding(0)
var t_canvas: texture_2d<f32>;

@group(0) @binding(1)
var s_canvas: sampler;

@fragment
fn fs_composite(in: CompositeOut) -> @location(0) vec4<f32> {
    return textureSample(t_canvas, s_canvas, in.uv);
}
