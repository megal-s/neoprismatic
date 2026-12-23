enable wgpu_binding_array;

@group(0) @binding(0)
var<uniform> camera: mat4x4f;

@group(1) @binding(0)
var<storage, read> block_quads: array<BlockQuad>;

struct BlockQuad {
    vertices: array<vec3f, 4>,
    normal: vec3f
}

@group(2) @binding(0)
var block_texture_sampler: sampler;

@group(2) @binding(1)
var block_texture_array: binding_array<texture_2d<f32>, 65536>;

@group(3) @binding(0)
var<storage, read> chunk_data: array<ChunkData>;

struct ChunkData {
    position: vec3i,
}

// Yuck.
@group(4) @binding(0)
var<storage, read> quad_data_buffer_0: array<QuadData>;

@group(4) @binding(1)
var<storage, read> quad_data_buffer_1: array<QuadData>;

@group(4) @binding(2)
var<storage, read> quad_data_buffer_2: array<QuadData>;

@group(4) @binding(3)
var<storage, read> quad_data_buffer_3: array<QuadData>;

struct QuadData {
    quad_index: u32,
    texture_index: u32,
    texture_subsection: vec2u,
    texture_rotation: u32,
    translation_and_greedy_mesh_data: u32,
}

struct InstanceIn {
    @location(0) chunk_data_index: u32,
    @location(1) quad_data_buffer: u32,
    @location(2) quad_data_index: u32,
}

struct VertexOut {
    @builtin(position) clip_position: vec4f,
    @location(0) @interpolate(flat) texture_index: u32,
    @location(1) uv_v0: vec4f,
    @location(2) uv_v1: vec4f,
    @location(3) uv_repeat: vec2f,
    // TODO: remove this, only here for debugging.
    @location(4) @interpolate(flat) face: u32,
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    instance_data: InstanceIn,
) -> VertexOut {
    var out: VertexOut;

    // Get quad and unpack its data into values we can actually use.
    let quad_data = get_quad_data(instance_data.quad_data_buffer, instance_data.quad_data_index + vertex_index / 4);
    let quad_position = vec3f(
        f32(quad_data.translation_and_greedy_mesh_data & 0x1F),
        f32((quad_data.translation_and_greedy_mesh_data >> 5) & 0x1F),
        f32((quad_data.translation_and_greedy_mesh_data >> 10) & 0x1F),
    );
    let quad_dimensions = vec2u(
        (quad_data.translation_and_greedy_mesh_data >> 15) & 0x1F,
        (quad_data.translation_and_greedy_mesh_data >> 20) & 0x1F,
    );
    let quad_face = (quad_data.translation_and_greedy_mesh_data >> 25) & 0x7;
    out.face = quad_face;

    // Invert vertex order if quad face is negative.
    let quad_vertex = (vertex_index % 4) ^ (0x3 * (quad_face & 1));
    
    // Greedy meshing scale.
    var quad_scale = vec3u();
    // 1 if on x axis, 0 otherwise.
    let is_x = (quad_face >> 1) & 1;
    
    // Sets indexes: [(0,2), (0,2), (1,2), (1,2), (1,0), (1,0)] (indexed by face)
    //
    // Adds the greedy meshed width/height of this quad to specific vertexes.
    //   if is_x is 0 returns:   [(0,0), (1,0), (1,1), (0,1)], 
    //   otherwise this returns: [(0,0), (0,1), (1,1), (1,0)] (both indexed by vertex)
    quad_scale[(~0x3 >> quad_face) & 1] = (quad_dimensions.x + 1) * (((quad_vertex + (1 ^ is_x)) >> 1) & 1);
    quad_scale[(~quad_face & 4) >> 1] = (quad_dimensions.y + 1) * (((quad_vertex + is_x) >> 1) & 1);

    const OFFSET_INDICES = 
        (1 << 0) |
        (0 << 4) | 
        (2 << 8);

    // TODO: This is a hacky solution, see if we can find something better.
    var quad_offset = vec3f();
    quad_offset[(OFFSET_INDICES >> (quad_face * 2)) & 3] = f32(~quad_face & 1);

    let chunk_data = chunk_data[instance_data.chunk_data_index];
    let block_quad = block_quads[quad_data.quad_index];
    out.clip_position = camera * vec4f(
        vec3f(chunk_data.position * 32) +
        vec3f(quad_scale) +
        quad_offset +
        quad_position +
        block_quad.vertices[quad_vertex],
        1.0,
    );

    // Unpack texture rotation and flipped axes so we can use em.
    let texture_rotation = quad_data.texture_rotation & 0x2;
    let texture_flipped_axes = (quad_data.texture_rotation >> 2) & 0x2;

    // Unpack our texture subsections from u16 coords to normalized f32 coords.
    let uv_0 = unpack2x16unorm(quad_data.texture_subsection.x);
    let uv_1 = unpack2x16unorm(quad_data.texture_subsection.y);
    
    out.texture_index = quad_data.texture_index;

    switch texture_rotation {
        case 0u: {
            out.uv_v0 = vec4f(uv_0.x, uv_0.y, uv_1.x, uv_0.y);
            out.uv_v1 = vec4f(uv_0.x, uv_1.y, uv_1.x, uv_1.y);
        }
        case 1u: {
            out.uv_v0 = vec4f(uv_0.x, uv_1.y, uv_0.x, uv_0.y);
            out.uv_v1 = vec4f(uv_1.x, uv_1.y, uv_1.x, uv_0.y);
        }
        case 2u: {
            out.uv_v0 = vec4f(uv_1.x, uv_1.y, uv_0.x, uv_1.y);
            out.uv_v1 = vec4f(uv_1.x, uv_0.y, uv_0.x, uv_0.y);
        }
        default: {
            out.uv_v0 = vec4f(uv_1.x, uv_0.y, uv_1.x, uv_1.y);
            out.uv_v1 = vec4f(uv_0.x, uv_0.y, uv_0.x, uv_1.y);
        }
    }

    switch texture_flipped_axes {
        case 0x1u: {
            out.uv_v0 = vec4f(out.uv_v0.z, out.uv_v0.y, out.uv_v0.x, out.uv_v0.w);
            out.uv_v1 = vec4f(out.uv_v1.z, out.uv_v1.y, out.uv_v1.x, out.uv_v1.w);
        }
        case 0x2u: {
            out.uv_v0 = vec4f(out.uv_v0.x, out.uv_v0.w, out.uv_v0.z, out.uv_v0.y);
            out.uv_v1 = vec4f(out.uv_v1.x, out.uv_v1.w, out.uv_v1.z, out.uv_v1.y);
        }
        case 0x3: {
            out.uv_v0 = vec4f(out.uv_v0.z, out.uv_v0.w, out.uv_v0.x, out.uv_v0.y);
            out.uv_v1 = vec4f(out.uv_v1.z, out.uv_v1.w, out.uv_v1.x, out.uv_v1.y);
        }
        default {}
    }

    // What axis width and height map to, (height, width) if y facing, (width, height) otherwise.
    let uv_repeat = select(quad_dimensions.yx, quad_dimensions, quad_face < 2);
    
    const UV_OFFSETS: u32 =
        (0 <<  0) |
        (0 <<  2) |
        (2 <<  4) |
        (0 <<  6) |
        (3 <<  8) |
        (3 << 10);
    // Get our starting index offset + current vertex index.
    let uv_vertex = (((UV_OFFSETS >> (quad_face * 2)) & 3) + vertex_index) % 4;
    out.uv_repeat = vec2f(
        select(0.0, f32(uv_repeat.x) + 1, uv_vertex == 1 || uv_vertex == 2),
        select(0.0, f32(uv_repeat.y) + 1, uv_vertex == 2 || uv_vertex == 3),
    );

    return out;
}

fn get_quad_data(buffer_index: u32, quad_index: u32) -> QuadData {
    switch buffer_index {
        case 0u: { return quad_data_buffer_0[quad_index]; }
        case 1u: { return quad_data_buffer_1[quad_index]; }
        case 2u: { return quad_data_buffer_2[quad_index]; }
        default: { return quad_data_buffer_3[quad_index]; }
    };
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4f {
    // dpdx/dpdy input, we have to get these values without `fract(in.uv_repeat)`
    // here as not doing so causes some weird artifacting with mipmaps
    let dd = bilerp_uv(in.uv_v0, in.uv_v1, in.uv_repeat);
    return mix(textureSampleGrad(
        block_texture_array[in.texture_index], 
        block_texture_sampler, 
        bilerp_uv(in.uv_v0, in.uv_v1, fract(in.uv_repeat)), 
        dpdx(dd), 
        dpdy(dd),
    ), debug_color(in.face), 0.3);
}

fn bilerp_uv(v0: vec4f, v1: vec4f, delta: vec2f) -> vec2f {
    return mix(mix(v0.xy, v0.zw, delta.x), mix(v1.xy, v1.zw, delta.x), delta.y);
}

// RM,GY,BC,White
fn debug_color(face: u32) -> vec4f {
    const SWIZ = vec2f(1,0);
    switch face {
        case 2 { return SWIZ.xyyx; }
        case 3 { return SWIZ.xyxx; }
        case 0 { return SWIZ.yxyx; }
        case 1 { return SWIZ.xxyx; }
        case 4 { return SWIZ.yyxx; }
        case 5 { return SWIZ.yxxx; }
        default { return SWIZ.xxxx; }
    }
}