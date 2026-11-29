//! Physical frame attachments; projection, picking and UI stay in logical units.
use crate::{present::Presenter, render_settings::RenderScale};
use openmt2001::render::{COLOR_FORMAT, DEPTH_FORMAT, Renderer};

pub const LOGICAL_SIZE: [u32; 2] = [1280, 960];

/// The display view and binding policy, independent of a native window.
/// Keeping this boundary small lets offscreen tests use the real frame target.
pub trait FramePresenter {
    fn scene_view_format(&self) -> wgpu::TextureFormat;
    fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup;
}

impl FramePresenter for Presenter {
    fn scene_view_format(&self) -> wgpu::TextureFormat {
        self.scene_view_format()
    }

    fn image_binding(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.image_binding(view)
    }
}

pub struct FrameTarget {
    pub color: wgpu::Texture,
    _depth: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    _display_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub binding: wgpu::BindGroup,
}

impl FrameTarget {
    pub fn new(presenter: &impl FramePresenter, renderer: &Renderer, physical: [u32; 2]) -> Self {
        let make_texture = |format, usage, view_formats: &[wgpu::TextureFormat]| {
            renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Intro render target"),
                size: wgpu::Extent3d {
                    width: physical[0],
                    height: physical[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats,
            })
        };
        let color = make_texture(
            COLOR_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            &[wgpu::TextureFormat::Rgba8UnormSrgb],
        );
        let depth = make_texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT, &[]);
        let color_view = color.create_view(&Default::default());
        let display_view = color.create_view(&wgpu::TextureViewDescriptor {
            format: Some(presenter.scene_view_format()),
            ..Default::default()
        });
        let depth_view = depth.create_view(&Default::default());
        let binding = presenter.image_binding(&display_view);
        Self {
            color,
            _depth: depth,
            color_view,
            _display_view: display_view,
            depth_view,
            binding,
        }
    }

    pub fn for_scale(
        presenter: &impl FramePresenter,
        renderer: &Renderer,
        scale: RenderScale,
        window: [u32; 2],
    ) -> Self {
        if scale == RenderScale::Fixed {
            return Self::original(presenter, renderer);
        }
        Self::new(
            presenter,
            renderer,
            physical_size(
                scale,
                window,
                renderer.device.limits().max_texture_dimension_2d,
            ),
        )
    }

    pub fn original(presenter: &impl FramePresenter, renderer: &Renderer) -> Self {
        Self::new(presenter, renderer, LOGICAL_SIZE)
    }

    /// Only Native follows window resizes; Fixed and factors retain their targets.
    pub fn resize(
        &mut self,
        presenter: &impl FramePresenter,
        renderer: &Renderer,
        scale: RenderScale,
        window: [u32; 2],
    ) {
        if scale != RenderScale::Native {
            return;
        }
        let size = physical_size(
            scale,
            window,
            renderer.device.limits().max_texture_dimension_2d,
        );
        if size != self.physical_size() {
            *self = Self::new(presenter, renderer, size);
        }
    }

    pub fn physical_size(&self) -> [u32; 2] {
        [self.color.width(), self.color.height()]
    }
}

#[cfg(test)]
#[path = "frame_target_tests.rs"]
mod tests;

/// Attachment dimensions only: CPU layout, projection and picking use LOGICAL_SIZE.
pub fn physical_size(scale: RenderScale, window: [u32; 2], limit: u32) -> [u32; 2] {
    let size = match scale {
        RenderScale::Fixed => return LOGICAL_SIZE,
        RenderScale::Factor(factor) => LOGICAL_SIZE.map(|v| v as f32 * factor),
        RenderScale::Native => {
            let [_, _, width, height] = crate::present::frame_rect(window);
            [width, height]
        }
    };
    // Keep the frame's aspect ratio if the device cannot fit the requested size.
    let limit = limit.max(1) as f32;
    let fit = (limit / size[0].max(size[1]).max(1.)).min(1.);
    size.map(|v| (v * fit).round().max(1.) as u32)
}
