//! Optional world-only post-processing, owned by the physical frame target.
use openmt2001::render::{COLOR_FORMAT, Renderer};

pub(super) struct Fxaa {
    pub(super) scratch: wgpu::Texture,
    binding: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

impl Fxaa {
    pub(super) fn new(renderer: &Renderer, physical: [u32; 2]) -> Self {
        let device = &renderer.device;
        let scratch = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FXAA world scratch"),
            size: wgpu::Extent3d {
                width: physical[0],
                height: physical[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR_FORMAT,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("FXAA quality"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fxaa.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("FXAA world"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: renderer.sample_count(),
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("FXAA linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("FXAA scratch binding"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &scratch.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            scratch,
            binding,
            pipeline,
        }
    }

    pub(super) fn apply(
        &self,
        renderer: &Renderer,
        color: &wgpu::Texture,
        target: &wgpu::TextureView,
    ) {
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(
            color.as_image_copy(),
            self.scratch.as_image_copy(),
            color.size(),
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("FXAA before UI"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.binding, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let _stage = openmt2001::stall_stage!("queue submit");
            renderer.queue.submit([encoder.finish()])
        };
    }
}
