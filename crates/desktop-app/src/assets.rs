//! Loads the generated glTF models with their levels of detail.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use crate::compress::{self, Blocks};
use crate::render::Detail;

/// Vertex of a model mesh.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    /// Direction in steps of 1/32767; the last number is padding.
    pub(crate) normal: [i16; 4],
    pub(crate) uv: [f32; 2],
    pub(crate) color: [u8; 4],
}

fn packed([x, y, z]: [f32; 3]) -> [i16; 4] {
    let part = |v: f32| (v.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
    [part(x), part(y), part(z), 0]
}

/// Image with its mip levels.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) levels: Vec<Vec<u8>>,
    pub(crate) srgb: bool,
    pub(crate) blocks: Blocks,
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

/// How much of the game is loaded.
#[derive(Debug, Default)]
pub(crate) struct Progress(AtomicU32);

impl Progress {
    /// Steps of a complete start: the models, four maps, pipelines and uploads.
    const STEPS: u32 = 25 + 6;

    /// Counts one finished step.
    pub(crate) fn step(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    /// Finished share, from 0 to 1.
    pub(crate) fn share(&self) -> f32 {
        let done = self.0.load(Ordering::Relaxed).min(Self::STEPS);
        done as f32 / Self::STEPS as f32
    }
}

/// Last bytes of a program that carries its assets.
const MARK: &[u8; 8] = b"ADPACK01";

/// Where the assets come from: files beside the program, or the program itself.
///
/// A packed program ends with all files, a list of their names, offsets and
/// lengths, the length of that list, and [`MARK`].
#[derive(Debug)]
pub(crate) enum Store {
    Folder(PathBuf),
    Pack {
        file: PathBuf,
        index: HashMap<String, (u64, u64)>,
    },
}

impl Store {
    /// Finds the assets inside the executable, next to it, or in the source tree.
    pub(crate) fn open() -> Result<Self, String> {
        let program = std::env::current_exe().ok();
        let chosen = std::env::var_os("AIR_DOMINION_ASSETS").map(PathBuf::from);
        if chosen.is_none() {
            if let Some(pack) = program.as_deref().and_then(Self::pack) {
                return Ok(pack);
            }
        }
        let beside = program.and_then(|path| Some(path.parent()?.join("assets")));
        let candidates = [
            chosen,
            beside,
            Some(PathBuf::from("assets")),
            Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")),
        ];
        candidates
            .into_iter()
            .flatten()
            .find(|path| path.join("models/player_jet.gltf").is_file())
            .map(Self::Folder)
            .ok_or_else(|| "فایل‌های بازی پیدا نشد؛ پوشهٔ assets را کنار برنامه بگذارید.".to_owned())
    }

    /// Opens the assets at the end of a file, if there are any.
    fn pack(path: &Path) -> Option<Self> {
        let mut file = std::fs::File::open(path).ok()?;
        let end = file.seek(SeekFrom::End(-16)).ok()?;
        let mut tail = [0; 16];
        file.read_exact(&mut tail).ok()?;
        let (length, mark) = tail.split_at(8);
        if mark != MARK {
            return None;
        }
        let length = u64::from_le_bytes(length.try_into().ok()?);
        file.seek(SeekFrom::Start(end.checked_sub(length)?)).ok()?;
        let mut list = String::new();
        file.take(length).read_to_string(&mut list).ok()?;
        let index = list
            .lines()
            .filter_map(|line| {
                let mut words = line.split('\t');
                let name = words.next()?.to_owned();
                let mut number = || words.next()?.parse().ok();
                Some((name, (number()?, number()?)))
            })
            .collect();
        Some(Self::Pack {
            file: path.to_owned(),
            index,
        })
    }

    /// Reads one file, for example `models/tank.gltf`.
    pub(crate) fn read(&self, name: &str) -> Result<Cow<'static, [u8]>, String> {
        let failed = |error: std::io::Error| format!("{name}: {error}");
        match self {
            Self::Folder(folder) => std::fs::read(folder.join(name)).map(Cow::Owned),
            Self::Pack { file, index } => {
                let (start, length) = *index.get(name).ok_or(format!("{name}: missing"))?;
                std::fs::File::open(file).and_then(|mut file| {
                    file.seek(SeekFrom::Start(start))?;
                    let mut bytes = Vec::with_capacity(length as usize);
                    file.take(length).read_to_end(&mut bytes)?;
                    Ok(Cow::Owned(bytes))
                })
            }
        }
        .map_err(failed)
    }
}

/// Writes a copy of a program that carries the named files of a store.
#[cfg(not(target_os = "ios"))]
pub(crate) fn write_pack(
    program: &Path,
    store: &Store,
    names: &[String],
    target: &Path,
) -> std::io::Result<()> {
    use std::io::Write;

    let mut out = std::io::BufWriter::new(std::fs::File::create(target)?);
    let mut at = std::io::copy(&mut std::fs::File::open(program)?, &mut out)?;
    let mut list = String::new();
    for name in names {
        let bytes = store.read(name).map_err(std::io::Error::other)?;
        out.write_all(&bytes)?;
        list += &format!("{name}\t{at}\t{}\n", bytes.len());
        at += bytes.len() as u64;
    }
    out.write_all(list.as_bytes())?;
    out.write_all(&(list.len() as u64).to_le_bytes())?;
    out.write_all(MARK)?;
    out.flush()?;
    // The copy must be as executable as the original.
    let rights = std::fs::metadata(program)?.permissions();
    std::fs::set_permissions(target, rights)
}

fn mip_chain(
    (width, height): (u32, u32),
    base: Vec<u8>,
    srgb: bool,
    limit: u32,
    blocks: Blocks,
) -> Picture {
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
    // Small pictures are not worth the loss.
    let whole = width % 4 == 0 && height % 4 == 0 && width.min(height) >= 64;
    let blocks = if whole { blocks } else { Blocks::Plain };
    if blocks != Blocks::Plain {
        for (level, pixels) in levels.iter_mut().enumerate() {
            let size = ((width >> level).max(1), (height >> level).max(1));
            *pixels = compress::pack(size.0, size.1, pixels, blocks);
        }
    }
    Picture {
        width,
        height,
        levels,
        srgb,
        blocks,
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
pub(crate) fn load(store: &Store, name: &str, detail: Detail) -> Result<Model, String> {
    let file = store.read(&format!("models/{name}.gltf"))?;
    let failed = |error: gltf::Error| format!("{name}: {error}");
    let gltf::Gltf {
        document: doc,
        blob,
    } = gltf::Gltf::from_slice(&file).map_err(failed)?;
    let buffers = gltf::import_buffers(&doc, None, blob).map_err(failed)?;
    drop(file);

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
    let normals: Vec<usize> = materials.iter().filter_map(|m| m.normal).collect();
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
                    let blocks = match (detail.compress, normals.contains(&image.index())) {
                        (false, _) => Blocks::Plain,
                        (true, true) => Blocks::Normal,
                        (true, false) => Blocks::Color,
                    };
                    scope.spawn(move || {
                        let data = gltf::image::Data::from_source(source, None, buffers)?;
                        let (width, height, pixels) = to_rgba(data);
                        let size = (width, height);
                        Ok(mip_chain(size, pixels, srgb, detail.textures, blocks))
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
                    normal: packed(normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0])),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_can_carry_its_assets() {
        let folder = std::env::temp_dir().join(format!("air-dominion-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("models")).expect("the folder is writable");
        let (program, target) = (folder.join("program"), folder.join("packed"));
        std::fs::write(&program, b"\x7fELF code").expect("written");
        std::fs::write(folder.join("models/a.gltf"), b"first").expect("written");
        std::fs::write(folder.join("models/b.gltf"), b"second one").expect("written");
        assert!(Store::pack(&program).is_none());
        let names = ["models/a.gltf", "models/b.gltf"].map(str::to_owned);
        let loose = Store::Folder(folder.clone());
        write_pack(&program, &loose, &names, &target).expect("packed");
        let pack = Store::pack(&target).expect("the pack is found");
        assert_eq!(&*pack.read("models/a.gltf").expect("inside"), b"first");
        assert_eq!(&*pack.read("models/b.gltf").expect("inside"), b"second one");
        assert!(pack.read("models/c.gltf").is_err());
        assert!(
            std::fs::read(&target)
                .expect("readable")
                .starts_with(b"\x7fELF code")
        );
        std::fs::remove_dir_all(&folder).expect("removed");
    }

    #[test]
    fn progress_ends_at_one() {
        let progress = Progress::default();
        assert_eq!(progress.share(), 0.0);
        for _ in 0..100 {
            progress.step();
        }
        assert_eq!(progress.share(), 1.0);
    }
}
