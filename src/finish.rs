//! A single native pass over the already composited egui frame, including popups.
//! All texture transfers stay on the GPU. Fall back to the unfiltered UI on older drivers.
use eframe::{
    egui, egui_glow,
    glow::{self, HasContext},
};
use std::sync::{Arc, Mutex};

const VERT: &str = r#"#version 140
void main(){
    gl_Position=vec4(gl_VertexID==1?3.0:-1.0,gl_VertexID==2?3.0:-1.0,0.0,1.0);
}"#;

const FRAG: &str = r#"#version 140
uniform sampler2D screen;
uniform vec2 params;
out vec4 out_color;
void main(){
    vec2 pixel=gl_FragCoord.xy, resolution=vec2(textureSize(screen,0));
    vec2 uv=pixel/resolution;
    vec3 src=texture(screen,uv).rgb;
    float scale=params.x, strong=params.y;
    vec2 dp=vec2(scale*1.35)/resolution;
    vec3 blurred=0.25*(texture(screen,uv+dp).rgb+texture(screen,uv-dp).rgb
             +texture(screen,uv+vec2(dp.x,-dp.y)).rgb+texture(screen,uv+vec2(-dp.x,dp.y)).rgb);
    // The top edge stays anchored when resizing. Tight groups of 2 x 4 dots.
    float pitch=max(2.35,(2.50+strong*0.42)*scale);
    vec2 grid=vec2(pixel.x,resolution.y-pixel.y)/pitch;
    vec2 group=mod(floor(grid),vec2(2.0,4.0))-vec2(0.5,1.5);
    vec2 delta=fract(grid)-0.5+group*vec2(0.07,0.035);
    float radius=length(delta);
    float spot=1.0-smoothstep(0.20,0.65,radius);
    vec2 lookup=uv-delta*vec2(1.0,-1.0)*pitch/resolution;
    vec3 sampleInk=texture(screen,lookup).rgb;
    vec3 base=vec3(5.,5.,6.)/255.;
    // Keep fine strokes intact, use more texture in solid controls.
    float shade=dot(blurred,vec3(0.299,0.587,0.114));
    float dense=smoothstep(0.26,0.70,shade);
    float depth=0.24+strong*0.30+0.28*dense;
    vec3 body=mix(src,sampleInk,(0.08+strong*0.18)*spot);
    vec3 ink=base+(body-base)*(1.0+depth*(spot-0.60));
    vec3 glow=max(blurred-base,vec3(0.0))*0.12;
    out_color=vec4(ink+glow,1.0);
}"#;

struct Pass {
    program: glow::Program,
    vao: glow::VertexArray,
    texture: glow::Texture,
    params: Option<glow::UniformLocation>,
    size: [i32; 2],
}
impl Pass {
    // All GL calls run on eframe's render thread with its current context.
    fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let program = gl.create_program()?;
            for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
                let shader = gl
                    .create_shader(kind)
                    .inspect_err(|_| gl.delete_program(program))?;
                gl.shader_source(shader, src);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let error = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    gl.delete_program(program);
                    return Err(error);
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                let error = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(error);
            }
            let vao = gl
                .create_vertex_array()
                .inspect_err(|_| gl.delete_program(program))?;
            let texture = gl.create_texture().inspect_err(|_| {
                gl.delete_vertex_array(vao);
                gl.delete_program(program)
            })?;
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            for (param, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, param, value as i32);
            }
            let params = gl.get_uniform_location(program, "params");
            Ok(Self {
                program,
                vao,
                texture,
                params,
                size: [0, 0],
            })
        }
    }
    fn draw(&mut self, gl: &glow::Context, info: egui::PaintCallbackInfo, strength: u8) {
        let size = info.screen_size_px.map(|v| v as i32);
        let [w, h] = size;
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.texture));
            if size != self.size {
                gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8, 0, 0, w, h, 0);
                self.size = size;
            } else {
                gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, 0, 0, w, h);
            }
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.uniform_2_f32(
                self.params.as_ref(),
                info.pixels_per_point,
                f32::from(strength == 2),
            );
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            gl.enable(glow::BLEND);
        }
    }
}
#[derive(Default)]
pub struct Finish(Arc<Mutex<Option<Result<Pass, String>>>>);
impl Finish {
    pub fn paint(&self, ctx: &egui::Context, strength: u8) {
        let state = self.0.clone();
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let Ok(mut state) = state.lock() else { return };
            let pass = state.get_or_insert_with(|| {
                Pass::new(gl).inspect_err(|e| eprintln!("Braille filter unavailable: {e}"))
            });
            if let Ok(pass) = pass {
                pass.draw(gl, info, strength)
            }
        });
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Debug,
            egui::Id::new("braille-finish"),
        ))
        .add(egui::PaintCallback {
            rect: ctx.screen_rect(),
            callback: Arc::new(cb),
        });
    }
    pub fn destroy(&self, gl: &glow::Context) {
        if let Ok(mut state) = self.0.lock()
            && let Some(Ok(pass)) = state.take()
        {
            unsafe {
                gl.delete_texture(pass.texture);
                gl.delete_vertex_array(pass.vao);
                gl.delete_program(pass.program);
            }
        }
    }
}
