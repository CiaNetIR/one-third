//! Small helpers around `wgpu` for textures, buffers and pipelines.

use bytemuck::Pod;
use wgpu::util::DeviceExt;

use crate::assets::Picture;
use crate::compress::Blocks;

/// Format of all scene-referred colour targets.
pub(crate) const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Depth format; depth is reversed.
pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Opens a device on the best adapter.
pub(crate) fn open_device(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface,
        force_fallback_adapter: false,
    }))
    .map_err(|error| {
        format!("درایور DirectX 12 یا Vulkan یا Metal پیدا نشد؛ درایور را به‌روز کنید. ({error})")
    })?;
    let info = adapter.get_info();
    crate::log(&format!("{} on {:?}", info.name, info.backend));
    // Phones may fall short of the default limits in places the game never needs.
    let limits = if cfg!(target_os = "ios") {
        adapter.limits()
    } else {
        wgpu::Limits::default().using_resolution(adapter.limits())
    };
    // Compressed textures save three quarters of the memory.
    let features = adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("air-dominion"),
        required_features: features,
        required_limits: limits,
        ..Default::default()
    }))
    .map_err(|error| format!("کارت گرافیک راه‌اندازی نشد: {error}"))?;
    Ok((adapter, device, queue))
}

/// Surface format without automatic gamma, because the renderer encodes it.
pub(crate) fn plain_format(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    fallback: wgpu::TextureFormat,
) -> wgpu::TextureFormat {
    surface
        .get_capabilities(adapter)
        .formats
        .into_iter()
        .find(|format| {
            matches!(
                format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
            )
        })
        .unwrap_or_else(|| fallback.remove_srgb_suffix())
}

/// Size of the 3D picture at a resolution scale.
pub(crate) fn scaled(size: (u32, u32), scale: f32) -> (u32, u32) {
    let apply = |v: u32| ((v as f32 * scale).round() as u32).max(16);
    (apply(size.0), apply(size.1))
}

/// Vertex buffer that grows with its content.
pub(crate) struct Stream {
    buffer: wgpu::Buffer,
    usage: wgpu::BufferUsages,
}

impl Stream {
    pub(crate) fn new(device: &wgpu::Device, usage: wgpu::BufferUsages) -> Self {
        Self {
            buffer: empty_buffer(device, 4_096, usage),
            usage,
        }
    }

    pub(crate) fn write<T: Pod>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[T]) {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        if bytes.is_empty() {
            return;
        }
        if bytes.len() as u64 > self.buffer.size() {
            let size = (bytes.len() as u64 * 3 / 2).next_multiple_of(256);
            self.buffer = empty_buffer(device, size, self.usage);
        }
        queue.write_buffer(&self.buffer, 0, bytes);
    }

    pub(crate) fn slice(&self) -> wgpu::BufferSlice<'_> {
        self.buffer.slice(..)
    }
}

fn empty_buffer(device: &wgpu::Device, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stream"),
        size,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Buffer with fixed content.
pub(crate) fn buffer<T: Pod>(
    device: &wgpu::Device,
    data: &[T],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: bytemuck::cast_slice(data),
        usage,
    })
}

/// Shape and format of a sampled texture.
pub(crate) struct Layout {
    pub(crate) size: (u32, u32, u32),
    pub(crate) dimension: wgpu::TextureDimension,
    pub(crate) format: wgpu::TextureFormat,
    pub(crate) texel: u32,
}

/// Uploads a texture with all its mip levels.
pub(crate) fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &Layout,
    levels: &[&[u8]],
) -> wgpu::TextureView {
    let (width, height, depth) = layout.size;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: depth,
        },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: layout.dimension,
        format: layout.format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    // Compressed formats count in blocks of four by four texels.
    let block = layout.format.block_dimensions().0;
    for (level, data) in levels.iter().enumerate() {
        let side = |v: u32| (v >> level).max(1).next_multiple_of(block);
        let (w, h) = (side(width), side(height));
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w / block * layout.texel),
                rows_per_image: Some(h / block),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: depth,
            },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Uploads a model texture.
pub(crate) fn picture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    picture: &Picture,
) -> wgpu::TextureView {
    let levels: Vec<&[u8]> = picture.levels.iter().map(Vec::as_slice).collect();
    let layout = Layout {
        size: (picture.width, picture.height, 1),
        dimension: wgpu::TextureDimension::D2,
        format: match (picture.blocks, picture.srgb) {
            (Blocks::Plain, true) => wgpu::TextureFormat::Rgba8UnormSrgb,
            (Blocks::Plain, false) => wgpu::TextureFormat::Rgba8Unorm,
            (Blocks::Color, true) => wgpu::TextureFormat::Bc7RgbaUnormSrgb,
            (Blocks::Color, false) => wgpu::TextureFormat::Bc7RgbaUnorm,
            (Blocks::Normal, _) => wgpu::TextureFormat::Bc5RgUnorm,
        },
        texel: if picture.blocks == Blocks::Plain {
            4
        } else {
            16
        },
    };
    texture(device, queue, &layout, &levels)
}

/// Texture that passes render into.
pub(crate) fn target(
    device: &wgpu::Device,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    samples: u32,
    layers: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target"),
        size: wgpu::Extent3d {
            width: size.0.max(1),
            height: size.1.max(1),
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | if samples == 1 && !format.is_depth_stencil_format() {
                wgpu::TextureUsages::COPY_SRC
            } else {
                wgpu::TextureUsages::empty()
            },
        view_formats: &[],
    })
}

/// Default view of a texture.
pub(crate) fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Binding kinds used by the shaders.
#[derive(Clone, Copy)]
pub(crate) enum Bind {
    Uniform,
    Filtering,
    Comparison,
    Texture,
    Volume,
    DepthArray,
    DepthSamples,
}

/// Creates a layout whose bindings are numbered from zero.
pub(crate) fn bind_layout(device: &wgpu::Device, kinds: &[Bind]) -> wgpu::BindGroupLayout {
    let sampled = |view_dimension, sample_type, multisampled| wgpu::BindingType::Texture {
        sample_type,
        view_dimension,
        multisampled,
    };
    let float = wgpu::TextureSampleType::Float { filterable: true };
    let entries: Vec<_> = kinds
        .iter()
        .enumerate()
        .map(|(binding, kind)| wgpu::BindGroupLayoutEntry {
            binding: binding as u32,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: match kind {
                Bind::Uniform => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                Bind::Filtering => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                Bind::Comparison => {
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)
                }
                Bind::Texture => sampled(wgpu::TextureViewDimension::D2, float, false),
                Bind::Volume => sampled(wgpu::TextureViewDimension::D3, float, false),
                Bind::DepthArray => sampled(
                    wgpu::TextureViewDimension::D2Array,
                    wgpu::TextureSampleType::Depth,
                    false,
                ),
                Bind::DepthSamples => sampled(
                    wgpu::TextureViewDimension::D2,
                    wgpu::TextureSampleType::Depth,
                    true,
                ),
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

/// Binds resources in order.
pub(crate) fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    resources: &[wgpu::BindingResource<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<_> = resources
        .iter()
        .enumerate()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: binding as u32,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

/// Options of a render pipeline that differ between passes.
pub(crate) struct Recipe<'a> {
    pub(crate) label: &'a str,
    pub(crate) module: &'a wgpu::ShaderModule,
    pub(crate) vertex: &'a str,
    pub(crate) fragment: Option<&'a str>,
    pub(crate) constants: &'a [(&'a str, f64)],
    pub(crate) layouts: &'a [&'a wgpu::BindGroupLayout],
    pub(crate) buffers: &'a [wgpu::VertexBufferLayout<'a>],
    pub(crate) format: Option<wgpu::TextureFormat>,
    pub(crate) blend: Option<wgpu::BlendState>,
    pub(crate) cull: Option<wgpu::Face>,
    /// Depth writes and comparison, if the pass has a depth attachment.
    pub(crate) depth: Option<(bool, wgpu::CompareFunction)>,
    pub(crate) samples: u32,
}

/// Creates a render pipeline.
pub(crate) fn pipeline(device: &wgpu::Device, recipe: &Recipe<'_>) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(recipe.label),
        bind_group_layouts: recipe.layouts,
        push_constant_ranges: &[],
    });
    let options = wgpu::PipelineCompilationOptions {
        constants: recipe.constants,
        ..Default::default()
    };
    let targets = [recipe.format.map(|format| wgpu::ColorTargetState {
        format,
        blend: recipe.blend,
        write_mask: wgpu::ColorWrites::ALL,
    })];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(recipe.label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: recipe.module,
            entry_point: Some(recipe.vertex),
            compilation_options: options.clone(),
            buffers: recipe.buffers,
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: recipe.cull,
            ..Default::default()
        },
        depth_stencil: recipe.depth.map(|(depth_write_enabled, depth_compare)| {
            wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled,
                depth_compare,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }
        }),
        multisample: wgpu::MultisampleState {
            count: recipe.samples,
            ..Default::default()
        },
        fragment: recipe.fragment.map(|entry| wgpu::FragmentState {
            module: recipe.module,
            entry_point: Some(entry),
            compilation_options: options,
            targets: if recipe.format.is_some() {
                &targets
            } else {
                &[]
            },
        }),
        multiview: None,
        cache: None,
    })
}
