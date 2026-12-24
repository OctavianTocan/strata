//! Frosted glass for floating controls: what lies behind is blurred, bent at the edge, veiled, and
//! rimmed with light. Drawn by us, so it works on phones whose system has blur switched off.
use rune::compose::{DeviceKey, EffectCompositor, PaintFrame};
use rune::render::{EffectPhase, EffectSite, KIND_EFFECT};
use rune::wgpu::*;

/// The slot mark; its data is `[dark, blur dp, depth dp, bend]`.
pub const GLASS: u32 = 1;
/// How far past itself a pane looks, in dp (`El::effect_bleed`).
pub const REACH: f32 = 40.0;
/// One pixel of the blurred picture stands for this many on the screen.
const COARSE: f32 = 8.0;
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const STRIDE: u64 = 256;

const SHADER: &str = r#"
struct Pane {
    rect: vec4f,   // the pane: x, y, width, height in pixels
    map: vec4f,    // the blurred picture: where it begins, how many pixels of it are in use
    view: vec4f,   // where the target begins, its size
    look: vec4f,   // corner radius, pixels per dp, dark, opacity
    more: vec4f,   // blur (in pixels of the picture), depth, bend, linear target
};
@group(0) @binding(0) var<uniform> u: Pane;
@group(0) @binding(1) var behind: texture_2d<f32>;
@group(0) @binding(2) var soft: sampler;

@vertex fn vert_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
}

// Every pixel of the small picture is the mean of 8 x 8 on the screen.
@fragment fn frag_shrink(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(behind));
    let c = u.map.xy - u.view.xy + at.xy * 8.0;
    var sum = vec4f(0.0);
    for (var i = 0; i < 16; i++) {
        let o = vec2f(f32(i % 4), f32(i / 4)) * 2.0 - 3.0;
        let q = clamp(c + o, vec2f(0.5), u.view.zw - 0.5);
        sum += textureSampleLevel(behind, soft, q / size, 0.0);
    }
    return sum / 16.0;
}

fn picture(q: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(behind));
    return textureSampleLevel(behind, soft, clamp(q, vec2f(0.5), u.map.zw - 0.5) / size, 0.0);
}
fn blurred(at: vec2f, way: vec2f) -> vec4f {
    let k = -0.5 / max(u.more.x * u.more.x, 0.01);
    var sum = picture(at);
    var all = 1.0;
    // Pairs of neighbours in one look each.
    for (var i = 1.0; i < 10.0; i += 2.0) {
        let a = exp(k * i * i);
        let b = exp(k * (i + 1.0) * (i + 1.0));
        let w = a + b;
        let o = way * (i + b / max(w, 1e-5));
        sum += (picture(at + o) + picture(at - o)) * w;
        all += 2.0 * w;
    }
    return sum / all;
}
@fragment fn frag_across(@builtin(position) at: vec4f) -> @location(0) vec4f { return blurred(at.xy, vec2f(1.0, 0.0)); }
@fragment fn frag_along(@builtin(position) at: vec4f) -> @location(0) vec4f { return blurred(at.xy, vec2f(0.0, 1.0)); }

@vertex fn vert_pane(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    var corner = array<vec2f, 6>(vec2f(0.0, 0.0), vec2f(1.0, 0.0), vec2f(0.0, 1.0), vec2f(0.0, 1.0), vec2f(1.0, 0.0), vec2f(1.0, 1.0));
    let p = u.rect.xy - 1.0 + corner[i] * (u.rect.zw + 2.0) - u.view.xy;
    return vec4f(p.x / u.view.z * 2.0 - 1.0, 1.0 - p.y / u.view.w * 2.0, 0.0, 1.0);
}
fn edge(p: vec2f) -> f32 {
    let h = u.rect.zw * 0.5;
    let r = min(u.look.x, min(h.x, h.y));
    let q = abs(p) - h + r;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
@fragment fn frag_pane(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = at.xy + u.view.xy - u.rect.xy - u.rect.zw * 0.5;
    let d = edge(p);
    let cover = clamp(0.5 - d, 0.0, 1.0);
    let out = normalize(vec2f(edge(p + vec2f(1.0, 0.0)) - edge(p - vec2f(1.0, 0.0)), edge(p + vec2f(0.0, 1.0)) - edge(p - vec2f(0.0, 1.0))) + vec2f(1e-5));
    let s = u.look.y;
    let dark = u.look.z;
    // The rounded rim bends what lies behind it.
    let t = clamp(1.0 + d / (u.more.y * s), 0.0, 1.0);
    let bend = u.more.z * u.more.y * s * (1.0 - sqrt(max(1.0 - t * t, 0.0)));
    let q = at.xy + u.view.xy + out * bend;
    let seen = picture((q - u.map.xy) / 8.0);
    // Where nothing is painted yet lies the page itself.
    var c = seen.rgb + mix(vec3f(0.992, 0.988, 0.976), vec3f(0.106, 0.106, 0.094), dark) * (1.0 - clamp(seen.a, 0.0, 1.0));
    let grey = dot(c, vec3f(0.299, 0.587, 0.114));
    c = max(mix(vec3f(grey), c, 1.35), vec3f(0.0));
    let down = clamp(p.y / u.rect.w + 0.5, 0.0, 1.0);
    let veil = mix(vec3f(1.0), vec3f(0.129, 0.114, 0.106), dark);
    c = mix(c, veil, mix(0.64, 0.54, down) - 0.02 * dark);
    // Light catches the rim, most of all at the top left and the bottom right.
    let lit = 0.55 + 0.45 * abs(dot(out, normalize(vec2f(-0.5, -0.87))));
    let line = clamp(1.0 - abs(d + 0.5 * s) / (0.5 * s) + 0.5, 0.0, 1.0);
    c = mix(c, vec3f(1.0), line * lit * mix(0.8, 0.2, dark));
    c += vec3f(pow(t, 3.0) * lit * mix(0.018, 0.03, dark));
    let noise = fract(52.9829189 * fract(dot(at.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
    c = clamp(c + noise / 255.0, vec3f(0.0), vec3f(1.0));
    if (u.more.w > 0.5) { c = pow(c, vec3f(2.2)); }
    let a = cover * u.look.w;
    return vec4f(c * a, a);
}
"#;

struct Gpu {
    key: DeviceKey,
    layout: PipelineLayout,
    binds: BindGroupLayout,
    shader: ShaderModule,
    soft: Sampler,
    uniforms: Buffer,
    shrink: RenderPipeline,
    across: RenderPipeline,
    along: RenderPipeline,
    pane: Vec<(TextureFormat, RenderPipeline)>,
    maps: Vec<Option<Map>>,
}
/// The two small pictures of one pane.
struct Map { size: [u32; 2], a: TextureView, b: TextureView }

const MOST: usize = 12;

fn pipeline(device: &Device, layout: &PipelineLayout, shader: &ShaderModule, vert: &str, frag: &str, format: TextureFormat, blend: Option<BlendState>) -> RenderPipeline {
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(frag),
        layout: Some(layout),
        vertex: VertexState { module: shader, entry_point: Some(vert), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(FragmentState {
            module: shader,
            entry_point: Some(frag),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState { format, blend, write_mask: ColorWrites::ALL })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Gpu {
    fn new(device: &Device, key: DeviceKey) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor { label: Some("glass"), source: ShaderSource::Wgsl(SHADER.into()) });
        let seen = ShaderStages::VERTEX | ShaderStages::FRAGMENT;
        let binds = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("glass"),
            entries: &[
                BindGroupLayoutEntry { binding: 0, visibility: seen, ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None }, count: None },
                BindGroupLayoutEntry { binding: 1, visibility: ShaderStages::FRAGMENT, ty: BindingType::Texture { sample_type: TextureSampleType::Float { filterable: true }, view_dimension: TextureViewDimension::D2, multisampled: false }, count: None },
                BindGroupLayoutEntry { binding: 2, visibility: ShaderStages::FRAGMENT, ty: BindingType::Sampler(SamplerBindingType::Filtering), count: None },
            ],
        });
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some("glass"), bind_group_layouts: &[Some(&binds)], immediate_size: 0 });
        let soft = device.create_sampler(&SamplerDescriptor { label: Some("glass"), mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..Default::default() });
        let uniforms = device.create_buffer(&BufferDescriptor { label: Some("glass"), size: STRIDE * MOST as u64, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        let small = |frag| pipeline(device, &layout, &shader, "vert_full", frag, FORMAT, None);
        let (shrink, across, along) = (small("frag_shrink"), small("frag_across"), small("frag_along"));
        Gpu { key, layout, binds, shader, soft, uniforms, shrink, across, along, pane: Vec::new(), maps: (0..MOST).map(|_| None).collect() }
    }
    fn ready(&mut self, device: &Device, format: TextureFormat) -> bool {
        if self.pane.iter().any(|p| p.0 == format) { return false; }
        self.pane.push((format, pipeline(device, &self.layout, &self.shader, "vert_pane", "frag_pane", format, Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING))));
        true
    }
    fn bind(&self, device: &Device, behind: &TextureView) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("glass"),
            layout: &self.binds,
            entries: &[
                BindGroupEntry { binding: 0, resource: BindingResource::Buffer(BufferBinding { buffer: &self.uniforms, offset: 0, size: std::num::NonZeroU64::new(80) }) },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(behind) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&self.soft) },
            ],
        })
    }
    /// Blurs what lies behind pane `k` into its small picture.
    fn blur(&mut self, device: &Device, queue: &Queue, enc: &mut CommandEncoder, s: &EffectSite<'_>, behind: &TextureView, k: usize) {
        let [x, y, w, h] = s.instance.rect;
        let [dark, blur, depth, bend] = s.data;
        let reach = REACH * s.scale;
        let from = [((x - reach).max(s.origin[0]) / COARSE).floor() * COARSE, ((y - reach).max(s.origin[1]) / COARSE).floor() * COARSE];
        let to = [(x + w + reach).min(s.origin[0] + s.size[0] as f32), (y + h + reach).min(s.origin[1] + s.size[1] as f32)];
        let used = [((to[0] - from[0]) / COARSE).ceil().max(1.0), ((to[1] - from[1]) / COARSE).ceil().max(1.0)];
        let radius = s.instance.radii.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        let data: [f32; 20] = [
            x, y, w, h,
            from[0], from[1], used[0], used[1],
            s.origin[0], s.origin[1], s.size[0] as f32, s.size[1] as f32,
            radius, s.scale, dark, s.opacity,
            blur * 0.5 * s.scale / COARSE, depth, bend, (!s.srgb_blend) as u8 as f32,
        ];
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&self.uniforms, STRIDE * k as u64, &bytes);
        let need = [used[0] as u32, used[1] as u32];
        if self.maps[k].as_ref().is_none_or(|m| m.size[0] < need[0] || m.size[1] < need[1]) {
            let size = need.map(|v| v.next_multiple_of(16));
            let make = || {
                device
                    .create_texture(&TextureDescriptor {
                        label: Some("glass"),
                        size: Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: TextureDimension::D2,
                        format: FORMAT,
                        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            self.maps[k] = Some(Map { size, a: make(), b: make() });
        }
        let Some(map) = &self.maps[k] else { return };
        for (pipe, src, dst) in [(&self.shrink, behind, &map.a), (&self.across, &map.a, &map.b), (&self.along, &map.b, &map.a)] {
            let group = self.bind(device, src);
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("glass"),
                color_attachments: &[Some(RenderPassColorAttachment { view: dst, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::TRANSPARENT), store: StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_scissor_rect(0, 0, need[0], need[1]);
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &group, &[(STRIDE * k as u64) as u32]);
            pass.draw(0..3, 0..1);
        }
    }
    fn draw(&self, device: &Device, pass: &mut RenderPass<'_>, format: TextureFormat, k: usize) {
        let (Some(map), Some((_, pipe))) = (&self.maps[k], self.pane.iter().find(|p| p.0 == format)) else { return };
        let group = self.bind(device, &map.a);
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &group, &[(STRIDE * k as u64) as u32]);
        pass.draw(0..6, 0..1);
    }
}

#[derive(Default)]
pub struct Glass { gpu: Option<Gpu> }

impl EffectCompositor for Glass {
    fn release_gpu(&mut self) { self.gpu = None; }
    fn render(&mut self, f: &mut PaintFrame<'_>) {
        let (device, queue) = (f.device, f.queue);
        let mut at = Vec::new();
        for (n, i) in f.instances().iter().enumerate() {
            if i.params[1] == KIND_EFFECT && f.marks().get(n).copied().unwrap_or(0) & 0xff == GLASS { at.push(n as u32); }
        }
        if at.is_empty() { f.draw_ui(); return; }
        let key = f.device_key();
        if self.gpu.as_ref().is_none_or(|g| g.key != key) { self.gpu = Some(Gpu::new(device, key)); }
        let Some(gpu) = self.gpu.as_mut() else { return };
        let made = gpu.ready(device, f.format) | gpu.ready(device, f.ui.layer_format());
        let clear = f.clear_color();
        f.prepare_ui();
        f.ui.draw_with_backdrop(f.encoder, f.target, clear, &mut |phase, s: &EffectSite<'_>| {
            let Some(k) = at.binary_search(&s.index).ok().filter(|k| *k < MOST) else { return };
            match phase {
                EffectPhase::Backdrop(enc) => if let Some(behind) = s.backdrop { gpu.blur(device, queue, enc, s, behind, k); },
                EffectPhase::Draw(pass) => gpu.draw(device, pass, s.format, k),
            }
        });
        if made { f.note_pipeline_compiled(); }
    }
}
