//! Backend-neutral rendering interface.
//!
//! The game builds a [`FramePacket`] each frame and hands it to a
//! [`Renderer`]. No GPU type appears here, so scene code can be tested without
//! an adapter. The web client draws with Three.js instead.
//!
//! Render space is right-handed and Y-up: `+X` east, `+Y` up, `-Z` north. Use
//! [`world_to_render`] and [`attitude_to_render`] to cross over from NED.

use std::fmt;

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DQuat, DVec3, Mat4, Quat, Vec3};

/// WGSL source of the bootstrap opaque pass.
pub const BOOTSTRAP_SHADER: &str = include_str!("../shaders/bootstrap.wgsl");

/// Rotation that maps NED axes onto render axes.
const NED_TO_RENDER: DMat3 = DMat3::from_cols(DVec3::NEG_Z, DVec3::X, DVec3::NEG_Y);

/// Converts a NED world vector to render axes.
pub fn world_to_render(v: DVec3) -> DVec3 {
    NED_TO_RENDER * v
}

/// Converts a body-to-NED attitude into a mesh rotation in render space.
///
/// Meshes are authored with `-Z` forward, `+X` right and `+Y` up.
pub fn attitude_to_render(attitude: DQuat) -> Quat {
    let axes = DQuat::from_mat3(&NED_TO_RENDER);
    (axes * attitude * axes.conjugate()).normalize().as_quat()
}

/// Errors reported by a renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// The surface was lost and must be recreated.
    SurfaceLost,
    /// The GPU ran out of memory.
    OutOfMemory,
    /// A draw referenced a mesh that is not loaded.
    UnknownMesh(MeshHandle),
    /// A draw referenced a material that is not loaded.
    UnknownMaterial(MaterialHandle),
    /// Uploaded data was rejected; the payload explains why.
    InvalidResource(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SurfaceLost => f.write_str("surface lost"),
            Self::OutOfMemory => f.write_str("GPU out of memory"),
            Self::UnknownMesh(mesh) => write!(f, "unknown mesh {}", mesh.0),
            Self::UnknownMaterial(material) => write!(f, "unknown material {}", material.0),
            Self::InvalidResource(reason) => write!(f, "invalid resource: {reason}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Handle to an uploaded mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshHandle(pub u32);

/// Handle to a compiled shader module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ShaderHandle(pub u32);

/// Handle to a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialHandle(pub u32);

/// Interleaved vertex accepted by the opaque pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    /// Position in mesh space, in metres.
    pub position: [f32; 3],
    /// Unit normal in mesh space.
    pub normal: [f32; 3],
}

/// Indexed triangle mesh ready for upload.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshData {
    /// Vertices.
    pub vertices: Vec<Vertex>,
    /// Triangle list indices.
    pub indices: Vec<u32>,
}

impl MeshData {
    /// Checks that the indices form whole triangles and stay in range.
    pub fn validate(&self) -> Result<(), RenderError> {
        if self.indices.is_empty() || self.indices.len() % 3 != 0 {
            return Err(RenderError::InvalidResource(format!(
                "{} indices do not form a triangle list",
                self.indices.len()
            )));
        }
        match self
            .indices
            .iter()
            .find(|index| **index as usize >= self.vertices.len())
        {
            Some(index) => Err(RenderError::InvalidResource(format!(
                "index {index} is out of range"
            ))),
            None => Ok(()),
        }
    }
}

/// Perspective camera in render space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Position in render axes, in metres.
    pub position: DVec3,
    /// Orientation; the camera looks along its local `-Z`.
    pub rotation: Quat,
    /// Vertical field of view in radians.
    pub vertical_fov: f32,
    /// Near plane distance in metres.
    pub near: f32,
}

impl Camera {
    /// Builds the camera-relative view-projection matrix.
    ///
    /// The projection is reversed-Z with an infinite far plane: depth is 1 at
    /// the near plane and approaches 0 with distance. Clear depth to `0.0` and
    /// compare with `Greater`.
    pub fn uniform(&self, aspect: f32) -> CameraUniform {
        let projection =
            Mat4::perspective_infinite_reverse_rh(self.vertical_fov, aspect, self.near);
        let view = Mat4::from_quat(self.rotation.conjugate());
        CameraUniform {
            view_projection: (projection * view).to_cols_array_2d(),
        }
    }

    /// Converts a render-space position into a camera-relative `f32` offset.
    ///
    /// Subtracting in `f64` first keeps distant aircraft free of jitter.
    pub fn relative(&self, position: DVec3) -> Vec3 {
        (position - self.position).as_vec3()
    }
}

/// GPU layout of the camera uniform buffer.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct CameraUniform {
    /// Column-major, camera-relative view-projection matrix.
    pub view_projection: [[f32; 4]; 4],
}

/// Pass in which an item is drawn, in execution order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RenderPass {
    /// Depth-only shadow casters.
    Shadow,
    /// Opaque geometry.
    Opaque,
    /// Sky and atmosphere.
    Sky,
    /// Blended geometry, drawn back to front.
    Transparent,
    /// HUD and menus.
    Overlay,
}

/// One mesh instance to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawItem {
    /// Pass this item belongs to.
    pub pass: RenderPass,
    /// Mesh to draw.
    pub mesh: MeshHandle,
    /// Material to draw it with.
    pub material: MaterialHandle,
    /// Position in render axes, in metres.
    pub position: DVec3,
    /// Rotation in render space.
    pub rotation: Quat,
    /// Uniform scale.
    pub scale: f32,
}

/// Everything a renderer needs to draw one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FramePacket {
    /// Active camera.
    pub camera: Camera,
    /// Items to draw, in any order.
    pub items: Vec<DrawItem>,
    /// Linear RGB clear colour.
    pub clear_color: [f64; 3],
}

impl FramePacket {
    /// Sorts items by pass, then by state changes, or back to front when blended.
    pub fn sort(&mut self) {
        let camera = self.camera.position;
        self.items.sort_by(|a, b| {
            a.pass.cmp(&b.pass).then_with(|| {
                if a.pass == RenderPass::Transparent {
                    let distance = |item: &DrawItem| item.position.distance_squared(camera);
                    distance(b).total_cmp(&distance(a))
                } else {
                    (a.material, a.mesh).cmp(&(b.material, b.mesh))
                }
            })
        });
    }
}

/// Counters from the last rendered frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderStats {
    /// Draw calls submitted.
    pub draw_calls: u32,
    /// Triangles submitted.
    pub triangles: u64,
}

/// A graphics backend.
pub trait Renderer {
    /// Uploads a mesh and returns its handle.
    fn upload_mesh(&mut self, mesh: &MeshData) -> Result<MeshHandle, RenderError>;

    /// Compiles a WGSL module and returns its handle.
    fn create_shader(&mut self, label: &str, wgsl: &str) -> Result<ShaderHandle, RenderError>;

    /// Creates a material that uses `shader`.
    fn create_material(&mut self, shader: ShaderHandle) -> Result<MaterialHandle, RenderError>;

    /// Resizes the output. A zero dimension means that the surface is hidden.
    fn resize(&mut self, width: u32, height: u32);

    /// Draws one frame.
    fn render(&mut self, frame: &FramePacket) -> Result<RenderStats, RenderError>;
}

/// Renderer that validates its input and draws nothing. Used in headless tests.
#[derive(Debug, Clone, Default)]
pub struct NullRenderer {
    triangles_per_mesh: Vec<u64>,
    shaders: u32,
    materials: u32,
}

impl Renderer for NullRenderer {
    fn upload_mesh(&mut self, mesh: &MeshData) -> Result<MeshHandle, RenderError> {
        mesh.validate()?;
        self.triangles_per_mesh
            .push((mesh.indices.len() / 3) as u64);
        Ok(MeshHandle(self.triangles_per_mesh.len() as u32 - 1))
    }

    fn create_shader(&mut self, label: &str, wgsl: &str) -> Result<ShaderHandle, RenderError> {
        if wgsl.trim().is_empty() {
            return Err(RenderError::InvalidResource(format!("{label} is empty")));
        }
        self.shaders += 1;
        Ok(ShaderHandle(self.shaders - 1))
    }

    fn create_material(&mut self, shader: ShaderHandle) -> Result<MaterialHandle, RenderError> {
        if shader.0 >= self.shaders {
            return Err(RenderError::InvalidResource(format!(
                "unknown shader {}",
                shader.0
            )));
        }
        self.materials += 1;
        Ok(MaterialHandle(self.materials - 1))
    }

    fn resize(&mut self, _width: u32, _height: u32) {}

    fn render(&mut self, frame: &FramePacket) -> Result<RenderStats, RenderError> {
        let mut stats = RenderStats::default();
        for item in &frame.items {
            if item.material.0 >= self.materials {
                return Err(RenderError::UnknownMaterial(item.material));
            }
            stats.triangles += self
                .triangles_per_mesh
                .get(item.mesh.0 as usize)
                .ok_or(RenderError::UnknownMesh(item.mesh))?;
            stats.draw_calls += 1;
        }
        Ok(stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_model::attitude;

    fn camera() -> Camera {
        Camera {
            position: DVec3::ZERO,
            rotation: Quat::IDENTITY,
            vertical_fov: 1.0,
            near: 0.1,
        }
    }

    fn item(pass: RenderPass, distance: f64) -> DrawItem {
        DrawItem {
            pass,
            mesh: MeshHandle(0),
            material: MaterialHandle(0),
            position: DVec3::NEG_Z * distance,
            rotation: Quat::IDENTITY,
            scale: 1.0,
        }
    }

    #[test]
    fn ned_axes_map_to_render_axes() {
        assert_eq!(world_to_render(DVec3::X), DVec3::NEG_Z);
        assert_eq!(world_to_render(DVec3::Y), DVec3::X);
        assert_eq!(world_to_render(DVec3::Z), DVec3::NEG_Y);
    }

    #[test]
    fn mesh_nose_follows_the_simulated_nose() {
        let body = attitude::from_heading_pitch_roll(1.1, 0.4, -0.7);
        let expected = world_to_render(body * DVec3::X).as_vec3();
        let actual = attitude_to_render(body) * Vec3::NEG_Z;
        assert!(actual.distance(expected) < 1e-5);
    }

    #[test]
    fn projection_is_reversed_z() {
        let matrix = Mat4::from_cols_array_2d(&camera().uniform(1.5).view_projection);
        let near = matrix.project_point3(Vec3::new(0.0, 0.0, -0.1));
        let far = matrix.project_point3(Vec3::new(0.0, 0.0, -1.0e6));
        assert!((near.z - 1.0).abs() < 1e-5);
        assert!(far.z >= 0.0 && far.z < 1e-5);
    }

    #[test]
    fn camera_relative_offsets_keep_centimetre_precision() {
        let mut camera = camera();
        camera.position = DVec3::X * 1.0e7;
        let offset = camera.relative(DVec3::X * (1.0e7 + 0.01));
        assert!((offset.x - 0.01).abs() < 1e-6);
    }

    #[test]
    fn frames_sort_by_pass_and_blend_back_to_front() {
        let mut frame = FramePacket {
            camera: camera(),
            items: vec![
                item(RenderPass::Transparent, 10.0),
                item(RenderPass::Transparent, 50.0),
                item(RenderPass::Opaque, 90.0),
            ],
            clear_color: [0.0; 3],
        };
        frame.sort();
        let distances: Vec<f64> = frame.items.iter().map(|i| -i.position.z).collect();
        assert_eq!(distances, [90.0, 50.0, 10.0]);
    }

    #[test]
    fn null_renderer_rejects_unknown_handles_and_bad_meshes() {
        let mut renderer = NullRenderer::default();
        let frame = FramePacket {
            camera: camera(),
            items: vec![item(RenderPass::Opaque, 1.0)],
            clear_color: [0.0; 3],
        };
        assert_eq!(
            renderer.render(&frame),
            Err(RenderError::UnknownMaterial(MaterialHandle(0)))
        );
        let out_of_range = MeshData {
            vertices: vec![Vertex::zeroed(); 2],
            indices: vec![0, 1, 2],
        };
        assert!(renderer.upload_mesh(&out_of_range).is_err());
    }

    #[test]
    fn bootstrap_shader_is_valid_and_matches_the_camera_layout() {
        let module = naga::front::wgsl::parse_str(BOOTSTRAP_SHADER).expect("WGSL parses");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("WGSL validates");

        let shader_size = module
            .types
            .iter()
            .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
                (Some(name), naga::TypeInner::Struct { span, .. }) if name == "Camera" => {
                    Some(*span as usize)
                }
                _ => None,
            })
            .expect("Camera struct exists");
        assert_eq!(shader_size, size_of::<CameraUniform>());
    }
}
