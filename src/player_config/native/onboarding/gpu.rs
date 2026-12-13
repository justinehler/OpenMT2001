//! Draws a `Frame` with wgpu: one pipeline, one instanced quad per shape.
//! Rounded boxes, check marks and spinners are computed per pixel from
//! distance fields (so their edges are smooth at any scale); text is a
//! coverage atlas of letters rasterised at the screen's own pixel size.
use super::{
    font::Fonts,
    view::{Frame, Palette, Shape},
};
use std::{collections::HashMap, sync::Arc};
use winit::window::Window;

const ATLAS: u32 = 1024;
const SHADER: &str = include_str!("onboarding.wgsl");

/// One quad as the shader reads it.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rect: [f32; 4],
    fill: [f32; 4],
    border: [f32; 4],
    params: [f32; 4],
    uv: [f32; 4],
}
const MODE_BOX: f32 = 0.;
const MODE_TEXT: f32 = 1.;
const MODE_CHECK: f32 = 2.;
const MODE_SPINNER: f32 = 3.;

#[derive(Clone, Copy, Debug)]
struct Slot {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
}

/// Where each letter lives in the atlas. Shelf packing: letters go left to
/// right on a row, and a new row starts when one does not fit.
pub(super) struct Atlas {
    cursor: (u32, u32),
    row: u32,
    slots: HashMap<(bool, u32, char), Option<Slot>>,
    /// Letters drawn since the last upload: where, how big, and their pixels.
    pending: Vec<(Slot, Vec<u8>)>,
    full: bool,
}
impl Atlas {
    fn new() -> Self {
        Self {
            cursor: (1, 1),
            row: 0,
            slots: HashMap::new(),
            pending: Vec::new(),
            full: false,
        }
    }
    fn clear(&mut self) {
        *self = Self::new();
    }
    /// A place for a `width` x `height` letter, with a pixel of margin.
    fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width + 2 > ATLAS || height + 2 > ATLAS {
            return None;
        }
        if self.cursor.0 + width + 1 > ATLAS {
            self.cursor = (1, self.cursor.1 + self.row + 1);
            self.row = 0;
        }
        if self.cursor.1 + height + 1 > ATLAS {
            return None;
        }
        let at = self.cursor;
        self.cursor.0 += width + 1;
        self.row = self.row.max(height);
        Some(at)
    }
    fn slot(&mut self, fonts: &Fonts, bold: bool, em: f32, character: char) -> Option<Slot> {
        let key = (bold, (em * 16.).round() as u32, character);
        if let Some(slot) = self.slots.get(&key) {
            return *slot;
        }
        let slot = fonts.raster(bold, em, character).and_then(|raster| {
            let (x, y) = self.allocate(raster.width, raster.height).or_else(|| {
                self.full = true;
                None
            })?;
            let slot = Slot {
                x,
                y,
                width: raster.width,
                height: raster.height,
                left: raster.left,
                top: raster.top,
            };
            self.pending.push((slot, raster.coverage));
            Some(slot)
        });
        if !self.full {
            self.slots.insert(key, slot);
        }
        slot
    }
}

fn linear(color: [f32; 4], srgb: bool) -> [f32; 4] {
    if !srgb {
        return color;
    }
    let convert = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [
        convert(color[0]),
        convert(color[1]),
        convert(color[2]),
        color[3],
    ]
}

/// The quads for a frame at `scale` pixels per point. Text letters are
/// placed on whole pixels so they stay crisp.
fn instances(
    frame: &Frame,
    fonts: &Fonts,
    atlas: &mut Atlas,
    scale: f32,
    srgb: bool,
) -> Vec<Instance> {
    let mut out = Vec::with_capacity(frame.shapes.len() * 4);
    let atlas_size = ATLAS as f32;
    for shape in &frame.shapes {
        match shape {
            Shape::Box {
                rect,
                fill,
                radius,
                border,
            } => {
                if rect.w <= 0. || rect.h <= 0. {
                    continue;
                }
                let (width, border) = border.map_or((0., [0.; 4]), |(w, c)| (w * scale, c));
                out.push(Instance {
                    rect: [
                        rect.x * scale,
                        rect.y * scale,
                        rect.w * scale,
                        rect.h * scale,
                    ],
                    fill: linear(*fill, srgb),
                    border: linear(border, srgb),
                    params: [*radius * scale, width, MODE_BOX, 0.],
                    uv: [0.; 4],
                });
            }
            Shape::Check { rect, color } => out.push(Instance {
                rect: [
                    rect.x * scale,
                    rect.y * scale,
                    rect.w * scale,
                    rect.h * scale,
                ],
                fill: linear(*color, srgb),
                border: [0.; 4],
                params: [0., 0., MODE_CHECK, 0.],
                uv: [0.; 4],
            }),
            Shape::Spinner { rect, color, turn } => out.push(Instance {
                rect: [
                    rect.x * scale,
                    rect.y * scale,
                    rect.w * scale,
                    rect.h * scale,
                ],
                fill: linear(*color, srgb),
                border: [0.; 4],
                params: [0., (rect.w * 0.14).max(1.5) * scale, MODE_SPINNER, *turn],
                uv: [0.; 4],
            }),
            Shape::Text {
                x,
                baseline,
                em,
                bold,
                color,
                text,
            } => {
                let em_px = em * scale;
                let mut pen = x * scale;
                let line = (baseline * scale).round();
                let color = linear(*color, srgb);
                for character in text.chars() {
                    if let Some(slot) = atlas.slot(fonts, *bold, em_px, character) {
                        let left = (pen.round() + slot.left as f32).round();
                        let top = line + slot.top as f32;
                        out.push(Instance {
                            rect: [left, top, slot.width as f32, slot.height as f32],
                            fill: color,
                            border: [0.; 4],
                            params: [0., 0., MODE_TEXT, 0.],
                            uv: [
                                slot.x as f32 / atlas_size,
                                slot.y as f32 / atlas_size,
                                (slot.x + slot.width) as f32 / atlas_size,
                                (slot.y + slot.height) as f32 / atlas_size,
                            ],
                        });
                    }
                    pen += fonts.advance(*bold, em_px, character);
                }
            }
        }
    }
    out
}

/// Everything that draws a frame into any texture view: the surface of the
/// window, or an image in a test.
struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    bind: wgpu::BindGroup,
    texture: wgpu::Texture,
    instances: wgpu::Buffer,
    capacity: usize,
    atlas: Atlas,
    srgb: bool,
}

impl Renderer {
    fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Setup window"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Setup window"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x4,
                        2 => Float32x4,
                        3 => Float32x4,
                        4 => Float32x4,
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Setup letters"),
            size: wgpu::Extent3d {
                width: ATLAS,
                height: ATLAS,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let capacity = 1024;
        let instances = Self::instance_buffer(&device, capacity);
        Self {
            device,
            queue,
            pipeline,
            globals,
            bind,
            texture,
            instances,
            capacity,
            atlas: Atlas::new(),
            srgb: format.is_srgb(),
        }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Setup shapes"),
            size: (capacity * std::mem::size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn upload_letters(&mut self) {
        for (slot, pixels) in self.atlas.pending.drain(..) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: slot.x,
                        y: slot.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(slot.width),
                    rows_per_image: Some(slot.height),
                },
                wgpu::Extent3d {
                    width: slot.width,
                    height: slot.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Draws one frame, `size` pixels across, into `view`. The atlas starts
    /// over, once, if it ever fills up.
    fn draw(
        &mut self,
        frame: &Frame,
        fonts: &Fonts,
        scale: f32,
        size: (u32, u32),
        view: &wgpu::TextureView,
    ) {
        let mut shapes = instances(frame, fonts, &mut self.atlas, scale, self.srgb);
        if self.atlas.full {
            self.atlas.clear();
            shapes = instances(frame, fonts, &mut self.atlas, scale, self.srgb);
        }
        self.upload_letters();
        if shapes.len() > self.capacity {
            self.capacity = shapes.len().next_power_of_two();
            self.instances = Self::instance_buffer(&self.device, self.capacity);
        }
        self.queue
            .write_buffer(&self.instances, 0, bytemuck::cast_slice(&shapes));
        self.queue.write_buffer(
            &self.globals,
            0,
            bytemuck::cast_slice(&[size.0 as f32, size.1 as f32, 0., 0.]),
        );
        let hex = Palette::BACKGROUND;
        let background = linear(
            [
                ((hex >> 16) & 0xff) as f32 / 255.,
                ((hex >> 8) & 0xff) as f32 / 255.,
                (hex & 0xff) as f32 / 255.,
                1.,
            ],
            self.srgb,
        );
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(background[0]),
                            g: f64::from(background[1]),
                            b: f64::from(background[2]),
                            a: 1.,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..shapes.len() as u32);
        }
        self.queue.submit([encoder.finish()]);
    }
}

pub(super) struct Gpu {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

impl Gpu {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        #[cfg_attr(not(any(test, feature = "test-support")), allow(unused_mut))]
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        #[cfg(any(test, feature = "test-support"))]
        crate::render::without_debug_utils_for_tests(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance.create_surface(window.clone())?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        let (device, queue) = adapter.request_device(&Default::default()).await?;
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("No setup surface configuration")?;
        surface.configure(&device, &config);
        let renderer = Renderer::new(device, queue, config.format);
        Ok(Self {
            window,
            surface,
            config,
            renderer,
        })
    }

    pub fn resize(&mut self) {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if self.config.width != size.width || self.config.height != size.height {
            self.config.width = size.width;
            self.config.height = size.height;
            self.surface.configure(&self.renderer.device, &self.config);
        }
    }

    pub fn render(&mut self, frame: &Frame, fonts: &Fonts) {
        self.resize();
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let surface = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(surface)
            | wgpu::CurrentSurfaceTexture::Suboptimal(surface) => surface,
            _ => {
                self.surface.configure(&self.renderer.device, &self.config);
                return;
            }
        };
        let view = surface.texture.create_view(&Default::default());
        self.renderer.draw(
            frame,
            fonts,
            self.window.scale_factor() as f32,
            (size.width, size.height),
            &view,
        );
        self.renderer.queue.present(surface);
    }
}

/// A frame drawn into an image, as RGBA bytes, for tests: `None` when this
/// machine has no graphics adapter at all (not even a software one).
#[cfg(test)]
pub(super) fn render_image(
    frame: &Frame,
    fonts: &Fonts,
    scale: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    use super::view::{HEIGHT, WIDTH};
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    crate::render::without_debug_utils_for_tests(&mut descriptor);
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).ok()?;
    let (width, height) = (
        (WIDTH * scale).round() as u32,
        (HEIGHT * scale).round() as u32,
    );
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let mut renderer = Renderer::new(device, queue, format);
    renderer.draw(
        frame,
        fonts,
        scale,
        (width, height),
        &target.create_view(&Default::default()),
    );
    let row = (width * 4).next_multiple_of(256);
    let buffer = renderer.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = renderer.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    renderer.queue.submit([encoder.finish()]);
    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            sender.send(result).unwrap()
        });
    renderer
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .ok()?;
    receiver.recv().ok()?.ok()?;
    let bytes = buffer.slice(..).get_mapped_range().ok()?;
    let mut image = Vec::with_capacity((width * height * 4) as usize);
    for line in 0..height {
        let start = (line * row) as usize;
        image.extend_from_slice(&bytes[start..start + (width * 4) as usize]);
    }
    Some((width, height, image))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_config::native::onboarding::view::{Rect, Shape};

    #[test]
    fn the_atlas_packs_rows_without_overlap_and_reports_when_full() {
        let mut atlas = Atlas::new();
        let mut placed: Vec<(u32, u32, u32, u32)> = Vec::new();
        while let Some((x, y)) = atlas.allocate(40, 30) {
            for (px, py, pw, ph) in &placed {
                assert!(
                    x >= px + pw || px >= &(x + 40) || y >= py + ph || py >= &(y + 30),
                    "overlap at {x},{y}"
                );
            }
            assert!(x + 40 < ATLAS && y + 30 < ATLAS);
            placed.push((x, y, 40, 30));
            assert!(placed.len() < 2000);
        }
        assert!(placed.len() > 600, "{} letters fit", placed.len());
        assert!(atlas.allocate(ATLAS, 5).is_none());
    }

    #[test]
    fn letters_are_rasterised_once_per_size_and_style() {
        let fonts = Fonts::new();
        let mut atlas = Atlas::new();
        let first = atlas.slot(&fonts, false, 28., 'A').unwrap();
        let again = atlas.slot(&fonts, false, 28., 'A').unwrap();
        assert_eq!((first.x, first.y), (again.x, again.y));
        assert_eq!(atlas.pending.len(), 1);
        atlas.slot(&fonts, true, 28., 'A').unwrap();
        atlas.slot(&fonts, false, 14., 'A').unwrap();
        assert_eq!(atlas.pending.len(), 3);
        assert!(atlas.slot(&fonts, false, 28., ' ').is_none());
    }

    #[test]
    fn a_frame_becomes_pixel_aligned_text_and_scaled_boxes() {
        let fonts = Fonts::new();
        let mut atlas = Atlas::new();
        let frame = Frame {
            shapes: vec![
                Shape::Box {
                    rect: Rect::new(10., 20., 100., 40.),
                    fill: [1., 0., 0., 1.],
                    radius: 8.,
                    border: Some((1., [0., 1., 0., 1.])),
                },
                Shape::Text {
                    x: 12.3,
                    baseline: 40.4,
                    em: 14.,
                    bold: false,
                    color: [1.; 4],
                    text: "Hi there".into(),
                },
            ],
            hits: Vec::new(),
        };
        let at_two = instances(&frame, &fonts, &mut atlas, 2., false);
        assert_eq!(at_two[0].rect, [20., 40., 200., 80.]);
        assert_eq!(at_two[0].params[0], 16.);
        assert_eq!(at_two[0].params[1], 2.);
        // Seven letters have shapes; the space has none.
        assert_eq!(at_two.len(), 1 + 7);
        for letter in &at_two[1..] {
            assert_eq!(letter.rect[0].fract(), 0., "{:?}", letter.rect);
            assert_eq!(letter.rect[1].fract(), 0., "{:?}", letter.rect);
            assert_eq!(letter.params[2], MODE_TEXT);
        }
        let lefts: Vec<f32> = at_two[1..].iter().map(|i| i.rect[0]).collect();
        assert!(lefts.windows(2).all(|w| w[0] < w[1]), "{lefts:?}");
        // The same words at three times the density take more room.
        let at_three = instances(&frame, &fonts, &mut atlas, 3., false);
        assert!(at_three.last().unwrap().rect[0] > at_two.last().unwrap().rect[0]);
    }

    #[test]
    fn srgb_surfaces_get_linear_colours_and_others_are_left_alone() {
        assert_eq!(linear([0.5, 0.5, 0.5, 0.7], false), [0.5, 0.5, 0.5, 0.7]);
        let converted = linear([0.5, 1., 0., 0.7], true);
        assert!((converted[0] - 0.214).abs() < 0.001);
        assert_eq!((converted[1], converted[2], converted[3]), (1., 0., 0.7));
    }

    #[test]
    fn the_shader_names_the_entry_points_the_pipeline_uses() {
        assert!(SHADER.contains("fn vertex") && SHADER.contains("fn fragment"));
        assert_eq!(std::mem::size_of::<Instance>(), 80);
    }
}
