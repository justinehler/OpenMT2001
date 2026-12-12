//! Physical frame attachments; projection, picking and UI stay in logical units.
use crate::{
    present::Presenter,
    render_settings::{FrameLayout, PostAa, RenderScale},
};
use openmt2001::render::{COLOR_FORMAT, DEPTH_FORMAT, Renderer};

#[path = "fxaa.rs"]
mod fxaa;

pub const LOGICAL_SIZE: [u32; 2] = [1280, 960];

/// World projection units only. UI layout and attachment sizes stay independent.
/// The explicit 4:3 branch preserves the original projection inputs bit for bit.
pub fn world_logical_size(window: [u32; 2], layout: FrameLayout) -> [f32; 2] {
    let [width, height] = window;
    if matches!(layout, FrameLayout::Pillarbox | FrameLayout::Integer)
        || width == 0
        || height == 0
        || u64::from(width) * 3 == u64::from(height) * 4
    {
        return [1280., 960.];
    }
    [960. * width as f32 / height as f32, 960.]
}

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
    fxaa: Option<fxaa::Fxaa>,
    /// Single-sample image used for presentation and readback, including MSAA.
    pub color: wgpu::Texture,
    _depth: wgpu::Texture,
    multisampled_color: Option<wgpu::Texture>,
    _ui_depth: Option<wgpu::Texture>,
    resolved_view: wgpu::TextureView,
    pub world_color_view: wgpu::TextureView,
    pub world_depth_view: wgpu::TextureView,
    /// UI attachments are always single-sampled.
    pub color_view: wgpu::TextureView,
    _display_view: wgpu::TextureView,
    pub depth_view: wgpu::TextureView,
    pub binding: wgpu::BindGroup,
}

impl FrameTarget {
    pub fn new(presenter: &impl FramePresenter, renderer: &Renderer, physical: [u32; 2]) -> Self {
        let make_texture = |format, usage, view_formats: &[wgpu::TextureFormat], sample_count| {
            renderer.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Intro render target"),
                size: wgpu::Extent3d {
                    width: physical[0],
                    height: physical[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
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
            1,
        );
        let depth = make_texture(
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
            &[],
            renderer.sample_count(),
        );
        let multisampled_color = (renderer.sample_count() > 1).then(|| {
            make_texture(
                COLOR_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
                &[],
                renderer.sample_count(),
            )
        });
        // draw_overlay clears depth for each UI scene; UiDepth only compares
        // draws within that scene and never consumes world depth.
        let ui_depth = (renderer.sample_count() > 1)
            .then(|| make_texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT, &[], 1));
        let resolved_view = color.create_view(&Default::default());
        let world_color_view = multisampled_color.as_ref().map_or_else(
            || resolved_view.clone(),
            |texture| texture.create_view(&Default::default()),
        );
        let display_view = color.create_view(&wgpu::TextureViewDescriptor {
            format: Some(presenter.scene_view_format()),
            ..Default::default()
        });
        let world_depth_view = depth.create_view(&Default::default());
        let depth_view = ui_depth.as_ref().map_or_else(
            || world_depth_view.clone(),
            |texture| texture.create_view(&Default::default()),
        );
        let color_view = resolved_view.clone();
        let binding = presenter.image_binding(&display_view);
        Self {
            fxaa: None,
            color,
            _depth: depth,
            multisampled_color,
            _ui_depth: ui_depth,
            resolved_view,
            color_view,
            world_color_view,
            world_depth_view,
            _display_view: display_view,
            depth_view,
            binding,
        }
    }

    /// Opt-in allocation only: Original retains its texture and pipeline descriptors.
    pub fn set_post_aa(&mut self, renderer: &Renderer, post_aa: PostAa) {
        self.fxaa = match post_aa {
            PostAa::Off => None,
            PostAa::Fxaa => Some(fxaa::Fxaa::new(renderer, self.physical_size())),
        };
    }

    /// Call exactly at the world/UI boundary, after depth-tested world overlays.
    /// MSAA resolves once here; FXAA then filters that single-sample image.
    /// UI draws directly into it, so presentation needs no final resolve.
    pub fn finish_world(&self, renderer: &Renderer) {
        self.resolve_world(renderer);
        if let Some(fxaa) = &self.fxaa {
            fxaa.apply(renderer, &self.color, &self.color_view);
        }
    }

    pub fn for_scale(
        presenter: &impl FramePresenter,
        renderer: &Renderer,
        scale: RenderScale,
        layout: FrameLayout,
        window: [u32; 2],
    ) -> Self {
        if scale != RenderScale::Fixed {
            renderer.set_star_logical_size(world_logical_size(window, layout));
        }
        if !layout.preserves_ui_aspect_over_world()
            && scale == RenderScale::Fixed
            && renderer.sample_count() == 1
        {
            return Self::original(presenter, renderer);
        }
        Self::new(
            presenter,
            renderer,
            physical_size(
                scale,
                layout,
                window,
                renderer.device.limits().max_texture_dimension_2d,
            ),
        )
    }

    pub fn original(presenter: &impl FramePresenter, renderer: &Renderer) -> Self {
        assert_eq!(
            renderer.sample_count(),
            1,
            "Original requires single sampling"
        );
        Self::new(presenter, renderer, LOGICAL_SIZE)
    }

    /// Original does not create an encoder or add a pass.
    fn resolve_world(&self, renderer: &Renderer) {
        if self.multisampled_color.is_none() {
            return;
        }
        let encode_started = renderer.profile_encode_started();
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Resolve world before UI"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.world_color_view,
                    depth_slice: None,
                    resolve_target: Some(&self.resolved_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        renderer.submit_encoder(encoder, encode_started);
    }

    /// Native follows window size; Aspect/Widescreen also follow its ratio at fixed/factor scales.
    pub fn resize(
        &mut self,
        presenter: &impl FramePresenter,
        renderer: &Renderer,
        scale: RenderScale,
        layout: FrameLayout,
        window: [u32; 2],
    ) {
        // Factors retain their attachments, but their world projection also
        // follows the window aspect. Retained star draws share this uniform.
        if scale != RenderScale::Fixed {
            renderer.set_star_logical_size(world_logical_size(window, layout));
        }
        if scale != RenderScale::Native && !layout.preserves_ui_aspect_over_world() {
            return;
        }
        let size = physical_size(
            scale,
            layout,
            window,
            renderer.device.limits().max_texture_dimension_2d,
        );
        if size != self.physical_size() {
            let post_aa = if self.fxaa.is_some() {
                PostAa::Fxaa
            } else {
                PostAa::Off
            };
            *self = Self::new(presenter, renderer, size);
            self.set_post_aa(renderer, post_aa);
        }
    }

    pub fn physical_size(&self) -> [u32; 2] {
        [self.color.width(), self.color.height()]
    }
}

#[cfg(test)]
#[path = "frame_target_tests.rs"]
mod tests;

/// Attachment dimensions only; UI layout stays in LOGICAL_SIZE.
pub fn physical_size(
    scale: RenderScale,
    layout: FrameLayout,
    window: [u32; 2],
    limit: u32,
) -> [u32; 2] {
    if layout.preserves_ui_aspect_over_world() {
        let [width, height] = world_logical_size(window, layout);
        let size = match scale {
            RenderScale::Fixed => [width, height],
            RenderScale::Factor(factor) => [width * factor, height * factor],
            RenderScale::Native => window.map(|v| v.max(1) as f32),
        };
        let fit = (limit.max(1) as f32 / size[0].max(size[1]).max(1.)).min(1.);
        return size.map(|v| (v * fit).round().max(1.) as u32);
    }
    let size = match scale {
        RenderScale::Fixed => return LOGICAL_SIZE,
        RenderScale::Factor(factor) => LOGICAL_SIZE.map(|v| v as f32 * factor),
        RenderScale::Native => {
            let [_, _, width, height] = crate::present::frame_rect(window, layout);
            [width, height]
        }
    };
    // Keep the frame's aspect ratio if the device cannot fit the requested size.
    let limit = limit.max(1) as f32;
    let fit = (limit / size[0].max(size[1]).max(1.)).min(1.);
    size.map(|v| (v * fit).round().max(1.) as u32)
}
