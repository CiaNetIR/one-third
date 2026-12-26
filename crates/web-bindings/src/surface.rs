use std::fmt;

/// Reasons a surface cannot be configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceError {
    /// The canvas has no area, usually because it is hidden.
    ZeroSize,
    /// The adapter offers no format for this surface.
    Unsupported,
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ZeroSize => "canvas has zero size",
            Self::Unsupported => "adapter does not support this surface",
        })
    }
}

impl std::error::Error for SurfaceError {}

/// Canvas size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceSize {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl SurfaceSize {
    /// Shrinks the size, keeping its aspect ratio, until both sides fit `limit`.
    pub fn fit(self, limit: u32) -> Self {
        let longest = self.width.max(self.height);
        if longest <= limit {
            return self;
        }
        let scale = |side: u32| {
            let scaled = u64::from(side) * u64::from(limit) / u64::from(longest);
            (scaled as u32).max(u32::from(side > 0))
        };
        Self {
            width: scale(self.width),
            height: scale(self.height),
        }
    }
}

/// Chooses a swap-chain configuration for a canvas.
///
/// Prefers an sRGB format and falls back to the adapter's first choice.
/// `max_dimension` is the device's `max_texture_dimension_2d`.
pub fn surface_configuration(
    capabilities: &wgpu::SurfaceCapabilities,
    size: SurfaceSize,
    max_dimension: u32,
) -> Result<wgpu::SurfaceConfiguration, SurfaceError> {
    if size.width == 0 || size.height == 0 {
        return Err(SurfaceError::ZeroSize);
    }
    let format = capabilities
        .formats
        .iter()
        .copied()
        .find(wgpu::TextureFormat::is_srgb)
        .or_else(|| capabilities.formats.first().copied())
        .ok_or(SurfaceError::Unsupported)?;
    let alpha_mode = capabilities
        .alpha_modes
        .first()
        .copied()
        .ok_or(SurfaceError::Unsupported)?;
    let size = size.fit(max_dimension);
    Ok(wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.width,
        height: size.height,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode,
        view_formats: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capabilities(formats: Vec<wgpu::TextureFormat>) -> wgpu::SurfaceCapabilities {
        wgpu::SurfaceCapabilities {
            formats,
            present_modes: vec![wgpu::PresentMode::Fifo],
            alpha_modes: vec![wgpu::CompositeAlphaMode::Opaque],
            usages: wgpu::TextureUsages::RENDER_ATTACHMENT,
        }
    }

    const HD: SurfaceSize = SurfaceSize {
        width: 1_920,
        height: 1_080,
    };

    #[test]
    fn srgb_formats_are_preferred() {
        let capabilities = capabilities(vec![
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ]);
        let configuration = surface_configuration(&capabilities, HD, 8_192).unwrap();
        assert_eq!(configuration.format, wgpu::TextureFormat::Bgra8UnormSrgb);
    }

    #[test]
    fn unusable_surfaces_are_errors() {
        let hidden = SurfaceSize {
            width: 0,
            height: 1_080,
        };
        let supported = capabilities(vec![wgpu::TextureFormat::Bgra8Unorm]);
        assert_eq!(
            surface_configuration(&supported, hidden, 8_192),
            Err(SurfaceError::ZeroSize)
        );
        assert_eq!(
            surface_configuration(&capabilities(Vec::new()), HD, 8_192),
            Err(SurfaceError::Unsupported)
        );
    }

    #[test]
    fn oversized_canvases_shrink_and_keep_their_shape() {
        let size = SurfaceSize {
            width: 8_000,
            height: 4_000,
        };
        let expected = SurfaceSize {
            width: 2_000,
            height: 1_000,
        };
        assert_eq!(size.fit(2_000), expected);
        assert_eq!(HD.fit(2_000), HD);
    }
}
