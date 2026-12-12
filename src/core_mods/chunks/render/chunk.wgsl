// TODO: actually make this a shader that does something rather than just the bare minimum
struct VertexOut {
    @builtin(position) clip_position: vec4f,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOut {
    var out: VertexOut;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    return vec4f(0.0);
}