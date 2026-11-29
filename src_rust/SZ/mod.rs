// SZ — Shaders de Zen
// Transpila definiciones de shaders de Zen a WGSL (WebGPU/WASM/Nativo) y GLSL (OpenGL/Vulkan).

#[derive(Debug, Clone)]
pub struct ZenShader {
    pub name: String,
    pub vertex_expr: String,
    pub fragment_color: [f32; 4],
}

impl ZenShader {
    pub fn default_pbr(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            vertex_expr: "vec4<f32>(in_pos, 1.0)".to_string(),
            fragment_color: [0.16, 0.72, 0.56, 1.0],
        }
    }

    pub fn to_wgsl(&self) -> String {
        format!(
            "// Generado por Zen SZ -> WGSL ({})\n\
struct VertexOutput {{\n\
    @builtin(position) clip_position: vec4<f32>,\n\
}};\n\n\
@vertex\n\
fn vs_main(@location(0) in_pos: vec3<f32>) -> VertexOutput {{\n\
    var out: VertexOutput;\n\
    out.clip_position = {};\n\
    return out;\n\
}}\n\n\
@fragment\n\
fn fs_main() -> @location(0) vec4<f32> {{\n\
    return vec4<f32>({:.3}, {:.3}, {:.3}, {:.3});\n\
}}\n",
            self.name,
            self.vertex_expr,
            self.fragment_color[0],
            self.fragment_color[1],
            self.fragment_color[2],
            self.fragment_color[3]
        )
    }

    pub fn to_glsl(&self) -> String {
        format!(
            "// Generado por Zen SZ -> GLSL 450 ({})\n\
#version 450\n\
layout(location = 0) in vec3 in_pos;\n\
layout(location = 0) out vec4 out_color;\n\
void main() {{\n\
    gl_Position = vec4(in_pos, 1.0);\n\
    out_color = vec4({:.3}, {:.3}, {:.3}, {:.3});\n\
}}\n",
            self.name,
            self.fragment_color[0],
            self.fragment_color[1],
            self.fragment_color[2],
            self.fragment_color[3]
        )
    }
}
