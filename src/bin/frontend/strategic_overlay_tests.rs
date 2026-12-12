use super::*;
use crate::render_settings::FrameLayout::{self, Aspect, Pillarbox, Stretch, Widescreen};

// Synthetic equivalents of Locator's leading footprint, projected civic icon
// and short label draws, followed by a screen-anchored panel. No original data.
fn strategic_pixels(
    renderer: &Renderer,
    layout: FrameLayout,
    window: [u32; 2],
    scale: RenderScale,
    mark_world: bool,
) -> Vec<u8> {
    let presenter = OffscreenPresenter {
        renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let frame = FrameTarget::for_scale(&presenter, renderer, scale, layout, window);
    let rectangle = |[l, t, r, b]: [f32; 4]| {
        let vertex = |x, y| [x, y, 0.5, 1., 1., 1., 0., 0.];
        [
            vertex(l, b),
            vertex(r, b),
            vertex(l, t),
            vertex(l, t),
            vertex(r, b),
            vertex(r, t),
        ]
    };
    let solid = |vertices, rgba, mode| TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width: 1,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    };
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    // Three property squares spanning both sides of the full-window map.
    let squares = [-0.7, 0., 0.7].map(|x| rectangle([x - 0.06, 0.12, x + 0.06, -0.12]));
    let square_vertices = squares.concat();
    let world = renderer
        .prepare(
            &[solid(
                &square_vertices,
                &[80, 80, 80, 255],
                SurfaceMode::StaticOpaque,
            )],
            identity,
            None,
        )
        .unwrap();
    renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &world);
    frame.finish_world(renderer);
    let footprints = [-0.7, 0., 0.7]
        .map(|x| rectangle([x - 0.03, 0.09, x + 0.03, 0.04]))
        .concat();
    let canvas = if mark_world {
        crate::locator::world_overlay_canvas(renderer, world_logical_size(window, layout))
    } else {
        // The unchanged path always used the original screen canvas, even
        // though the world projection had already expanded with the window.
        [640., 480.]
    };
    let marker_scale = 640. / canvas[0];
    let icons = [-0.7, 0., 0.7]
        .map(|x| {
            rectangle([
                x - 0.015 * marker_scale,
                0.02,
                x + 0.015 * marker_scale,
                -0.02,
            ])
        })
        .concat();
    let labels = [-0.7, 0., 0.7]
        .map(|x| {
            rectangle([
                x - 0.04 * marker_scale,
                -0.05,
                x + 0.04 * marker_scale,
                -0.09,
            ])
        })
        .concat();
    let panel = rectangle([-1., 1., -0.9, 0.8]);
    let mut overlay = renderer
        .prepare(
            &[
                solid(&footprints, &[0, 255, 0, 255], SurfaceMode::Overlay),
                solid(&icons, &[255, 0, 0, 255], SurfaceMode::Overlay),
                solid(&labels, &[0, 0, 255, 255], SurfaceMode::Overlay),
                solid(&panel, &[255, 255, 0, 255], SurfaceMode::Overlay),
            ],
            identity,
            None,
        )
        .unwrap();
    if mark_world {
        overlay.set_world_overlay_prefix(3).unwrap();
    }
    renderer.draw_overlay(&frame.color_view, &frame.depth_view, &overlay);
    presenter
        .blit
        .capture(
            &renderer.device,
            &renderer.queue,
            &frame.binding,
            window[0],
            window[1],
        )
        .unwrap()
        .rgba
}

#[test]
fn strategic_overlay_original_stretch_and_pillarbox_bytes_unchanged() {
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
    assert_eq!(
        crate::render_settings::RenderSettings::default().frame_layout,
        Stretch
    );
    for window in [[1280, 960], [1920, 1080], [3440, 1440]] {
        for layout in [Stretch, Pillarbox] {
            for scale in [RenderScale::Fixed, RenderScale::Native] {
                assert_eq!(
                    strategic_pixels(&renderer, layout, window, scale, true),
                    strategic_pixels(&renderer, layout, window, scale, false),
                    "{layout:?} {window:?} {scale:?}: byte comparison with unchanged overlay path",
                );
            }
        }
    }
}

#[test]
fn strategic_overlay_aspect_icons_footprints_labels_align_with_property_squares() {
    let _gpu = crate::gpu_test::guard();
    let mut renderer = renderer(&_gpu);
    renderer.set_aspect_ui(true);
    for layout in [Aspect, Widescreen] {
        for window @ [width, height] in [[1440, 900], [1920, 1080], [3440, 1440]] {
            let pixels = strategic_pixels(&renderer, layout, window, RenderScale::Fixed, true);
            let old = strategic_pixels(&renderer, layout, window, RenderScale::Fixed, false);
            let pixel = |image: &[u8], x: f32, y: f32| {
                let px = ((x + 1.) * width as f32 * 0.5) as usize;
                let py = ((1. - y) * height as f32 * 0.5) as usize;
                let at = (py * width as usize + px) * 4;
                image[at..at + 3].to_vec()
            };
            for x in [-0.7, 0., 0.7] {
                for (y, color) in [
                    (0.065, [0, 255, 0]),
                    (0., [255, 0, 0]),
                    (-0.07, [0, 0, 255]),
                ] {
                    assert_eq!(
                        pixel(&pixels, x, y),
                        color,
                        "{window:?} property at {x}, marker {y}"
                    );
                    if x != 0. {
                        assert_ne!(
                            pixel(&old, x, y),
                            color,
                            "regression must fail on the old path"
                        );
                    }
                }
                assert_eq!(
                    pixel(&pixels, x + 0.05, 0.),
                    [80, 80, 80],
                    "property square remains in place"
                );
            }
            let mut icon_bounds = [width, height, 0, 0];
            for (index, rgba) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let x = index as u32 % width;
                let y = index as u32 / width;
                if x < width / 3 && rgba[..3] == [255, 0, 0] {
                    icon_bounds[0] = icon_bounds[0].min(x);
                    icon_bounds[1] = icon_bounds[1].min(y);
                    icon_bounds[2] = icon_bounds[2].max(x);
                    icon_bounds[3] = icon_bounds[3].max(y);
                }
            }
            let icon_width = icon_bounds[2] - icon_bounds[0] + 1;
            let icon_height = icon_bounds[3] - icon_bounds[1] + 1;
            assert!(
                icon_width.abs_diff(icon_height) <= 2,
                "aspect icon remains square: {icon_bounds:?}"
            );
            // HUD still starts at the centred 4:3 viewport, leaving the world outside.
            let ui_left = 1. - (height as f32 * 4. / 3.) / width as f32;
            assert_eq!(pixel(&pixels, -1. + ui_left + 0.01, 0.9), [255, 255, 0]);
            assert_ne!(pixel(&pixels, -0.99, 0.9), [255, 255, 0]);
        }
    }
}

/// 0x43cb40 paints primary panels tail to head. D (0x574488) owns the map
/// markers and is first, so a popup (the prompt, 0x575d98) is composited over
/// them and tints them through its own alpha; C (0x58e8d0) paints after it.
/// Invented colours and rectangles only.
fn layered_popup_pixels(split: bool) -> (Vec<u8>, [usize; 2], [usize; 2]) {
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
    let window = [640, 480];
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    let frame = FrameTarget::for_scale(
        &presenter,
        &renderer,
        RenderScale::Fixed,
        FrameLayout::Stretch,
        window,
    );
    let rectangle = |[l, t, r, b]: [f32; 4]| {
        let vertex = |x, y| [x, y, 0.5, 1., 1., 1., 0., 0.];
        [
            vertex(l, b),
            vertex(r, b),
            vertex(l, t),
            vertex(l, t),
            vertex(r, b),
            vertex(r, t),
        ]
    };
    let solid = |vertices, rgba, mode| TexturedDraw {
        view_projection: None,
        vertices,
        specular: None,
        diffuse_alpha: None,
        light_keys: None,
        mode,
        width: 1,
        height: 1,
        rgba,
        mipmaps: false,
        secondary: None,
    };
    let identity = glam::Mat4::IDENTITY.to_cols_array();
    let backdrop = rectangle([-1., 1., 1., -1.]);
    let base = renderer
        .prepare(
            &[solid(
                &backdrop,
                &[80, 80, 80, 255],
                SurfaceMode::StaticOpaque,
            )],
            identity,
            None,
        )
        .unwrap();
    renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &base);
    frame.finish_world(&renderer);
    // One retained locator scene: a marker first, a panel body after it.
    let marker = rectangle([-0.2, 0.2, 0.2, -0.2]).to_vec();
    let body = rectangle([-1., 1., -0.9, 0.8]).to_vec();
    let mut locator = renderer
        .prepare(
            &[
                solid(&marker, &[255, 0, 0, 255], SurfaceMode::Overlay),
                solid(&body, &[255, 255, 0, 255], SurfaceMode::Overlay),
            ],
            identity,
            None,
        )
        .unwrap();
    locator.set_world_overlay_prefix(1).unwrap();
    let popup_vertices = rectangle([-0.5, 0.5, 0.5, -0.5]).to_vec();
    let popup = renderer
        .prepare(
            &[solid(
                &popup_vertices,
                &[0, 0, 255, 128],
                SurfaceMode::Overlay,
            )],
            identity,
            None,
        )
        .unwrap();
    let (color, depth) = (&frame.color_view, &frame.depth_view);
    if split {
        renderer.draw_overlay_world(color, depth, &locator);
        renderer.draw_overlay(color, depth, &popup);
        renderer.draw_overlay_hud(color, depth, &locator);
    } else {
        // The old order: the whole locator scene painted after the popup.
        renderer.draw_overlay(color, depth, &popup);
        renderer.draw_overlay(color, depth, &locator);
    }
    let rgba = presenter
        .blit
        .capture(
            &renderer.device,
            &renderer.queue,
            &frame.binding,
            window[0],
            window[1],
        )
        .unwrap()
        .rgba;
    let at = |x: f32, y: f32| {
        [
            ((x + 1.) * 0.5 * window[0] as f32) as usize,
            ((1. - y) * 0.5 * window[1] as f32) as usize,
        ]
    };
    (rgba, at(0., 0.), at(-0.95, 0.9))
}

#[test]
fn map_markers_are_dimmed_by_a_popup_and_the_locator_body_stays_above_it() {
    let pixel = |image: &[u8], [x, y]: [usize; 2]| {
        let at = (y * 640 + x) * 4;
        [image[at], image[at + 1], image[at + 2]]
    };
    let (layered, marker, body) = layered_popup_pixels(true);
    let [red, _, blue] = pixel(&layered, marker);
    assert!(
        (60..250).contains(&red) && blue > 60,
        "marker keeps some red and takes the popup's tint: {:?}",
        pixel(&layered, marker)
    );
    assert_eq!(pixel(&layered, body), [255, 255, 0], "body paints over");
    let (old, marker, _) = layered_popup_pixels(false);
    assert_eq!(
        pixel(&old, marker),
        [255, 0, 0],
        "the old order left the marker undimmed over the popup"
    );
}
