//! The frame: culling, levels of detail, and all render passes.
//!
//! Order: three shadow cascades, a multisampled HDR scene pass, ambient
//! occlusion and clouds at half size, composition, transparent effects, heat
//! haze, lens effects, bloom, and the ACES grade with the overlay on top.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Mat4, Quat, Vec3, Vec4, vec3};
use simulation::{iran, space, terrain};

use crate::assets::{self, MaterialKind, Model, Progress, Store};
use crate::globe;
use crate::gpu::{self, Bind, DEPTH, HDR, Recipe, Stream};
use crate::landscape::{
    self, Built, CHUNK, DISTRICT, FAR_MAP, Land, LandMap, Streamer, TREE_MODELS, TileKey, WINDOW,
};
use crate::overlay::{Canvas, Ink};
use crate::sky::{self, CLOUD_SIZE, NOISE_SIZE, SKY_SIZE, Sky};
use crate::splash;

const NEAR: f32 = 0.06;
const SAMPLES: u32 = 4;
const BLOOM_LEVELS: usize = 6;
/// Size of the texture with the three cockpit displays.
pub(crate) const PANEL_SIZE: (u32, u32) = (1_536, 512);

/// Models by role; the order matches `MODEL_NAMES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(dead_code, reason = "airfields place their buildings by name")]
pub(crate) enum ModelId {
    Player,
    Bandit,
    Missile,
    RadarMissile,
    Cockpit,
    Airbase,
    Hangar,
    Tower,
    Tank,
    Truck,
    Airliner,
    Spacecraft,
    SpaceStation,
    MiladTower,
    AzadiTower,
    Terminal,
    Persepolis,
    Mosque,
    Harbour,
    F14,
    F22,
    Su57,
    B2,
    Sr71,
    X99,
    TreePine,
}

pub(crate) const MODEL_NAMES: [&str; 28] = [
    "player_jet",
    "bandit_jet",
    "missile",
    "missile_radar",
    "cockpit",
    "airbase",
    "hangar",
    "tower",
    "tank",
    "truck",
    "airliner",
    "spacecraft",
    "space_station",
    "milad_tower",
    "azadi_tower",
    "terminal",
    "persepolis",
    "mosque",
    "bushehr_harbour",
    "f14_tomcat",
    "f22_raptor",
    "su57_felon",
    "b2_spirit",
    "sr71_blackbird",
    "x99_phantom",
    TREE_MODELS[0],
    TREE_MODELS[1],
    TREE_MODELS[2],
];

/// What a picture may cost, chosen for the device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Detail {
    /// Largest side of a model texture.
    pub(crate) textures: u32,
    /// Side of one shadow cascade.
    pub(crate) shadows: u32,
    /// Share of the trees beyond the nearest groves.
    pub(crate) trees: f64,
    /// Side of the fine land map.
    pub(crate) land: u32,
    /// Distance up to which houses are drawn, in metres.
    pub(crate) cities: f64,
    /// Images and models decoded at once; decoding a large one takes over 100 MB.
    pub(crate) loaders: usize,
    /// Whether textures are compressed where the graphics card can read them.
    pub(crate) compress: bool,
}

impl Detail {
    #[cfg(not(target_os = "ios"))]
    pub(crate) const DESKTOP: Self = Self {
        textures: 4_096,
        shadows: 2_048,
        trees: 1.0,
        land: 2_048,
        cities: 24_000.0,
        loaders: 6,
        compress: true,
    };
    /// Craft that fill the screen keep all their pixels, the rest gets half.
    ///
    /// Textures that do not fit into the memory of a graphics card travel over
    /// the bus in every frame, which costs far more than it shows.
    fn for_model(mut self, name: &str) -> Self {
        let textures = match name {
            "player_jet" | "airliner" | "spacecraft" => self.textures,
            "airbase" | "cockpit" => self.textures.min(2_048),
            _ => self.textures / 2,
        };
        self.textures = textures;
        self
    }

    /// Fits the memory limit that iOS sets for an app.
    pub(crate) const PHONE: Self = Self {
        textures: 1_024,
        shadows: 1_024,
        trees: 0.3,
        land: 1_024,
        cities: 6_000.0,
        loaders: 1,
        compress: false,
    };
}

/// How a movable group is posed.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Motion {
    /// Rotation about the hinge, in radians.
    Turn(f32),
    /// Rotation about the hinge and a lift in the model frame.
    Leg(f32, f32),
    /// Rolling of a wheel, and the angle of steered wheels.
    Wheel { steer: f32, spin: f32 },
    /// Not drawn.
    Hide,
}

/// A model to draw.
pub(crate) struct Draw {
    pub(crate) model: ModelId,
    pub(crate) position: DVec3,
    pub(crate) rotation: Quat,
    /// Motions by group-name prefix.
    pub(crate) motions: Vec<(&'static str, Motion)>,
    /// Afterburner heat in the nozzles, `0..=1`.
    pub(crate) heat: f32,
    /// Whether it moves with the camera, which exempts it from motion blur.
    pub(crate) tracked: bool,
}

/// Billboard particle as the shader reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Sprite {
    /// Position relative to the camera, and size.
    pub(crate) place: [f32; 4],
    /// Streak axis times its half length, and rotation.
    pub(crate) stretch: [f32; 4],
    /// Colour and opacity.
    pub(crate) color: [f32; 4],
    /// Kind, seed, age and heat.
    pub(crate) look: [f32; 4],
}

/// Afterburner plume or vapour cone.
pub(crate) struct Jetstream {
    pub(crate) position: DVec3,
    /// Rotation whose +Z axis points downstream.
    pub(crate) rotation: Quat,
    /// Radius, length, cell length and number of cells.
    pub(crate) shape: [f32; 4],
    /// Strength, seed, kind (1 is vapour) and spool.
    pub(crate) state: [f32; 4],
}

/// Short-lived light source.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Flash {
    pub(crate) position: DVec3,
    pub(crate) radius: f32,
    pub(crate) color: Vec3,
}

/// Viewpoint in the render frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Eye {
    pub(crate) position: DVec3,
    pub(crate) rotation: Quat,
    /// Vertical field of view in radians.
    pub(crate) fov: f32,
}

/// Everything that one frame shows.
pub(crate) struct Frame {
    pub(crate) eye: Eye,
    pub(crate) time: f64,
    pub(crate) draws: Vec<Draw>,
    pub(crate) sprites: Vec<Sprite>,
    pub(crate) streams: Vec<Jetstream>,
    pub(crate) flashes: Vec<Flash>,
    pub(crate) overlay: Canvas,
    pub(crate) panels: Option<Canvas>,
    /// Focus distance in metres and largest blur in pixels.
    pub(crate) focus: (f32, f32),
    /// Share of the frame time that the shutter is open.
    pub(crate) shutter: f32,
    pub(crate) exposure: f32,
    /// How far light speed has ramped up, 0..=1.
    pub(crate) warp: f32,
    /// Point that the sharpest shadows follow.
    pub(crate) subject: DVec3,
}

/// Counters for the statistics line.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Stats {
    pub(crate) draws: u32,
    pub(crate) triangles: u64,
    pub(crate) tiles: u32,
    pub(crate) trees: u32,
    pub(crate) houses: u32,
    pub(crate) culled: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    shadow: [[[f32; 4]; 4]; 3],
    camera: [f32; 4],
    sun: [f32; 4],
    sun_color: [f32; 4],
    size: [f32; 4],
    lens: [f32; 4],
    moved: [f32; 4],
    light: [[f32; 4]; 4],
    light_color: [[f32; 4]; 4],
    sh: [[f32; 4]; 9],
    space: [f32; 4],
    wrap: [f32; 4],
    window: [f32; 4],
    field: [f32; 4],
    cell: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    rows: [[f32; 4]; 3],
    extra: [f32; 4],
}

impl Instance {
    fn new(matrix: Mat4, extra: [f32; 4]) -> Self {
        let t = matrix.transpose();
        Self {
            rows: [t.x_axis, t.y_axis, t.z_axis].map(|row| row.to_array()),
            extra,
        }
    }
}

struct GpuPart {
    group: String,
    level: usize,
    pose: Mat4,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    material: wgpu::BindGroup,
    kind: MaterialKind,
    double_sided: bool,
}

struct GpuModel {
    parts: Vec<GpuPart>,
    /// Index of the first part in the instance bins.
    first: usize,
    radius: f32,
    levels: usize,
    places: Vec<(String, Mat4)>,
}

struct GpuTile {
    vertices: wgpu::Buffer,
    low: f32,
    high: f32,
}

struct GpuGrove {
    grove: landscape::Grove,
    cards: [Option<wgpu::Buffer>; 3],
}

struct GpuDistrict {
    /// Missing where no building stands.
    houses: Option<wgpu::Buffer>,
    count: u32,
    low: f32,
    high: f32,
}

struct Targets {
    size: (u32, u32),
    scene_ms: wgpu::TextureView,
    depth_ms: wgpu::TextureView,
    scene: wgpu::TextureView,
    occlusion: wgpu::TextureView,
    clouds: wgpu::TextureView,
    composed: wgpu::TextureView,
    haze: wgpu::TextureView,
    lens: wgpu::TextureView,
    bloom: Vec<wgpu::TextureView>,
    depth_group: wgpu::BindGroup,
    ssao_group: wgpu::BindGroup,
    compose_group: wgpu::BindGroup,
    lens_group: wgpu::BindGroup,
    down_groups: Vec<wgpu::BindGroup>,
    up_groups: Vec<wgpu::BindGroup>,
    grade_group: wgpu::BindGroup,
}

struct Pipelines {
    solid: [wgpu::RenderPipeline; 2],
    masked: [wgpu::RenderPipeline; 2],
    impostor: wgpu::RenderPipeline,
    terrain: wgpu::RenderPipeline,
    city: wgpu::RenderPipeline,
    ocean: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    shadow_masked: wgpu::RenderPipeline,
    city_shadow: wgpu::RenderPipeline,
    ssao: wgpu::RenderPipeline,
    clouds: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    plume: wgpu::RenderPipeline,
    haze: wgpu::RenderPipeline,
    sprites: wgpu::RenderPipeline,
    lens: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    grade: wgpu::RenderPipeline,
    overlay: wgpu::RenderPipeline,
    panels: wgpu::RenderPipeline,
}

struct Layouts {
    globals: wgpu::BindGroupLayout,
    shadow: wgpu::BindGroupLayout,
    material: wgpu::BindGroupLayout,
    depth: wgpu::BindGroupLayout,
    post: wgpu::BindGroupLayout,
    cascade: wgpu::BindGroupLayout,
    screen: wgpu::BindGroupLayout,
}

/// Draws frames into any colour target of the chosen format.
pub(crate) struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    layouts: Layouts,
    targets: Targets,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    shadow_group: wgpu::BindGroup,
    shadow_layers: Vec<wgpu::TextureView>,
    cascades: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    detail: Detail,
    models: Vec<GpuModel>,
    /// Instances per part of all models, for the scene and two shadow sets.
    bins: [Vec<Vec<Instance>>; 3],
    instances: [Stream; 3],
    sprite_stream: Stream,
    plume_stream: Stream,
    tile_stream: Stream,
    card_stream: Stream,
    ink_stream: Stream,
    panel_stream: Stream,
    screens: [(wgpu::Buffer, wgpu::BindGroup); 2],
    panel_view: wgpu::TextureView,
    tile_indices: (wgpu::Buffer, u32),
    sea_indices: (wgpu::Buffer, u32),
    streamer: Streamer,
    tiles: HashMap<TileKey, GpuTile>,
    groves: HashMap<(i32, i32), GpuGrove>,
    districts: HashMap<(i32, i32), GpuDistrict>,
    land: Land,
    land_texture: wgpu::Texture,
    /// Frames until scenery far behind the camera is thrown away.
    sweep: u32,
    sky: Sky,
    sun: Vec3,
    previous: Option<(Mat4, DVec3)>,
    /// Counters of the last frame.
    pub(crate) stats: Stats,
}

fn shader(device: &wgpu::Device, label: &str, parts: &[&str]) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(parts.concat().into()),
    })
}

/// WGSL sources of all passes, joined with what they include.
pub(crate) fn sources() -> [(&'static str, Vec<&'static str>); 13] {
    const COMMON: &str = include_str!("shaders/common.wgsl");
    const SHADOW: &str = include_str!("shaders/shadow.wgsl");
    const HOUSE: &str = include_str!("shaders/house.wgsl");
    const SCENE_DEPTH: &str =
        "@group(3) @binding(0) var scene_depth: texture_depth_multisampled_2d;\n";
    [
        (
            "mesh",
            vec![
                COMMON,
                SHADOW,
                SCENE_DEPTH,
                include_str!("shaders/mesh.wgsl"),
            ],
        ),
        (
            "terrain",
            vec![COMMON, SHADOW, include_str!("shaders/terrain.wgsl")],
        ),
        (
            "city",
            vec![COMMON, SHADOW, HOUSE, include_str!("shaders/city.wgsl")],
        ),
        (
            "city depth",
            vec![HOUSE, include_str!("shaders/city_depth.wgsl")],
        ),
        ("ocean", vec![COMMON, include_str!("shaders/ocean.wgsl")]),
        ("sky", vec![COMMON, include_str!("shaders/sky.wgsl")]),
        ("depth", vec![include_str!("shaders/depth.wgsl")]),
        ("clouds", vec![COMMON, include_str!("shaders/clouds.wgsl")]),
        ("post", vec![COMMON, include_str!("shaders/post.wgsl")]),
        ("plume", vec![COMMON, include_str!("shaders/plume.wgsl")]),
        (
            "particles",
            vec![COMMON, include_str!("shaders/particles.wgsl")],
        ),
        ("overlay", vec![include_str!("shaders/overlay.wgsl")]),
        ("common", vec![COMMON]),
    ]
}

const PREMULTIPLIED: wgpu::BlendState = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
const ADD: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::One,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};
const BLOOM_ADD: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Constant,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

fn vertex_layouts() -> [Vec<wgpu::VertexAttribute>; 4] {
    [
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x4, 2 => Float32x2, 3 => Unorm8x4]
            .to_vec(),
        wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4]
            .to_vec(),
        wgpu::vertex_attr_array![4 => Float32x4].to_vec(),
        wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x4].to_vec(),
    ]
}

impl Pipelines {
    fn new(device: &wgpu::Device, layouts: &Layouts, output: wgpu::TextureFormat) -> Self {
        let modules: HashMap<&str, wgpu::ShaderModule> = sources()
            .into_iter()
            .filter(|(name, _)| *name != "common")
            .map(|(name, parts)| (name, shader(device, name, &parts)))
            .collect();
        let [mesh, instance, card, plume] = vertex_layouts();
        let layout = |stride: u64, attributes, step_mode| wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode,
            attributes,
        };
        let per_vertex = wgpu::VertexStepMode::Vertex;
        let per_instance = wgpu::VertexStepMode::Instance;
        let mesh_buffers = [
            layout(32, &mesh, per_vertex),
            layout(64, &instance, per_instance),
        ];
        let card_buffers = [
            layout(32, &mesh, per_vertex),
            layout(16, &card, per_instance),
        ];
        let ground = wgpu::vertex_attr_array![0 => Float32, 1 => Snorm8x4];
        let house = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x3, 6 => Uint32];
        let house_buffers = [layout(32, &house, per_instance)];
        let ground_buffers = [
            layout(8, &ground, per_vertex),
            layout(16, &card, per_instance),
        ];
        let plume_buffers = [layout(80, &plume, per_instance)];
        let sprite_buffers = [layout(64, &instance, per_instance)];

        let nearer = Some((true, wgpu::CompareFunction::Greater));
        let base = |label, module: &'static str, fragment| Recipe {
            label,
            module: &modules[module],
            vertex: "vs",
            fragment: Some(fragment),
            constants: &[],
            layouts: &[],
            buffers: &[],
            format: Some(HDR),
            blend: None,
            cull: None,
            depth: None,
            samples: 1,
        };
        let lit = [&layouts.globals, &layouts.shadow, &layouts.material];
        let scene = |label, constants, cull| {
            gpu::pipeline(
                device,
                &Recipe {
                    constants,
                    layouts: &lit,
                    buffers: &mesh_buffers,
                    cull,
                    depth: nearer,
                    samples: SAMPLES,
                    ..base(label, "mesh", "fs")
                },
            )
        };
        let back = Some(wgpu::Face::Back);
        let masked: &[(&str, f64)] = &[("ALPHA_TEST", 1.0)];
        let post = |label, entry, format, blend| {
            gpu::pipeline(
                device,
                &Recipe {
                    layouts: &[&layouts.globals, &layouts.post],
                    format: Some(format),
                    blend,
                    ..base(label, "post", entry)
                },
            )
        };
        let shadow = |label, fragment| {
            gpu::pipeline(
                device,
                &Recipe {
                    fragment,
                    layouts: &[&layouts.cascade, &layouts.material],
                    buffers: &mesh_buffers,
                    format: None,
                    depth: Some((true, wgpu::CompareFunction::Less)),
                    ..base(label, "depth", "fs")
                },
            )
        };
        let ink = |format| splash::pipeline(device, &layouts.screen, &modules["overlay"], format);
        let effects = [&layouts.globals, &layouts.depth];
        Self {
            solid: [scene("solid", &[], back), scene("two-sided", &[], None)],
            masked: [
                scene("masked", masked, back),
                scene("masked two-sided", masked, None),
            ],
            impostor: gpu::pipeline(
                device,
                &Recipe {
                    vertex: "vs_impostor",
                    constants: masked,
                    layouts: &lit,
                    buffers: &card_buffers,
                    depth: nearer,
                    samples: SAMPLES,
                    ..base("impostor", "mesh", "fs_impostor")
                },
            ),
            terrain: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &lit[..2],
                    buffers: &ground_buffers,
                    cull: back,
                    depth: nearer,
                    samples: SAMPLES,
                    ..base("terrain", "terrain", "fs")
                },
            ),
            city: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &lit[..2],
                    buffers: &house_buffers,
                    depth: nearer,
                    samples: SAMPLES,
                    ..base("city", "city", "fs")
                },
            ),
            city_shadow: gpu::pipeline(
                device,
                &Recipe {
                    fragment: None,
                    layouts: &[&layouts.cascade],
                    buffers: &house_buffers,
                    format: None,
                    depth: Some((true, wgpu::CompareFunction::Less)),
                    ..base("city shadow", "city depth", "fs")
                },
            ),
            ocean: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &[&layouts.globals],
                    depth: nearer,
                    samples: SAMPLES,
                    ..base("ocean", "ocean", "fs")
                },
            ),
            sky: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &[&layouts.globals],
                    depth: Some((false, wgpu::CompareFunction::GreaterEqual)),
                    samples: SAMPLES,
                    ..base("sky", "sky", "fs")
                },
            ),
            shadow: shadow("shadow", None),
            shadow_masked: shadow("masked shadow", Some("fs")),
            ssao: post("ssao", "fs_ssao", wgpu::TextureFormat::R8Unorm, None),
            clouds: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &effects,
                    ..base("clouds", "clouds", "fs")
                },
            ),
            compose: post("compose", "fs_compose", HDR, None),
            glass: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &[
                        &layouts.globals,
                        &layouts.shadow,
                        &layouts.material,
                        &layouts.depth,
                    ],
                    buffers: &mesh_buffers,
                    blend: Some(PREMULTIPLIED),
                    ..base("glass", "mesh", "fs_glass")
                },
            ),
            plume: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &effects,
                    buffers: &plume_buffers,
                    blend: Some(PREMULTIPLIED),
                    cull: Some(wgpu::Face::Front),
                    ..base("plume", "plume", "fs")
                },
            ),
            haze: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &effects,
                    buffers: &plume_buffers,
                    blend: Some(wgpu::BlendState {
                        color: ADD,
                        alpha: ADD,
                    }),
                    cull: Some(wgpu::Face::Front),
                    ..base("haze", "plume", "fs_haze")
                },
            ),
            sprites: gpu::pipeline(
                device,
                &Recipe {
                    layouts: &effects,
                    buffers: &sprite_buffers,
                    blend: Some(PREMULTIPLIED),
                    ..base("sprites", "particles", "fs")
                },
            ),
            lens: post("lens", "fs_lens", HDR, None),
            down: post("bloom down", "fs_down", HDR, None),
            up: post(
                "bloom up",
                "fs_up",
                HDR,
                Some(wgpu::BlendState {
                    color: BLOOM_ADD,
                    alpha: BLOOM_ADD,
                }),
            ),
            grade: post("grade", "fs_grade", output, None),
            overlay: ink(output),
            panels: ink(wgpu::TextureFormat::Rgba8UnormSrgb),
        }
    }
}

impl Targets {
    fn new(
        device: &wgpu::Device,
        layouts: &Layouts,
        blank: &wgpu::TextureView,
        size: (u32, u32),
    ) -> Self {
        let make =
            |size, format, samples| gpu::view(&gpu::target(device, size, format, samples, 1));
        let half = (size.0.div_ceil(2), size.1.div_ceil(2));
        let scene_ms = make(size, HDR, SAMPLES);
        let depth_ms = make(size, DEPTH, SAMPLES);
        let scene = make(size, HDR, 1);
        let occlusion = make(half, wgpu::TextureFormat::R8Unorm, 1);
        let clouds = make(half, HDR, 1);
        let composed = make(size, HDR, 1);
        let haze = make(half, HDR, 1);
        let lens = make(size, HDR, 1);
        let bloom: Vec<_> = (1..=BLOOM_LEVELS)
            .map(|level| make(((size.0 >> level).max(2), (size.1 >> level).max(2)), HDR, 1))
            .collect();
        let post = |a: &wgpu::TextureView, b: &wgpu::TextureView, c: &wgpu::TextureView| {
            gpu::bind_group(
                device,
                &layouts.post,
                &[&depth_ms, a, b, c].map(wgpu::BindingResource::TextureView),
            )
        };
        Self {
            size,
            depth_group: gpu::bind_group(
                device,
                &layouts.depth,
                &[wgpu::BindingResource::TextureView(&depth_ms)],
            ),
            ssao_group: post(blank, blank, blank),
            compose_group: post(&scene, &occlusion, &clouds),
            lens_group: post(&composed, &haze, blank),
            down_groups: (0..BLOOM_LEVELS)
                .map(|i| post(if i == 0 { &lens } else { &bloom[i - 1] }, blank, blank))
                .collect(),
            up_groups: (1..BLOOM_LEVELS)
                .map(|i| post(&bloom[i], blank, blank))
                .collect(),
            grade_group: post(&lens, &bloom[0], blank),
            scene_ms,
            depth_ms,
            scene,
            occlusion,
            clouds,
            composed,
            haze,
            lens,
            bloom,
        }
    }
}

/// Infinite perspective projection with reversed depth.
fn projection(fov: f32, aspect: f32) -> Mat4 {
    let f = 1.0 / (fov * 0.5).tan();
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, NEAR, 0.0),
    )
}

/// Side planes of the view, pointing inwards, for camera-relative positions.
struct Frustum([Vec3; 5]);

impl Frustum {
    fn new(eye: &Eye, aspect: f32) -> Self {
        let v = (eye.fov * 0.5).tan();
        let h = v * aspect;
        let plane = |x: f32, y: f32, z: f32| eye.rotation * vec3(x, y, z).normalize();
        Self([
            plane(1.0, 0.0, -h),
            plane(-1.0, 0.0, -h),
            plane(0.0, 1.0, -v),
            plane(0.0, -1.0, -v),
            plane(0.0, 0.0, -1.0),
        ])
    }

    fn sees(&self, centre: Vec3, radius: f32) -> bool {
        self.0.iter().all(|plane| plane.dot(centre) > -radius)
    }

    /// Conservative test for an axis-aligned box.
    fn sees_box(&self, low: Vec3, high: Vec3) -> bool {
        self.0.iter().all(|plane| {
            let corner = Vec3::select(plane.cmpge(Vec3::ZERO), high, low);
            plane.dot(corner) > 0.0
        })
    }
}

/// Level of detail for a model by its size on screen.
///
/// `angle` is the radius of its bounding sphere over the distance, scaled by
/// the zoom of the camera.
fn level_for(angle: f32, levels: usize) -> usize {
    let level = if angle > 0.11 {
        0
    } else if angle > 0.021 {
        1
    } else {
        2
    };
    level.min(levels - 1)
}

/// Light-space matrix of one cascade, in camera-relative coordinates.
fn cascade(
    sun: Vec3,
    centre: DVec3,
    camera: DVec3,
    (radius, depth): (f64, f64),
    pixels: u32,
) -> Mat4 {
    let forward = -sun.as_dvec3();
    let right = forward.cross(DVec3::Y).normalize();
    let up = right.cross(forward);
    // Whole texels keep shadow edges from crawling.
    let texel = 2.0 * radius / f64::from(pixels);
    let snap = |v: f64| (v / texel).floor() * texel;
    let offset = |axis: DVec3| (axis.dot(camera) - snap(axis.dot(centre))) as f32;
    let (r, d) = (radius as f32, (2.0 * depth) as f32);
    let shift = (forward.dot(camera) - forward.dot(centre)) as f32;
    let row = |axis: DVec3, scale: f32, w: f32| (axis.as_vec3() / scale).extend(w);
    Mat4::from_cols(
        row(right, r, offset(right) / r),
        row(up, r, offset(up) / r),
        row(forward, d, shift / d + 0.5),
        Vec4::W,
    )
    .transpose()
}

/// Model, pose, moving parts, afterburner and opacity of one instance.
type Placed<'a> = (usize, Mat4, &'a [(&'a str, Motion)], f32, f32);

impl Renderer {
    /// Loads all assets and prepares the pipelines for an output format.
    pub(crate) fn new(
        (device, queue): (wgpu::Device, wgpu::Queue),
        output: wgpu::TextureFormat,
        size: (u32, u32),
        store: &Store,
        mut detail: Detail,
        progress: &Progress,
    ) -> Result<Self, String> {
        let blocks = wgpu::Features::TEXTURE_COMPRESSION_BC;
        detail.compress &= device.features().contains(blocks);
        let sun = vec3(0.62, 0.52, -0.58).normalize();
        let (land, sky, noise, clouds, models) = std::thread::scope(|scope| {
            let land = scope.spawn(|| LandMap::far(sun));
            let sky = scope.spawn(|| Sky::new(sun));
            let noise = scope.spawn(sky::surface_noise);
            let clouds = scope.spawn(sky::cloud_noise);
            let failed = |_| "a loading thread failed".to_owned();
            let mut models: Vec<Model> = Vec::new();
            for names in MODEL_NAMES.chunks(detail.loaders) {
                let jobs: Vec<_> = names
                    .iter()
                    .map(|name| {
                        scope.spawn(move || {
                            let model = assets::load(store, name, detail.for_model(name));
                            progress.step();
                            model
                        })
                    })
                    .collect();
                for job in jobs {
                    models.push(job.join().map_err(failed)??);
                }
            }
            Ok::<_, String>((
                land.join().map_err(failed)?,
                sky.join().map_err(failed)?,
                noise.join().map_err(failed)?,
                clouds.join().map_err(failed)?,
                models,
            ))
        })?;

        for _ in 0..4 {
            progress.step();
        }
        let ready = splash::Ready::new(&device, &queue);
        use Bind::{Comparison, DepthArray, DepthSamples, Filtering, Texture, Uniform, Volume};
        let layouts = Layouts {
            globals: gpu::bind_layout(
                &device,
                &[
                    Uniform, Filtering, Filtering, Texture, Texture, Texture, Volume, Texture,
                    Texture, Texture, Filtering,
                ],
            ),
            shadow: gpu::bind_layout(&device, &[DepthArray, Comparison]),
            material: gpu::bind_layout(&device, &[Uniform, Texture, Texture, Texture, Texture]),
            depth: gpu::bind_layout(&device, &[DepthSamples]),
            post: gpu::bind_layout(&device, &[DepthSamples, Texture, Texture, Texture]),
            cascade: gpu::bind_layout(&device, &[Uniform, Filtering]),
            screen: ready.layout.clone(),
        };
        let pipelines = Pipelines::new(&device, &layouts, output);

        let flat = |format, size, dimension, texel, levels: &[&[u8]]| {
            let layout = gpu::Layout {
                size,
                dimension,
                format,
                texel,
            };
            gpu::texture(&device, &queue, &layout, levels)
        };
        let d2 = wgpu::TextureDimension::D2;
        let rgba8 = wgpu::TextureFormat::Rgba8Unorm;
        let blank = flat(rgba8, (1, 1, 1), d2, 4, &[&[255; 4]]);
        let straight = flat(rgba8, (1, 1, 1), d2, 4, &[&[128, 128, 255, 255]]);
        let sky_levels: Vec<&[u8]> = sky.levels.iter().map(|l| bytemuck::cast_slice(l)).collect();
        let sky_view = flat(HDR, (SKY_SIZE.0, SKY_SIZE.1, 1), d2, 8, &sky_levels);
        let noise = mip_noise(noise);
        let noise_levels: Vec<&[u8]> = noise.iter().map(Vec::as_slice).collect();
        let noise_view = flat(rgba8, (NOISE_SIZE, NOISE_SIZE, 1), d2, 4, &noise_levels);
        let slopes = mip_noise(noise_slopes(&noise[0]));
        let slope_levels: Vec<&[u8]> = slopes.iter().map(Vec::as_slice).collect();
        let slope_view = flat(rgba8, (NOISE_SIZE, NOISE_SIZE, 1), d2, 4, &slope_levels);
        let land = Land {
            near: LandMap::empty(),
            far: land,
        };
        let zeros = vec![0_u8; detail.land as usize * detail.land as usize * 4];
        let land_view = flat(
            wgpu::TextureFormat::Rg16Float,
            (detail.land, detail.land, 1),
            d2,
            4,
            &[&zeros],
        );
        let far_view = flat(
            HDR,
            (FAR_MAP, FAR_MAP, 1),
            d2,
            8,
            &[bytemuck::cast_slice(&land.far.texels)],
        );
        let earth = landscape::earth();
        let earth_view = flat(
            wgpu::TextureFormat::R16Float,
            (landscape::EARTH_MAP.0, landscape::EARTH_MAP.1, 1),
            d2,
            2,
            &[bytemuck::cast_slice(&earth)],
        );
        let cloud_view = flat(
            rgba8,
            (CLOUD_SIZE, CLOUD_SIZE, CLOUD_SIZE),
            wgpu::TextureDimension::D3,
            4,
            &[&clouds],
        );
        let sampler = |address, anisotropy| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                address_mode_w: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Linear,
                anisotropy_clamp: anisotropy,
                ..Default::default()
            })
        };
        let tiled = sampler(wgpu::AddressMode::Repeat, 8);
        // The ground reads a dozen textures per pixel, mostly at flat angles.
        let ground = sampler(wgpu::AddressMode::Repeat, 2);
        let clamped = sampler(wgpu::AddressMode::ClampToEdge, 1);
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let globals = gpu::buffer(&device, &[Globals::zeroed()], uniform);
        let globals_group = gpu::bind_group(
            &device,
            &layouts.globals,
            &[
                globals.as_entire_binding(),
                wgpu::BindingResource::Sampler(&tiled),
                wgpu::BindingResource::Sampler(&clamped),
                wgpu::BindingResource::TextureView(&sky_view),
                wgpu::BindingResource::TextureView(&noise_view),
                wgpu::BindingResource::TextureView(&land_view),
                wgpu::BindingResource::TextureView(&cloud_view),
                wgpu::BindingResource::TextureView(&far_view),
                wgpu::BindingResource::TextureView(&earth_view),
                wgpu::BindingResource::TextureView(&slope_view),
                wgpu::BindingResource::Sampler(&ground),
            ],
        );

        let shadow_map = gpu::target(&device, (detail.shadows, detail.shadows), DEPTH, 1, 3);
        let shadow_view = shadow_map.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let shadow_layers = (0..3)
            .map(|layer| {
                shadow_map.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_group = gpu::bind_group(
            &device,
            &layouts.shadow,
            &[
                wgpu::BindingResource::TextureView(&shadow_view),
                wgpu::BindingResource::Sampler(&compare),
            ],
        );
        let cascades = (0..3)
            .map(|_| {
                let buffer = gpu::buffer(&device, &[[[0.0_f32; 4]; 6]], uniform);
                let group = gpu::bind_group(
                    &device,
                    &layouts.cascade,
                    &[
                        buffer.as_entire_binding(),
                        wgpu::BindingResource::Sampler(&tiled),
                    ],
                );
                (buffer, group)
            })
            .collect();
        let screens = std::array::from_fn(|_| ready.screen(&device));
        progress.step();

        let panel_view = gpu::view(&gpu::target(
            &device,
            PANEL_SIZE,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            1,
            1,
        ));
        let mut first = 0;
        let models: Vec<GpuModel> = models
            .into_iter()
            .enumerate()
            .map(|(index, model)| {
                let live = (index == ModelId::Cockpit as usize).then_some(&panel_view);
                let defaults = (&blank, &straight, live);
                let model = upload(&device, &queue, &layouts.material, model, first, defaults);
                first += model.parts.len();
                model
            })
            .collect();
        let bins = std::array::from_fn(|_| vec![Vec::new(); first]);
        let vertex = wgpu::BufferUsages::VERTEX;
        let indices = landscape::tile_indices();
        let sea = sea_indices();
        let targets = Targets::new(&device, &layouts, &blank, size);
        Ok(Self {
            targets,
            tile_indices: (
                gpu::buffer(&device, &indices, wgpu::BufferUsages::INDEX),
                indices.len() as u32,
            ),
            sea_indices: (
                gpu::buffer(&device, &sea, wgpu::BufferUsages::INDEX),
                sea.len() as u32,
            ),
            instances: std::array::from_fn(|_| Stream::new(&device, vertex)),
            sprite_stream: Stream::new(&device, vertex),
            plume_stream: Stream::new(&device, vertex),
            tile_stream: Stream::new(&device, vertex),
            card_stream: Stream::new(&device, vertex),
            ink_stream: Stream::new(&device, vertex),
            panel_stream: Stream::new(&device, vertex),
            device,
            queue,
            pipelines,
            layouts,
            globals,
            globals_group,
            shadow_group,
            shadow_layers,
            cascades,
            detail,
            models,
            bins,
            screens,
            panel_view,
            streamer: Streamer::new(sun, detail.land),
            tiles: HashMap::new(),
            groves: HashMap::new(),
            districts: HashMap::new(),
            land,
            land_texture: land_view.texture().clone(),
            sweep: 0,
            sky,
            sun,
            previous: None,
            stats: Stats::default(),
        })
    }

    /// Device used for the surface and for reading pixels back.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Queue of the device.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Changes the output size.
    pub(crate) fn resize(&mut self, size: (u32, u32)) {
        if size != self.targets.size && size.0 > 0 && size.1 > 0 {
            let layout = gpu::Layout {
                size: (1, 1, 1),
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                texel: 4,
            };
            let blank = gpu::texture(&self.device, &self.queue, &layout, &[&[0; 4]]);
            self.targets = Targets::new(&self.device, &self.layouts, &blank, size);
        }
    }

    /// Loads all scenery around a point before the first frame.
    pub(crate) fn preload(&mut self, camera: DVec3) {
        loop {
            self.stream(camera, usize::MAX);
            if !self.streamer.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
    }

    /// Requests and uploads scenery; returns the tiles to draw.
    fn stream(&mut self, camera: DVec3, limit: usize) -> Vec<TileKey> {
        let vertex = wgpu::BufferUsages::VERTEX;
        for built in self.streamer.collect(limit) {
            match built {
                Built::Tile(key, mesh) => {
                    let tile = GpuTile {
                        vertices: gpu::buffer(&self.device, &mesh.vertices, vertex),
                        low: mesh.low,
                        high: mesh.high,
                    };
                    self.tiles.insert(key, tile);
                }
                Built::Grove(key, grove) => {
                    let cards = std::array::from_fn(|kind| {
                        let packed: Vec<_> = grove.trees[kind].iter().map(|t| t.packed()).collect();
                        (!packed.is_empty()).then(|| gpu::buffer(&self.device, &packed, vertex))
                    });
                    self.groves.insert(key, GpuGrove { grove, cards });
                }
                Built::District(key, district) => {
                    let houses = &district.houses;
                    let buffer = (!houses.is_empty())
                        .then(|| gpu::buffer(&self.device, houses.as_slice(), vertex));
                    let district = GpuDistrict {
                        houses: buffer,
                        count: houses.len() as u32,
                        low: district.low,
                        high: district.high,
                    };
                    self.districts.insert(key, district);
                }
                Built::Land(map) => {
                    let side = self.detail.land;
                    self.queue.write_texture(
                        self.land_texture.as_image_copy(),
                        bytemuck::cast_slice(&map.texels),
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(side * 4),
                            rows_per_image: Some(side),
                        },
                        self.land_texture.size(),
                    );
                    self.land.near = map;
                    self.land.near.texels = Vec::new();
                }
            }
        }
        let centre = self.land.near.centre;
        if (camera.x - centre.0).abs().max((camera.z - centre.1).abs()) > 6_500.0 {
            self.streamer.map(camera);
        }
        self.sweep += 1;
        if self.sweep > 90 {
            self.sweep = 0;
            self.forget(camera);
        }
        self.streamer
            .select(camera)
            .into_iter()
            .map(|(key, ..)| key)
            .collect()
    }

    /// Frees scenery that the camera has left far behind.
    fn forget(&mut self, camera: DVec3) {
        let streamer = &mut self.streamer;
        self.tiles.retain(|key, _| {
            let keep = !key.is_far(camera);
            if !keep {
                streamer.forget_tile(key);
            }
            keep
        });
        let near = |key: &(i32, i32), side: f64, range: f64| {
            let gap = |index: i32, v: f64| (f64::from(index) + 0.5) * side - v;
            gap(key.0, camera.x).hypot(gap(key.1, camera.z)) < range * 1.25 + side * 2.0
        };
        self.groves.retain(|key, _| {
            let keep = near(key, CHUNK, landscape::TREE_RANGE);
            if !keep {
                streamer.forget_grove(key);
            }
            keep
        });
        let range = self.detail.cities;
        self.districts.retain(|key, _| {
            let keep = near(key, DISTRICT, range);
            if !keep {
                streamer.forget_district(key);
            }
            keep
        });
    }

    fn collect_models(&mut self, frame: &Frame, frustum: &Frustum, zoom: f32) {
        let camera = frame.eye.position;
        let props = &self.models[ModelId::Airbase as usize].places;
        let mut draws: Vec<Placed> = Vec::new();
        for airport in iran::airports() {
            let place = DVec3::new(airport.east, airport.elevation(), -airport.north) - camera;
            if place.length() > 38_000.0 {
                continue;
            }
            let turn = Quat::from_rotation_y(-airport.heading.to_radians() as f32);
            let field = Mat4::from_rotation_translation(turn, place.as_vec3());
            draws.push((ModelId::Airbase as usize, field, &[], 0.0, 1.0));
            draws.extend(props.iter().filter_map(|(name, pose)| {
                let model = MODEL_NAMES.iter().position(|n| n == name)?;
                Some((model, field * *pose, &[][..], 0.0, 1.0))
            }));
        }
        let turned = |model: ModelId, place: DVec3, turn: f32| {
            let shift = (place - camera).as_vec3();
            let pose = Mat4::from_rotation_translation(Quat::from_rotation_y(turn), shift);
            (model as usize, pose, &[][..], 0.0, 1.0)
        };
        let monument = |model: ModelId, place: DVec3| turned(model, place, 0.0);
        for (model, site) in [
            (ModelId::MiladTower, &iran::MILAD),
            (ModelId::AzadiTower, &iran::AZADI),
            (ModelId::Persepolis, &iran::PERSEPOLIS),
        ] {
            let ground = terrain::height(site.north, site.east);
            draws.push(monument(model, DVec3::new(site.east, ground, -site.north)));
        }
        for city in &iran::CITIES {
            let (north, east) = iran::mosque(city);
            let place = DVec3::new(east, terrain::height(north, east), -north);
            if place.distance(camera) < 30_000.0 {
                draws.push(monument(ModelId::Mosque, place));
            }
        }
        // The quay runs from south-east to north-west; its edge is the shore.
        let port = DVec3::new(iran::HARBOUR.east, 0.0, -iran::HARBOUR.north);
        let shore = std::f32::consts::FRAC_PI_4;
        draws.push(turned(ModelId::Harbour, port, shore));
        draws.push(monument(
            ModelId::SpaceStation,
            renderer::world_to_render(space::STATION),
        ));
        draws.extend(frame.draws.iter().map(|draw| {
            let place = (draw.position - camera).as_vec3();
            let matrix = Mat4::from_rotation_translation(draw.rotation, place);
            let still = if draw.tracked { 0.0 } else { 1.0 };
            (
                draw.model as usize,
                matrix,
                &draw.motions[..],
                draw.heat,
                still,
            )
        }));
        for (index, matrix, motions, heat, still) in draws {
            let model = &self.models[index];
            let place = matrix.w_axis.truncate();
            let distance = place.length().max(1.0);
            let angle = model.radius / distance * zoom;
            let seen = globe::bend(place, camera.y);
            let visible = frustum.sees(seen, model.radius) && angle > 0.0006;
            let level = level_for(angle, model.levels);
            let shadow_level = 1.min(model.levels - 1);
            if !visible {
                self.stats.culled += 1;
            }
            for (part_index, part) in model.parts.iter().enumerate() {
                let motion = motions
                    .iter()
                    .find(|(prefix, _)| part.group.starts_with(prefix))
                    .map(|(_, motion)| *motion);
                let pose = match motion {
                    Some(Motion::Hide) => continue,
                    Some(Motion::Turn(angle)) => part.pose * Mat4::from_rotation_x(angle),
                    Some(Motion::Wheel { steer, spin }) => {
                        part.pose * Mat4::from_rotation_y(-steer) * Mat4::from_rotation_x(-spin)
                    }
                    Some(Motion::Leg(angle, lift)) => {
                        Mat4::from_translation(vec3(0.0, lift, 0.0))
                            * part.pose
                            * Mat4::from_rotation_x(angle)
                    }
                    None => part.pose,
                };
                let instance = Instance::new(matrix * pose, [heat, 0.0, 0.0, still]);
                let bin = model.first + part_index;
                if visible && part.level == level {
                    self.bins[0][bin].push(instance);
                }
                if part.kind == MaterialKind::Glass || index == ModelId::Airbase as usize {
                    continue;
                }
                if part.level == 0 && distance < 90.0 {
                    self.bins[1][bin].push(instance);
                }
                if part.level == shadow_level && distance < 2_200.0 {
                    self.bins[2][bin].push(instance);
                }
            }
        }
    }

    /// Sorts trees into meshes and impostor cards.
    ///
    /// Returns the cards of whole groves: key, kind and count.
    fn collect_trees(
        &mut self,
        camera: DVec3,
        frustum: &Frustum,
        cards: &mut [Vec<[f32; 4]>; 3],
    ) -> Vec<((i32, i32), usize, u32)> {
        let mut far = Vec::new();
        let first = ModelId::TreePine as usize;
        if camera.y - self.ground_below(camera) > landscape::TREE_RANGE * 0.8 {
            return far;
        }
        for key in self.streamer.groves(camera) {
            let Some(cell) = self.groves.get(&key) else {
                continue;
            };
            let place = (cell.grove.centre - camera).as_vec3();
            let distance = f64::from(vec3(place.x, 0.0, place.z).length());
            let near = distance < 440.0 + CHUNK * 0.75;
            let radius = CHUNK * 0.75;
            if !near
                && (!frustum.sees(globe::bend(place, camera.y), radius as f32 + 60.0)
                    || self.land.hides(camera, cell.grove.centre, 90.0))
            {
                self.stats.culled += 1;
                continue;
            }
            // Distant forests keep a share of their trees.
            let keep = (1.25 - distance / landscape::TREE_RANGE).clamp(0.22, 1.0);
            for kind in 0..3 {
                let trees = &cell.grove.trees[kind];
                if !near {
                    let range = if kind == 2 {
                        2_600.0
                    } else {
                        landscape::TREE_RANGE
                    };
                    let count = (trees.len() as f64 * keep * self.detail.trees) as u32;
                    if distance < range && count > 0 {
                        far.push((key, kind, count));
                        self.stats.trees += count;
                    }
                    continue;
                }
                let model = &self.models[first + kind];
                for tree in trees {
                    let rel = (tree.position - camera).as_vec3();
                    let d = rel.length();
                    let size = model.radius * tree.scale;
                    let seen = frustum.sees(rel + Vec3::Y * size * 0.5, size);
                    if d > 380.0 && seen {
                        cards[kind].push(tree.packed());
                        self.stats.trees += 1;
                    }
                    if d > 440.0 {
                        continue;
                    }
                    let matrix = Mat4::from_scale_rotation_translation(
                        Vec3::splat(tree.scale),
                        Quat::from_rotation_y(tree.yaw),
                        rel,
                    );
                    // Levels cross-fade with a dither pattern.
                    let fade = |start: f32, end: f32| ((d - start) / (end - start)).clamp(0.0, 1.0);
                    let near_level = fade(75.0, 95.0);
                    for (index, part) in model.parts.iter().enumerate() {
                        let bin = model.first + index;
                        let hidden = match part.level {
                            0 => near_level,
                            1 => fade(380.0, 440.0).max(if d < 75.0 { 1.0 } else { 0.0 }),
                            _ => 1.0,
                        };
                        let instance = Instance::new(matrix, [0.0, hidden, 0.0, 1.0]);
                        if seen && hidden < 1.0 {
                            self.bins[0][bin].push(instance);
                            self.stats.trees += u32::from(part.kind == MaterialKind::Leaf);
                        }
                        if part.level == 1 && d < 330.0 {
                            self.bins[2][bin].push(instance);
                            if d < 60.0 {
                                self.bins[1][bin].push(instance);
                            }
                        }
                    }
                }
            }
        }
        far
    }

    /// Height of the land below the camera, or of the sea.
    fn ground_below(&self, camera: DVec3) -> f64 {
        terrain::height(-camera.z, camera.x).max(0.0)
    }

    /// Districts in view with the number of buildings to draw, and those that
    /// cast shadows close by.
    fn collect_houses(&mut self, camera: DVec3, frustum: &Frustum) -> [Vec<((i32, i32), u32)>; 3] {
        let range = self.detail.cities;
        let mut out = [Vec::new(), Vec::new(), Vec::new()];
        if camera.y - self.ground_below(camera) > range {
            return out;
        }
        for key in self.streamer.districts(camera, range) {
            let Some(district) = self.districts.get(&key).filter(|d| d.count > 0) else {
                continue;
            };
            let corner = DVec3::new(f64::from(key.0), 0.0, f64::from(key.1)) * DISTRICT;
            let middle = f64::from(district.low + district.high) / 2.0;
            let centre = corner + DVec3::new(DISTRICT / 2.0, middle, DISTRICT / 2.0);
            let place = (centre - camera).as_vec3();
            let distance = f64::from(place.length());
            let radius = DISTRICT * 0.75 + f64::from(district.high - district.low) / 2.0;
            if distance < 2_000.0 {
                out[2].push((key, district.count));
                // The middle shadow map reaches only a few streets.
                if distance < radius + 330.0 {
                    out[1].push((key, district.count));
                }
            }
            if distance > range
                || !frustum.sees(globe::bend(place, camera.y), radius as f32)
                || self.land.hides(camera, centre, radius)
            {
                self.stats.culled += 1;
                continue;
            }
            // Far away only the taller buildings stand out from the streets.
            let keep = (1.35 - distance / range).clamp(0.3, 1.0);
            let count = (f64::from(district.count) * keep).ceil() as u32;
            self.stats.houses += count;
            out[0].push((key, count));
        }
        out
    }

    /// Returns the number of draws and of triangles.
    fn draw_houses(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        list: &[((i32, i32), u32)],
    ) -> (u32, u64) {
        let mut done = (0, 0);
        for (key, count) in list {
            let district = self.districts.get(key);
            if let Some(houses) = district.and_then(|d| d.houses.as_ref()) {
                pass.set_vertex_buffer(0, houses.slice(..));
                pass.draw(0..30, 0..*count);
                done.0 += 1;
                done.1 += u64::from(*count) * 10;
            }
        }
        done
    }

    /// Renders one frame into `output`.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn render(&mut self, frame: &Frame, output: &wgpu::TextureView, wait: bool) {
        let (width, height) = self.targets.size;
        let aspect = width as f32 / height as f32;
        let camera = frame.eye.position;
        self.stats = Stats::default();
        if wait {
            self.preload(camera);
        }
        let tiles = self.stream(camera, if wait { usize::MAX } else { 8 });
        let frustum = Frustum::new(&frame.eye, aspect);
        let view = Mat4::from_quat(frame.eye.rotation.inverse());
        let view_proj = projection(frame.eye.fov, aspect) * view;
        let forward = (frame.eye.rotation * Vec3::NEG_Z).as_dvec3();

        for bins in &mut self.bins {
            bins.iter_mut().for_each(Vec::clear);
        }
        self.collect_models(frame, &frustum, 0.95 / (frame.eye.fov * 0.5).tan() * 0.55);
        let mut cards: [Vec<[f32; 4]>; 3] = Default::default();
        let far_groves = self.collect_trees(camera, &frustum, &mut cards);
        let [mut houses, close, around] = self.collect_houses(camera, &frustum);
        let shading_houses = [Vec::new(), close, around];
        let [pines, oaks, shrubs] = &cards;
        let card_ranges = [
            0..pines.len() as u32,
            pines.len() as u32..(pines.len() + oaks.len()) as u32,
            (pines.len() + oaks.len()) as u32..(pines.len() + oaks.len() + shrubs.len()) as u32,
        ];
        self.card_stream
            .write(&self.device, &self.queue, &cards.concat());

        // One instance range per part and list.
        let mut ranges: [Vec<(usize, usize, std::ops::Range<u32>)>; 3] = Default::default();
        for list in 0..3 {
            let mut packed = Vec::new();
            for (model_index, model) in self.models.iter().enumerate() {
                for part in 0..model.parts.len() {
                    let bin = &self.bins[list][model.first + part];
                    if !bin.is_empty() {
                        let start = packed.len() as u32;
                        packed.extend_from_slice(bin);
                        ranges[list].push((model_index, part, start..packed.len() as u32));
                    }
                }
            }
            self.instances[list].write(&self.device, &self.queue, &packed);
        }

        // Near scenery first: what it hides is then never shaded.
        let away = |east: f64, south: f64| (east - camera.x).hypot(south - camera.z);
        houses.sort_by_key(|((x, z), _)| {
            let middle = |index: i32| (f64::from(index) + 0.5) * DISTRICT;
            away(middle(*x), middle(*z)) as i64
        });
        let mut tiles = tiles;
        tiles.sort_by_key(|key| {
            let (corner, half) = (key.corner(), f64::from(key.span()) / 2.0);
            (away(corner.x + half, corner.z + half) - half) as i64
        });
        // Terrain tiles in view and not behind a ridge.
        let mut visible = Vec::new();
        let mut offsets = Vec::new();
        for key in tiles {
            let Some(tile) = self.tiles.get(&key) else {
                continue;
            };
            let corner = (key.corner() - camera).as_vec3();
            let size = key.span();
            let low = corner + vec3(0.0, tile.low, 0.0);
            let high = corner + vec3(size, tile.high, size);
            let centre = key.corner()
                + DVec3::new(
                    f64::from(size) / 2.0,
                    f64::from(tile.high),
                    f64::from(size) / 2.0,
                );
            let sunk = bent_box(low, high, camera.y);
            let hidden = tile.high < -45.0
                || !frustum.sees_box(sunk.0, sunk.1)
                || self.land.hides(camera, centre, f64::from(size) * 0.7);
            if hidden {
                self.stats.culled += 1;
                continue;
            }
            offsets.push([corner.x, corner.y, corner.z, key.step()]);
            visible.push(key);
        }
        self.stats.tiles = visible.len() as u32;
        self.tile_stream.write(&self.device, &self.queue, &offsets);

        // District of the camera, and the camera inside it.
        let district = (camera / DISTRICT).floor();
        let inside = camera - district * DISTRICT;
        let cell = [
            district.x as f32,
            district.z as f32,
            inside.x as f32,
            inside.z as f32,
        ];
        let position = camera.as_vec3();

        // Shadows: the subject, its surroundings, and the airfield.
        let subject = if frame.subject.distance(camera) < 80.0 {
            frame.subject
        } else {
            camera + forward * 14.0
        };
        let matrices = [
            (subject, (17.0, 60.0)),
            (camera + forward * 95.0, (130.0, 400.0)),
            (camera + forward * 640.0, (900.0, 1_500.0)),
        ]
        .map(|(centre, extent)| cascade(self.sun, centre, camera, extent, self.detail.shadows));
        for (matrix, (buffer, _)) in matrices.iter().zip(&self.cascades) {
            let m = matrix.to_cols_array_2d();
            let place = [0.0, position.y, 0.0, 0.0];
            self.queue.write_buffer(
                buffer,
                0,
                bytemuck::cast_slice(&[m[0], m[1], m[2], m[3], cell, place]),
            );
        }

        let (previous, last_camera) = self.previous.unwrap_or((view_proj, camera));
        self.previous = Some((view_proj, camera));
        let mut flashes = frame.flashes.clone();
        flashes.sort_by(|a, b| b.color.length().total_cmp(&a.color.length()));
        let flash = |i: usize| flashes.get(i).copied().unwrap_or_default();
        let sun_color = self.sky.sun_color;
        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            prev_view_proj: previous.to_cols_array_2d(),
            shadow: matrices.map(|m| m.to_cols_array_2d()),
            camera: position.extend((frame.time % 3_600.0) as f32).to_array(),
            sun: self.sun.extend(frame.exposure).to_array(),
            sun_color: sun_color.extend(0.545).to_array(),
            size: [
                width as f32,
                height as f32,
                1.0 / width as f32,
                1.0 / height as f32,
            ],
            lens: [frame.focus.0, frame.focus.1, frame.shutter, NEAR],
            moved: (camera - last_camera)
                .as_vec3()
                .extend(frame.warp.clamp(0.0, 1.0))
                .to_array(),
            light: std::array::from_fn(|i| {
                let f = flash(i);
                (f.position - camera).as_vec3().extend(f.radius).to_array()
            }),
            light_color: std::array::from_fn(|i| flash(i).color.extend(0.0).to_array()),
            sh: self.sky.harmonics,
            space: [
                smooth(camera.y, 18_000.0, 90_000.0),
                (globe::RADIUS / (globe::RADIUS + camera.y.max(0.0))).acos() as f32,
                smooth(camera.y, 7_000.0, 15_000.0),
                self.ground_below(camera) as f32,
            ],
            wrap: [
                camera.x.rem_euclid(8_192.0) as f32,
                camera.z.rem_euclid(8_192.0) as f32,
                0.0,
                0.0,
            ],
            window: [
                self.land.near.centre.0 as f32,
                self.land.near.centre.1 as f32,
                (1.0 / WINDOW) as f32,
                // Phones draw clouds and occlusion with fewer samples.
                if self.detail == Detail::PHONE {
                    1.0
                } else {
                    0.0
                },
            ],
            field: {
                let airport = iran::nearest_airport(-camera.z, camera.x);
                let (sin, cos) = airport.heading.to_radians().sin_cos();
                [
                    (airport.east - camera.x) as f32,
                    (-airport.north - camera.z) as f32,
                    sin as f32,
                    cos as f32,
                ]
            },
            cell,
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        let streams: Vec<[[f32; 4]; 5]> = frame
            .streams
            .iter()
            .map(|s| {
                let place = (s.position - camera).as_vec3();
                let i = Instance::new(Mat4::from_rotation_translation(s.rotation, place), s.shape);
                [i.rows[0], i.rows[1], i.rows[2], s.shape, s.state]
            })
            .collect();
        self.plume_stream.write(&self.device, &self.queue, &streams);
        self.sprite_stream
            .write(&self.device, &self.queue, &frame.sprites);
        self.ink_stream
            .write(&self.device, &self.queue, frame.overlay.vertices());
        let screen = |w: u32, h: u32| [w as f32, h as f32, 0.0, 0.0];
        self.queue.write_buffer(
            &self.screens[0].0,
            0,
            bytemuck::cast_slice(&screen(width, height)),
        );
        self.queue.write_buffer(
            &self.screens[1].0,
            0,
            bytemuck::cast_slice(&screen(PANEL_SIZE.0, PANEL_SIZE.1)),
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        if let Some(panels) = &frame.panels {
            self.panel_stream
                .write(&self.device, &self.queue, panels.vertices());
            let mut pass = begin(&mut encoder, &self.panel_view, Some(wgpu::Color::BLACK));
            self.draw_ink(
                &mut pass,
                &self.pipelines.panels,
                1,
                &self.panel_stream,
                panels,
            );
        }

        for (index, layer) in self.shadow_layers.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                depth_stencil_attachment: Some(depth_attachment(layer, 1.0)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.cascades[index].1, &[]);
            let list = if index == 0 { 1 } else { 2 };
            pass.set_vertex_buffer(1, self.instances[list].slice());
            for (model, part, range) in &ranges[list] {
                let part = &self.models[*model].parts[*part];
                let masked = matches!(part.kind, MaterialKind::Leaf);
                pass.set_pipeline(if masked {
                    &self.pipelines.shadow_masked
                } else {
                    &self.pipelines.shadow
                });
                self.stats.triangles += self.draw_part(&mut pass, part, range.clone(), 1);
                self.stats.draws += 1;
            }
            if !shading_houses[index].is_empty() {
                pass.set_pipeline(&self.pipelines.city_shadow);
                let (draws, triangles) = self.draw_houses(&mut pass, &shading_houses[index]);
                self.stats.draws += draws;
                self.stats.triangles += triangles;
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.scene_ms,
                    depth_slice: None,
                    resolve_target: Some(&self.targets.scene),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(depth_attachment(&self.targets.depth_ms, 0.0)),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_bind_group(1, &self.shadow_group, &[]);
            pass.set_vertex_buffer(1, self.instances[0].slice());
            for (model, part, range) in &ranges[0] {
                let part = &self.models[*model].parts[*part];
                let set = match part.kind {
                    MaterialKind::Glass | MaterialKind::Impostor => continue,
                    MaterialKind::Leaf => &self.pipelines.masked,
                    _ => &self.pipelines.solid,
                };
                pass.set_pipeline(&set[usize::from(part.double_sided)]);
                self.stats.triangles += self.draw_part(&mut pass, part, range.clone(), 2);
                self.stats.draws += 1;
            }
            // Trees as cards: near ones from this frame, far ones per grove.
            pass.set_pipeline(&self.pipelines.impostor);
            let first = ModelId::TreePine as usize;
            let card = |kind: usize| {
                self.models[first + kind]
                    .parts
                    .iter()
                    .find(|part| part.kind == MaterialKind::Impostor)
            };
            for (kind, range) in card_ranges.into_iter().enumerate() {
                if let (Some(part), false) = (card(kind), range.is_empty()) {
                    pass.set_vertex_buffer(1, self.card_stream.slice());
                    self.stats.triangles += self.draw_part(&mut pass, part, range, 2);
                    self.stats.draws += 1;
                }
            }
            for (key, kind, count) in far_groves {
                let buffer = self.groves.get(&key).and_then(|g| g.cards[kind].as_ref());
                if let (Some(part), Some(buffer)) = (card(kind), buffer) {
                    pass.set_vertex_buffer(1, buffer.slice(..));
                    self.stats.triangles += self.draw_part(&mut pass, part, 0..count, 2);
                    self.stats.draws += 1;
                }
            }
            if !visible.is_empty() {
                pass.set_pipeline(&self.pipelines.terrain);
                pass.set_vertex_buffer(1, self.tile_stream.slice());
                pass.set_index_buffer(self.tile_indices.0.slice(..), wgpu::IndexFormat::Uint32);
                for (index, key) in visible.iter().enumerate() {
                    pass.set_vertex_buffer(0, self.tiles[key].vertices.slice(..));
                    let index = index as u32;
                    pass.draw_indexed(0..self.tile_indices.1, 0, index..index + 1);
                    self.stats.triangles += u64::from(self.tile_indices.1 / 3);
                    self.stats.draws += 1;
                }
            }
            if !houses.is_empty() {
                pass.set_pipeline(&self.pipelines.city);
                let (draws, triangles) = self.draw_houses(&mut pass, &houses);
                self.stats.draws += draws;
                self.stats.triangles += triangles;
            }
            pass.set_pipeline(&self.pipelines.ocean);
            pass.set_index_buffer(self.sea_indices.0.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.sea_indices.1, 0, 0..1);
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            self.stats.draws += 2;
            self.stats.triangles += u64::from(self.sea_indices.1 / 3);
        }

        let t = &self.targets;
        let p = &self.pipelines;
        self.fullscreen(&mut encoder, &t.occlusion, &p.ssao, &t.ssao_group);
        self.fullscreen(&mut encoder, &t.clouds, &p.clouds, &t.depth_group);
        self.fullscreen(&mut encoder, &t.composed, &p.compose, &t.compose_group);

        {
            let mut pass = begin(&mut encoder, &t.composed, None);
            pass.set_bind_group(0, &self.globals_group, &[]);
            let stream_count = streams.len() as u32;
            // Plumes first: canopy glass and smoke are usually in front.
            if stream_count > 0 {
                pass.set_pipeline(&p.plume);
                pass.set_bind_group(1, &t.depth_group, &[]);
                pass.set_vertex_buffer(0, self.plume_stream.slice());
                pass.draw(0..36, 0..stream_count);
            }
            pass.set_pipeline(&p.glass);
            pass.set_bind_group(1, &self.shadow_group, &[]);
            pass.set_bind_group(3, &t.depth_group, &[]);
            pass.set_vertex_buffer(1, self.instances[0].slice());
            for (model, part, range) in &ranges[0] {
                let part = &self.models[*model].parts[*part];
                if part.kind == MaterialKind::Glass {
                    self.draw_part(&mut pass, part, range.clone(), 2);
                }
            }
            if !frame.sprites.is_empty() {
                pass.set_pipeline(&p.sprites);
                pass.set_bind_group(1, &t.depth_group, &[]);
                pass.set_vertex_buffer(0, self.sprite_stream.slice());
                pass.draw(0..6, 0..frame.sprites.len() as u32);
            }
        }
        {
            let mut pass = begin(&mut encoder, &t.haze, Some(wgpu::Color::TRANSPARENT));
            if !streams.is_empty() {
                pass.set_bind_group(0, &self.globals_group, &[]);
                pass.set_pipeline(&p.haze);
                pass.set_bind_group(1, &t.depth_group, &[]);
                pass.set_vertex_buffer(0, self.plume_stream.slice());
                for (index, stream) in frame.streams.iter().enumerate() {
                    if stream.state[2] < 0.5 {
                        let index = index as u32;
                        pass.draw(0..36, index..index + 1);
                    }
                }
            }
        }
        self.fullscreen(&mut encoder, &t.lens, &p.lens, &t.lens_group);
        for (view, group) in t.bloom.iter().zip(&t.down_groups) {
            self.fullscreen(&mut encoder, view, &p.down, group);
        }
        for level in (0..BLOOM_LEVELS - 1).rev() {
            let mut pass = begin(&mut encoder, &t.bloom[level], None);
            pass.set_blend_constant(wgpu::Color {
                r: 0.72,
                g: 0.72,
                b: 0.72,
                a: 0.72,
            });
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_pipeline(&p.up);
            pass.set_bind_group(1, &t.up_groups[level], &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = begin(&mut encoder, output, Some(wgpu::Color::BLACK));
            pass.set_bind_group(0, &self.globals_group, &[]);
            pass.set_pipeline(&p.grade);
            pass.set_bind_group(1, &t.grade_group, &[]);
            pass.draw(0..3, 0..1);
            self.draw_ink(&mut pass, &p.overlay, 0, &self.ink_stream, &frame.overlay);
        }
        self.queue.submit([encoder.finish()]);
    }

    fn fullscreen(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
    ) {
        let mut pass = begin(encoder, view, Some(wgpu::Color::BLACK));
        pass.set_bind_group(0, &self.globals_group, &[]);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_ink(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        screen: usize,
        stream: &Stream,
        canvas: &Canvas,
    ) {
        let vertices: &[Ink] = canvas.vertices();
        if !vertices.is_empty() {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.screens[screen].1, &[]);
            pass.set_vertex_buffer(0, stream.slice());
            pass.draw(0..vertices.len() as u32, 0..1);
        }
    }

    fn draw_part(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        part: &GpuPart,
        range: std::ops::Range<u32>,
        slot: u32,
    ) -> u64 {
        pass.set_bind_group(slot, &part.material, &[]);
        pass.set_vertex_buffer(0, part.vertices.slice(..));
        pass.set_index_buffer(part.indices.slice(..), wgpu::IndexFormat::Uint32);
        let instances = u64::from(range.end - range.start);
        pass.draw_indexed(0..part.count, 0, range);
        u64::from(part.count / 3) * instances
    }
}

/// Where the airbase model of the island stands, in the render frame.
#[cfg(not(target_os = "ios"))]
pub(crate) fn airbase_position() -> DVec3 {
    use simulation::terrain::airbase;
    DVec3::new(airbase::EAST, airbase::ELEVATION, -airbase::NORTH)
}

/// Smooth step from 0 to 1.
fn smooth(v: f64, start: f64, end: f64) -> f32 {
    let t = ((v - start) / (end - start)).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

/// Box around a tile before and after the ground bends.
fn bent_box(low: Vec3, high: Vec3, altitude: f64) -> (Vec3, Vec3) {
    let (mut a, mut b) = (low, high);
    for i in 0..8 {
        let pick = |bit: usize, l: f32, h: f32| if i & bit == 0 { l } else { h };
        let corner = vec3(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        );
        let p = globe::bend(corner, altitude);
        (a, b) = (a.min(p), b.max(p));
    }
    (a, b)
}

/// Triangles of the polar grid of the sea; see `ocean.wgsl`.
fn sea_indices() -> Vec<u32> {
    (0..230_u32)
        .flat_map(|ring| (0..320_u32).map(move |sector| ring * 321 + sector))
        .flat_map(|i| [i, i + 321, i + 1, i + 1, i + 321, i + 322])
        .collect()
}

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear: Option<wgpu::Color>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

fn depth_attachment(
    view: &wgpu::TextureView,
    clear: f32,
) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(clear),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

/// Slopes of the green and blue noise, so that relief needs one read, not four.
fn noise_slopes(noise: &[u8]) -> Vec<u8> {
    let side = NOISE_SIZE as usize;
    let at =
        |x: usize, y: usize, c: usize| f32::from(noise[((y % side) * side + x % side) * 4 + c]);
    let mut out = Vec::with_capacity(noise.len());
    for y in 0..side {
        for x in 0..side {
            for c in [1, 2] {
                let across = at(x + 4, y, c) - at(x + side - 4, y, c);
                let down = at(x, y + 4, c) - at(x, y + side - 4, c);
                out.extend([across, down].map(|d| (127.5 + d).round().clamp(0.0, 255.0) as u8));
            }
        }
    }
    out
}

/// Mip levels of the tiling noise, by box filter.
fn mip_noise(base: Vec<u8>) -> Vec<Vec<u8>> {
    let mut levels = vec![base];
    let mut n = NOISE_SIZE as usize;
    while n > 1 {
        let source = levels.last().expect("the chain starts with the base level");
        let half = n / 2;
        let mut next = vec![0_u8; half * half * 4];
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |dx, dy| u32::from(source[((y * 2 + dy) * n + x * 2 + dx) * 4 + c]);
                    let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
                    next[(y * half + x) * 4 + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        levels.push(next);
        n = half;
    }
    levels
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    model: Model,
    first: usize,
    (blank, straight, live): (
        &wgpu::TextureView,
        &wgpu::TextureView,
        Option<&wgpu::TextureView>,
    ),
) -> GpuModel {
    let views: Vec<_> = model
        .pictures
        .iter()
        .map(|picture| gpu::picture(device, queue, picture))
        .collect();
    let materials: Vec<wgpu::BindGroup> = model
        .materials
        .iter()
        .map(|m| {
            // The live displays replace the painted ones in the cockpit.
            let screen = live.filter(|_| m.name.starts_with("display"));
            let strength = if screen.is_some() { 1.5 } else { 1.0 };
            let emissive = if screen.is_some() {
                [1.0; 3]
            } else {
                m.emissive
            };
            let uniform = [
                m.base,
                [emissive[0], emissive[1], emissive[2], strength],
                [m.metallic, m.roughness, m.cutoff, m.kind as u8 as f32],
            ];
            let buffer = gpu::buffer(device, &uniform, wgpu::BufferUsages::UNIFORM);
            let pick = |index: Option<usize>, other| index.map_or(other, |i| &views[i]);
            gpu::bind_group(
                device,
                layout,
                &[
                    buffer.as_entire_binding(),
                    wgpu::BindingResource::TextureView(pick(m.albedo, blank)),
                    wgpu::BindingResource::TextureView(pick(m.orm, blank)),
                    wgpu::BindingResource::TextureView(pick(m.normal, straight)),
                    wgpu::BindingResource::TextureView(screen.unwrap_or(pick(m.glow, blank))),
                ],
            )
        })
        .collect();
    let parts = model
        .parts
        .into_iter()
        .map(|part| {
            let material = &model.materials[part.material];
            GpuPart {
                group: part.group,
                level: part.level,
                pose: part.pose,
                vertices: gpu::buffer(device, &part.vertices, wgpu::BufferUsages::VERTEX),
                indices: gpu::buffer(device, &part.indices, wgpu::BufferUsages::INDEX),
                count: part.indices.len() as u32,
                material: materials[part.material].clone(),
                kind: material.kind,
                double_sided: material.double_sided,
            }
        })
        .collect();
    GpuModel {
        parts,
        first,
        radius: model.radius,
        levels: model.levels,
        places: model.places,
    }
}

/// Rotation that turns +Z towards a direction.
pub(crate) fn along(direction: Vec3) -> Quat {
    let z = direction.normalize_or(Vec3::Z);
    let x = if z.y.abs() < 0.95 { Vec3::Y } else { Vec3::X }
        .cross(z)
        .normalize();
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shader_is_valid() {
        for (name, parts) in sources() {
            let source = parts.concat();
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(&source)));
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::all(),
            )
            .validate(&module)
            .unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(&source)));
        }
    }

    #[test]
    fn the_ground_shader_knows_the_cities() {
        let source = include_str!("shaders/terrain.wgsl");
        for c in &iran::CITIES {
            let line = format!(
                "vec4f({:.1}, {:.1}, {:.1}, {:.1})",
                c.east, -c.north, c.half_east, c.half_north
            );
            assert!(source.contains(&line), "{}: {line}", c.name);
        }
        let count = format!("CITY_COUNT = {};", iran::CITIES.len());
        assert!(source.contains(&count));
    }

    #[test]
    fn depth_is_one_at_the_near_plane_and_falls_with_distance() {
        let matrix = projection(1.0, 1.6);
        let depth = |z: f32| matrix.project_point3(vec3(0.0, 0.0, -z)).z;
        assert!((depth(NEAR) - 1.0).abs() < 1e-5);
        assert!(depth(10.0) > depth(1_000.0) && depth(100_000.0) > 0.0);
    }

    #[test]
    fn the_frustum_culls_what_is_behind_and_beside_the_camera() {
        let eye = Eye {
            position: DVec3::ZERO,
            rotation: Quat::IDENTITY,
            fov: 1.0,
        };
        let frustum = Frustum::new(&eye, 1.6);
        assert!(frustum.sees(vec3(0.0, 0.0, -50.0), 1.0));
        assert!(!frustum.sees(vec3(0.0, 0.0, 50.0), 1.0));
        assert!(!frustum.sees(vec3(90.0, 0.0, -20.0), 1.0));
        assert!(frustum.sees_box(vec3(-9.0, -9.0, -9.0), vec3(9.0, 9.0, 9.0)));
        assert!(!frustum.sees_box(vec3(-9.0, -9.0, 5.0), vec3(9.0, 9.0, 9.0)));
    }

    #[test]
    fn detail_falls_with_distance() {
        assert_eq!(level_for(0.5, 3), 0);
        assert_eq!(level_for(0.03, 3), 1);
        assert_eq!(level_for(0.002, 3), 2);
        assert_eq!(level_for(0.002, 1), 0);
    }

    #[test]
    fn cascades_centre_on_their_subject() {
        let sun = vec3(0.6, 0.5, -0.6).normalize();
        let camera = DVec3::new(1_000.0, 200.0, -3_000.0);
        let centre = camera + DVec3::new(5.0, -3.0, 8.0);
        let matrix = cascade(sun, centre, camera, (20.0, 60.0), 3_072);
        let p = matrix.transform_point3((centre - camera).as_vec3());
        assert!(p.x.abs() < 0.01 && p.y.abs() < 0.01 && (p.z - 0.5).abs() < 0.01);
        // Points nearer the sun are nearer in the map.
        let above = matrix.transform_point3((centre - camera).as_vec3() + sun * 10.0);
        assert!(above.z < p.z);
    }
}
