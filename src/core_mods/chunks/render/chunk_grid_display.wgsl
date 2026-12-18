@group(0) @binding(0)
var<uniform> camera: mat4x4f;

struct VertexOut {
    @builtin(position) clip_position: vec4f,
    @location(0) @interpolate(flat) weight: f32,
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @location(0) vertex_position_weight: vec4f,
) -> VertexOut {

    return VertexOut(
        camera * vec4f(vertex_position_weight.xyz, 1.0),
        vertex_position_weight.w,
    );
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    if in.weight < 0.49 {
        return vec4f(0, 0, 0.25, 0);
    }
    else if in.weight < 0.99 {
        return vec4f(0, 1, 1, 0);
    }
    return vec4f(1, 1, 0, 0);
}