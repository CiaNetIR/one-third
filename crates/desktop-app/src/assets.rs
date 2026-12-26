//! Loads the generated glTF models with their levels of detail.

use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::render::Detail;

/// Vertex of a model mesh.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    pub(crate) uv: [f32; 2],
    pub(crate) color: [u8; 4],
}

/// RGBA image with its mip levels.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) levels: Vec<Vec<u8>>,
    pub(crate) srgb: bool,
}

/// Shading model of a material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MaterialKind {
    Plain = 0,
    Hot = 1,
    Leaf = 2,
    Impostor = 3,
    Glass = 4,
}

/// Material with indices into the pictures of its model.
pub(crate) struct Material {
    pub(crate) name: String,
    pub(crate) base: [f32; 4],
    pub(crate) emissive: [f32; 3],
    pub(crate) metallic: f32,
    pub(crate) roughness: f32,
    /// Alpha cutoff of cut-out materials, normal map strength of the others.
    pub(crate) cutoff: f32,
    pub(crate) double_sided: bool,
    pub(crate) kind: MaterialKind,
    pub(crate) albedo: Option<usize>,
    pub(crate) orm: Option<usize>,
    pub(crate) normal: Option<usize>,
    pub(crate) glow: Option<usize>,
}

/// One drawable part. `group` names the movable assembly it belongs to.
pub(crate) struct Part {
    pub(crate) group: String,
    pub(crate) level: usize,
    pub(crate) pose: Mat4,
    pub(crate) material: usize,
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
}

/// A loaded model.
pub(crate) struct Model {
    pub(crate) parts: Vec<Part>,
    pub(crate) materials: Vec<Material>,
    pub(crate) pictures: Vec<Picture>,
    /// Named places for other models, such as hangars on the airbase.
    pub(crate) places: Vec<(String, Mat4)>,
    pub(crate) radius: f32,
    pub(crate) levels: usize,
}

/// Finds the asset folder next to the executable or in the source tree.
pub(crate) fn folder() -> Result<PathBuf, String> {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|path| Some(path.parent()?.join("assets")));
    let candidates = [
        std::env::var_os("AIR_DOMINION_ASSETS").map(PathBuf::from),
        beside,
        Some(PathBuf::from("assets")),
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|path| path.join("models/player_jet.gltf").is_file())
        .ok_or_else(|| {
            "The folder 'assets' was not found. Keep it next to the executable.".to_owned()
        })
}

fn mip_chain(width: u32, height: u32, base: Vec<u8>, srgb: bool, limit: u32) -> Picture {
    // Averaging happens in linear light for colour maps.
    let to_linear: Vec<f32> = (0..256)
        .map(|v| {
            let c = v as f32 / 255.0;
            if srgb { c.powf(2.2) } else { c }
        })
        .collect();
    let encode = |v: f32| {
        let v = if srgb { v.max(0.0).powf(1.0 / 2.2) } else { v };
        (v * 255.0 + 0.5) as u8
    };
    let table: Vec<u8> = (0..=4096).map(|i| encode(i as f32 / 4096.0)).collect();
    let (mut w, mut h, mut levels) = (width, height, vec![base]);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let source = levels.last().expect("the chain starts with the base level");
        let mut next = vec![0_u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let at = |dx: u32, dy: u32| {
                    let (sx, sy) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                    ((sy * w + sx) * 4) as usize
                };
                let taps = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                let out = ((y * nw + x) * 4) as usize;
                for c in 0..3 {
                    let sum: f32 = taps.iter().map(|t| to_linear[source[t + c] as usize]).sum();
                    next[out + c] = table[(sum * 1024.0) as usize];
                }
                let alpha: u32 = taps.iter().map(|t| u32::from(source[t + 3])).sum();
                next[out + 3] = (alpha / 4) as u8;
            }
        }
        levels.push(next);
        (w, h) = (nw, nh);
    }
    let (mut width, mut height) = (width, height);
    while width.max(height) > limit {
        levels.remove(0);
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
    }
    Picture {
        width,
        height,
        levels,
        srgb,
    }
}

fn to_rgba(image: gltf::image::Data) -> (u32, u32, Vec<u8>) {
    use gltf::image::Format;
    let expand = |step: usize, pick: fn(&[u8]) -> [u8; 4]| {
        image.pixels.chunks_exact(step).flat_map(pick).collect()
    };
    let pixels = match image.format {
        Format::R8G8B8A8 => image.pixels.clone(),
        Format::R8G8B8 => expand(3, |p| [p[0], p[1], p[2], 255]),
        Format::R8G8 => expand(2, |p| [p[0], p[0], p[0], p[1]]),
        Format::R8 => expand(1, |p| [p[0], p[0], p[0], 255]),
        Format::R16G16B16 => expand(6, |p| [p[1], p[3], p[5], 255]),
        Format::R16G16B16A16 => expand(8, |p| [p[1], p[3], p[5], p[7]]),
        _ => vec![255; (image.width * image.height * 4) as usize],
    };
    (image.width, image.height, pixels)
}

/// Reads one model and reduces its textures to the wanted detail.
pub(crate) fn load(folder: &Path, name: &str, detail: Detail) -> Result<Model, String> {
    let path = folder.join("models").join(format!("{name}.gltf"));
    let failed = |error: gltf::Error| format!("{}: {error}", path.display());
    let gltf::Gltf {
        document: doc,
        blob,
    } = gltf::Gltf::open(&path).map_err(failed)?;
    let buffers = gltf::import_buffers(&doc, path.parent(), blob).map_err(failed)?;

    let materials: Vec<Material> = doc
        .materials()
        .map(|m| {
            let pbr = m.pbr_metallic_roughness();
            let name = m.name().unwrap_or("").to_owned();
            let blend = m.alpha_mode() == gltf::material::AlphaMode::Blend;
            let base = pbr.base_color_factor();
            let kind = match name.split('.').next().unwrap_or("") {
                "hot" => MaterialKind::Hot,
                "leaf" => MaterialKind::Leaf,
                "impostor" => MaterialKind::Impostor,
                _ if blend && base[3] < 0.5 => MaterialKind::Glass,
                _ => MaterialKind::Plain,
            };
            let cutoff = match kind {
                MaterialKind::Leaf => 0.45,
                MaterialKind::Impostor => 0.38,
                // Paving is seen at grazing angles, where full relief looks rocky.
                _ if name.starts_with("tile_") => 0.22,
                _ => 1.0,
            };
            let strength = m.emissive_strength().unwrap_or(1.0);
            Material {
                base,
                emissive: m.emissive_factor().map(|e| e * strength),
                metallic: pbr.metallic_factor(),
                roughness: pbr.roughness_factor(),
                cutoff,
                double_sided: m.double_sided(),
                kind,
                albedo: pbr
                    .base_color_texture()
                    .map(|t| t.texture().source().index()),
                orm: pbr
                    .metallic_roughness_texture()
                    .map(|t| t.texture().source().index()),
                normal: m.normal_texture().map(|t| t.texture().source().index()),
                glow: m.emissive_texture().map(|t| t.texture().source().index()),
                name,
            }
        })
        .collect();

    let colour: Vec<usize> = materials
        .iter()
        .flat_map(|m| [m.albedo, m.glow])
        .flatten()
        .collect();
    // Full-size images live only as long as their own thread.
    let (images, buffers): (Vec<_>, &[_]) = (doc.images().collect(), &buffers);
    let mut pictures = Vec::new();
    for group in images.chunks(detail.loaders) {
        let done = std::thread::scope(|scope| {
            let jobs: Vec<_> = group
                .iter()
                .map(|image| {
                    let srgb = colour.contains(&image.index());
                    let source = image.source();
                    let base = path.parent();
                    scope.spawn(move || {
                        let data = gltf::image::Data::from_source(source, base, buffers)?;
                        let (width, height, pixels) = to_rgba(data);
                        Ok(mip_chain(width, height, pixels, srgb, detail.textures))
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| {
                    job.join()
                        .map_err(|_| "image decoding failed".to_owned())?
                        .map_err(failed)
                })
                .collect::<Result<Vec<_>, String>>()
        })?;
        pictures.extend(done);
    }

    let mut model = Model {
        parts: Vec::new(),
        materials,
        pictures,
        places: Vec::new(),
        radius: 1.0,
        levels: 1,
    };
    let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) else {
        return Err(format!("{name}: no scene"));
    };
    for node in scene.nodes() {
        visit(&node, Mat4::IDENTITY, buffers, &mut model)?;
    }
    model.radius = model
        .parts
        .iter()
        .flat_map(|part| {
            part.vertices
                .iter()
                .map(|v| part.pose.transform_point3(Vec3::from(v.position)).length())
        })
        .fold(0.0, f32::max);
    model.levels = 1 + model.parts.iter().map(|part| part.level).max().unwrap_or(0);
    Ok(model)
}

fn visit(
    node: &gltf::Node<'_>,
    parent: Mat4,
    buffers: &[gltf::buffer::Data],
    model: &mut Model,
) -> Result<(), String> {
    let pose = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    let name = node.name().unwrap_or("");
    if let Some(place) = name.strip_prefix("place__") {
        let place = place.split('.').next().unwrap_or(place);
        model.places.push((place.to_owned(), pose));
    }
    if let Some(mesh) = node.mesh() {
        let level = (1..3)
            .find(|level| name.contains(&format!("__lod{level}")))
            .unwrap_or(0);
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
            let positions = reader
                .read_positions()
                .ok_or_else(|| format!("{name}: no positions"))?;
            let normals: Vec<_> = reader.read_normals().into_iter().flatten().collect();
            let uvs: Vec<_> = reader
                .read_tex_coords(0)
                .into_iter()
                .flat_map(gltf::mesh::util::ReadTexCoords::into_f32)
                .collect();
            let colors: Vec<_> = reader
                .read_colors(0)
                .into_iter()
                .flat_map(gltf::mesh::util::ReadColors::into_rgba_u8)
                .collect();
            let vertices: Vec<Vertex> = positions
                .enumerate()
                .map(|(i, position)| Vertex {
                    position,
                    normal: normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
                    uv: uvs.get(i).copied().unwrap_or_default(),
                    color: colors.get(i).copied().unwrap_or([255; 4]),
                })
                .collect();
            let indices = match reader.read_indices() {
                Some(indices) => indices.into_u32().collect(),
                None => (0..vertices.len() as u32).collect(),
            };
            model.parts.push(Part {
                group: name.split("__").next().unwrap_or("").to_owned(),
                level,
                pose,
                material: primitive.material().index().unwrap_or(0),
                vertices,
                indices,
            });
        }
    }
    for child in node.children() {
        visit(&child, pose, buffers, model)?;
    }
    Ok(())
}
