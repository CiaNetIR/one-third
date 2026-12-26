//! The branded picture while the game loads.

use glam::{Vec2, vec2};

use crate::gpu::{self, Bind, Recipe, Stream};
use crate::overlay::{AMBER, Align, Canvas, Color, Ink, WHITE};
use crate::text;

const TITLE: &str = "AIR DOMINION | فرمانروایی آسمان";
const MAKER: &str = "ساخته‌شده توسط سیانت — cianet.ir";
const SOURCE: &str = "گیت‌هاب: github.com/CiaNetIR/one-third";

/// The overlay pipeline with the letters, which needs no other assets.
pub(crate) struct Ready {
    pub(crate) layout: wgpu::BindGroupLayout,
    letters: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

impl Ready {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let font = text::font();
        let layout = gpu::Layout {
            size: (text::ATLAS_WIDTH as u32, font.atlas_height as u32, 1),
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            texel: 1,
        };
        Self {
            letters: gpu::texture(device, queue, &layout, &[&font.atlas]),
            layout: gpu::bind_layout(device, &[Bind::Uniform, Bind::Texture, Bind::Filtering]),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    /// Uniform buffer for the size of a picture, and the group that holds it.
    pub(crate) fn screen(&self, device: &wgpu::Device) -> (wgpu::Buffer, wgpu::BindGroup) {
        let usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let buffer = gpu::buffer(device, &[[0.0_f32; 4]], usage);
        let resources = [
            buffer.as_entire_binding(),
            wgpu::BindingResource::TextureView(&self.letters),
            wgpu::BindingResource::Sampler(&self.sampler),
        ];
        let group = gpu::bind_group(device, &self.layout, &resources);
        (buffer, group)
    }
}

/// Pipeline that draws a canvas into a target of some format.
pub(crate) fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let ink = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
    gpu::pipeline(
        device,
        &Recipe {
            label: "overlay",
            module,
            vertex: "vs",
            fragment: Some("fs"),
            constants: &[],
            layouts: &[layout],
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: size_of::<Ink>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ink,
            }],
            format: Some(format),
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            cull: None,
            depth: None,
            samples: 1,
        },
    )
}

/// Draws the loading picture on its own.
pub(crate) struct Splash {
    pipeline: wgpu::RenderPipeline,
    screen: (wgpu::Buffer, wgpu::BindGroup),
    stream: Stream,
}

impl Splash {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        let ready = Ready::new(device, queue);
        let source = include_str!("shaders/overlay.wgsl");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("splash"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        Self {
            pipeline: pipeline(device, &ready.layout, &module, format),
            screen: ready.screen(device),
            stream: Stream::new(device, wgpu::BufferUsages::VERTEX),
        }
    }

    /// Draws the picture; `progress` runs from 0 to 1 and `time` in seconds.
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        size: (u32, u32),
        (progress, time): (f32, f32),
    ) {
        let mut canvas = Canvas::new();
        paint(&mut canvas, size, progress, time);
        self.stream.write(device, queue, canvas.vertices());
        let extent = [size.0 as f32, size.1 as f32, 0.0, 0.0];
        queue.write_buffer(&self.screen.0, 0, bytemuck::cast_slice(&extent));
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("splash"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.screen.1, &[]);
            pass.set_vertex_buffer(0, self.stream.slice());
            pass.draw(0..canvas.vertices().len() as u32, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}

/// Height of a mountain ridge as a share of the picture height.
fn ridge(x: f32, seed: f32, rough: f32) -> f32 {
    let wave = |f: f32, p: f32| 1.0 - ((x * f + p + seed).sin()).abs();
    0.52 * wave(2.1, 0.4) + 0.27 * wave(5.3, 1.9) + 0.14 * wave(11.7, 0.7) + rough * wave(29.0, 2.0)
}

/// Dusk over the Alborz with the skyline of Tehran.
pub(crate) fn paint(canvas: &mut Canvas, size: (u32, u32), progress: f32, time: f32) {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let s = (h / 1_080.0).min(w / 1_500.0);
    let stops: [(f32, Color); 5] = [
        (0.0, [0.008, 0.016, 0.045, 1.0]),
        (0.34, [0.030, 0.075, 0.170, 1.0]),
        (0.60, [0.165, 0.190, 0.330, 1.0]),
        (0.74, [0.660, 0.360, 0.270, 1.0]),
        (0.82, [0.980, 0.620, 0.300, 1.0]),
    ];
    for pair in stops.windows(2) {
        let (low, high) = (vec2(0.0, h * pair[0].0), vec2(w, h * pair[1].0));
        canvas.gradient(low, high, pair[0].1, pair[1].1);
    }
    for i in 0..90_u32 {
        let spot = |k: u32| (((i * k) as f32 * 0.618_034) % 1.0, i as f32);
        let (x, y) = (spot(13).0, spot(29).0 * 0.42);
        let blink = 0.35 + 0.25 * (time * 1.3 + i as f32 * 2.4).sin();
        let at = vec2(x * w, y * h);
        let fade = blink * (1.0 - y / 0.46);
        canvas.bar(at, at + 1.6 * s.max(0.7), [0.85, 0.92, 1.0, fade]);
    }
    let layers: [(f32, f32, f32, Color); 3] = [
        (0.735, 0.20, 1.3, [0.205, 0.170, 0.270, 1.0]),
        (0.800, 0.17, 4.1, [0.095, 0.095, 0.165, 1.0]),
        (0.875, 0.12, 7.7, [0.028, 0.038, 0.075, 1.0]),
    ];
    let steps = 140;
    for (index, (base, tall, seed, color)) in layers.into_iter().enumerate() {
        let top = |i: usize| {
            let x = i as f32 / steps as f32;
            let mut rise = ridge(x * 2.4, seed, 0.05) * tall;
            if index == 0 {
                // The cone of Damavand stands above the range.
                let cone = (1.0 - (x - 0.71).abs() / 0.15).max(0.0);
                rise = rise.max(cone.powf(1.25) * 0.30);
            }
            vec2(x * w, (base - rise) * h)
        };
        for i in 0..steps {
            let (a, b) = (top(i), top(i + 1));
            canvas.fill(&[a, b, vec2(b.x, h), vec2(a.x, h)], color);
        }
    }
    skyline(canvas, w, h);
    canvas.gradient(
        vec2(0.0, h * 0.90),
        vec2(w, h),
        [0.010, 0.016, 0.036, 1.0],
        [0.004, 0.008, 0.020, 1.0],
    );
    jet(canvas, vec2(w * 0.315, h * 0.36), s);

    canvas.weight = 0.15;
    let centre = |y: f32| vec2(w * 0.5, h * y);
    let mut tall = 50.0 * s;
    let wide = Canvas::text_width(tall, TITLE);
    tall *= (w * 0.86 / wide).min(1.0);
    canvas.shadow = 0.5;
    canvas.text(centre(0.135), tall, Align::Centre, WHITE, TITLE);
    canvas.shadow = 0.0;
    let half = 90.0 * s;
    let line = centre(0.232);
    canvas.bar(line - vec2(half, 0.0), line + vec2(half, 4.0 * s), AMBER);
    canvas.weight = 0.13;
    let soft: Color = [0.88, 0.93, 1.0, 0.95];
    canvas.text(centre(0.912), 21.0 * s, Align::Centre, soft, MAKER);
    let faint: Color = [0.70, 0.80, 0.95, 0.90];
    canvas.text(centre(0.955), 17.0 * s, Align::Centre, faint, SOURCE);
    // The bar fills from the right, like the text.
    let (low, high) = (
        vec2(w * 0.30, h * 0.872),
        vec2(w * 0.70, h * 0.872 + 7.0 * s),
    );
    canvas.bar(low, high, [1.0, 1.0, 1.0, 0.13]);
    let filled = (high.x - low.x) * progress.clamp(0.0, 1.0);
    canvas.bar(vec2(high.x - filled, low.y), high, AMBER);
    let note = format!("در حال آماده‌سازی… {:.0}%", progress.clamp(0.0, 1.0) * 100.0);
    canvas.text(centre(0.838), 16.0 * s, Align::Centre, soft, &note);
}

/// Houses with lit windows, Milad Tower and Azadi Tower.
fn skyline(canvas: &mut Canvas, w: f32, h: f32) {
    let ground = h * 0.905;
    let dark: Color = [0.012, 0.019, 0.042, 1.0];
    let mut x = 0.0;
    let mut i = 0_u32;
    while x < w {
        let pick = |k: u32| ((i * k + 7) as f32 * 0.618_034) % 1.0;
        let wide = h * (0.012 + 0.020 * pick(3));
        let share = x / w;
        let tall = h * (0.014 + 0.040 * pick(5) * pick(11)) * (1.0 + 0.8 * share);
        canvas.bar(vec2(x, ground - tall), vec2(x + wide, ground), dark);
        for k in 0..3 {
            if pick(17 + k) > 0.45 {
                let at = vec2(
                    x + wide * (0.2 + 0.25 * k as f32),
                    ground - tall * pick(23 + k),
                );
                canvas.bar(at, at + h * 0.0024, [1.0, 0.78, 0.42, 0.75]);
            }
        }
        x += wide + h * 0.002;
        i += 1;
    }
    // Milad Tower.
    let (at, unit) = (vec2(w * 0.60, ground), h * 0.000_50);
    let p = |x: f32, y: f32| at + vec2(x, -y) * unit;
    canvas.fill(
        &[p(-14.0, 0.0), p(-8.0, 270.0), p(8.0, 270.0), p(14.0, 0.0)],
        dark,
    );
    canvas.fill(
        &[
            p(-9.0, 250.0),
            p(-31.0, 285.0),
            p(-31.0, 300.0),
            p(-20.0, 325.0),
            p(20.0, 325.0),
            p(31.0, 300.0),
            p(31.0, 285.0),
            p(9.0, 250.0),
        ],
        dark,
    );
    canvas.bar(p(-29.0, 292.0), p(29.0, 288.0), [1.0, 0.75, 0.4, 0.8]);
    canvas.fill(
        &[p(-5.0, 325.0), p(-1.5, 435.0), p(1.5, 435.0), p(5.0, 325.0)],
        dark,
    );
    // Azadi Tower: two curved legs that carry the block with its arch.
    let (at, unit) = (vec2(w * 0.415, ground + h * 0.012), h * 0.002_5);
    let p = |x: f32, y: f32| at + vec2(x, -y) * unit;
    for side in [-1.0_f32, 1.0] {
        let outer = |y: f32| 12.0 + 20.0 * (1.0 - y / 30.0).max(0.0).powi(2);
        let inner = |y: f32| 10.5 * (1.0 - (y / 21.0).powi(2)).max(0.0).sqrt();
        for k in 0..15 {
            let (a, b) = (k as f32 * 3.0, (k + 1) as f32 * 3.0);
            let points = [
                p(side * inner(a), a),
                p(side * outer(a), a),
                p(side * outer(b), b),
                p(side * inner(b), b),
            ];
            canvas.fill(&points, [0.020, 0.028, 0.058, 1.0]);
        }
    }
}

/// The fighter as a small silhouette that climbs with two trails.
fn jet(canvas: &mut Canvas, at: Vec2, s: f32) {
    let nose = vec2(0.906, -0.423);
    let side = nose.perp();
    let p = |along: f32, across: f32| at + (nose * along + side * across) * s * 0.92;
    for across in [-7.0, 7.0] {
        let steps = 26;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let (a, b) = (
                p(-66.0 - 420.0 * t, across),
                p(-66.0 - 420.0 * (t + 0.05), across),
            );
            canvas.line(
                a,
                b,
                (2.4 + 5.0 * t) * s,
                [1.0, 0.86, 0.74, 0.34 * (1.0 - t)],
            );
        }
    }
    let body: Color = [0.055, 0.075, 0.125, 1.0];
    for side in [-1.0_f32, 1.0] {
        let q = |along: f32, across: f32| p(along, across * side);
        canvas.fill(
            &[q(96.0, 0.0), q(58.0, 9.0), q(-60.0, 14.0), q(-64.0, 0.0)],
            body,
        );
        canvas.fill(
            &[q(34.0, 9.0), q(-26.0, 66.0), q(-42.0, 66.0), q(-36.0, 9.0)],
            body,
        );
        canvas.fill(
            &[
                q(-36.0, 10.0),
                q(-72.0, 38.0),
                q(-82.0, 37.0),
                q(-66.0, 9.0),
            ],
            body,
        );
        canvas.line(q(92.0, 1.5), q(36.0, 9.0), 1.5 * s, [1.0, 0.72, 0.45, 0.8]);
        canvas.line(
            q(34.0, 9.0),
            q(-26.0, 66.0),
            1.5 * s,
            [1.0, 0.72, 0.45, 0.8],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_names_the_game_the_maker_and_the_source() {
        assert_eq!(TITLE, "AIR DOMINION | فرمانروایی آسمان");
        assert_eq!(MAKER, "ساخته‌شده توسط سیانت — cianet.ir");
        assert_eq!(SOURCE, "گیت‌هاب: github.com/CiaNetIR/one-third");
        for size in [(1_920, 1_080), (2_556, 1_179), (1_024, 768)] {
            let mut canvas = Canvas::new();
            paint(&mut canvas, size, 0.5, 1.0);
            assert!(canvas.vertices().len() > 1_000);
        }
    }
}
