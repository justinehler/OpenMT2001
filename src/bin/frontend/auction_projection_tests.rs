use super::*;
use crate::auction_panel::projection::Projection;
use crate::render_settings::{FrameLayout, RenderSettings};
use crate::ui::Surface;

fn seat_clips(world_size: [f32; 2]) -> Vec<glam::Vec4> {
    let camera = glam::Mat4::from_cols_array(
        &crate::auction_scene::Assets::camera_matrix_for_size(world_size).unwrap(),
    );
    crate::auction_scene::initial_layout(&[0, 1, 2, 3, 4, 5]).unwrap()[7..13]
        .iter()
        .map(|pose| {
            let [x, y, z] = pose.position;
            camera * glam::Vec4::new(x, y - 1., z, 1.)
        })
        .collect()
}

fn plates(anchors: impl Iterator<Item = [f32; 2]>) -> Surface {
    let mut surface = Surface::solid();
    for (i, point) in anchors.enumerate() {
        let [x, y, w, h] =
            crate::auction_labels::Bounds::from_projected(point, [640, 480], false, false)
                .background;
        surface.rect(
            [x, y, x + w, y + h],
            [0xff202020 + ((i as u32 + 1) << 16); 4],
        );
    }
    surface
}

fn draw_plates(renderer: &Renderer, frame: &FrameTarget, plates: &Surface) -> Vec<u8> {
    let camera = [
        2. / 640.,
        0.,
        0.,
        0.,
        0.,
        -2. / 480.,
        0.,
        0.,
        0.,
        0.,
        1.,
        0.,
        -1.,
        1.,
        0.,
        1.,
    ];
    let empty = renderer.prepare(&[], camera, None).unwrap();
    let overlay = renderer.prepare(&[plates.draw()], camera, None).unwrap();
    renderer.draw_prepared(&frame.world_color_view, &frame.world_depth_view, &empty);
    frame.finish_world(renderer);
    renderer.draw_overlay(&frame.color_view, &frame.depth_view, &overlay);
    readback(renderer, &frame.color)
}

#[test]
fn auction_plates_original_stretch_and_pillarbox_match_unchanged_bytes() {
    let _gpu = crate::gpu_test::guard();
    let renderer = renderer(&_gpu);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    for layout in [
        RenderSettings::original().frame_layout,
        FrameLayout::Stretch,
        FrameLayout::Pillarbox,
    ] {
        for window in [[1280, 960], [1920, 1080], [3440, 1440]] {
            let frame =
                FrameTarget::for_scale(&presenter, &renderer, RenderScale::Fixed, layout, window);
            let world = world_logical_size(window, layout);
            let projection = Projection::new(world, layout, frame.physical_size());
            let clips = seat_clips(world);
            let actual = plates(clips.iter().map(|&clip| projection.anchor(clip)));
            // Independent copy of the pre-fix auction participant anchor path.
            let unchanged = plates(
                clips
                    .iter()
                    .map(|clip| [(clip.x / clip.w + 1.) * 320., (1. - clip.y / clip.w) * 240.]),
            );
            assert_eq!(
                bytemuck::cast_slice::<_, u8>(&actual.vertices),
                bytemuck::cast_slice::<_, u8>(&unchanged.vertices),
                "plate vertex bytes changed: {layout:?}, {window:?}",
            );
            assert_eq!(
                draw_plates(&renderer, &frame, &actual),
                draw_plates(&renderer, &frame, &unchanged),
                "plate output bytes changed: {layout:?}, {window:?}",
            );
        }
    }
}

#[test]
fn auction_plates_follow_world_anchors_at_16_9_and_21_9_aspect() {
    let _gpu = crate::gpu_test::guard();
    let mut renderer = renderer(&_gpu);
    renderer.set_aspect_ui(true);
    let presenter = OffscreenPresenter {
        renderer: &renderer,
        blit: Blit::new(&renderer.device, COLOR_FORMAT),
        format: COLOR_FORMAT,
    };
    for layout in [FrameLayout::Aspect, FrameLayout::Widescreen] {
        for window in [[1440, 900], [1920, 1080], [3440, 1440]] {
            for scale in [RenderScale::Fixed, RenderScale::Native] {
                let frame = FrameTarget::for_scale(&presenter, &renderer, scale, layout, window);
                let world = world_logical_size(window, layout);
                let size = frame.physical_size();
                let projection = Projection::new(world, layout, size);
                let clips = seat_clips(world);
                let mut surface = plates(clips.iter().map(|&clip| projection.anchor(clip)));
                // Ordinary HUD remains square and fixed on the 640x480 canvas.
                surface.rect([300., 400., 340., 440.], [0xffff0000; 4]);
                let pixels = draw_plates(&renderer, &frame, &surface);
                let bounds = |color: [u8; 3]| {
                    let mut bounds = [size[0], size[1], 0, 0];
                    for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                        if pixel[..3] == color {
                            let [x, y] = [i as u32 % size[0], i as u32 / size[0]];
                            bounds = [
                                bounds[0].min(x),
                                bounds[1].min(y),
                                bounds[2].max(x + 1),
                                bounds[3].max(y + 1),
                            ];
                        }
                    }
                    assert!(bounds[2] > bounds[0], "missing plate/HUD: {color:?}");
                    bounds
                };
                for (i, clip) in clips.iter().enumerate() {
                    let [l, t, r, b] = bounds([33 + i as u8, 32, 32]);
                    let expected = [
                        (clip.x / clip.w + 1.) * 0.5 * size[0] as f32,
                        (1. - clip.y / clip.w) * 0.5 * size[1] as f32,
                    ];
                    for (actual, expected) in [
                        ((l + r) as f32 * 0.5, expected[0]),
                        ((t + b) as f32 * 0.5, expected[1]),
                    ] {
                        // The renderer applies the original half-pixel UI shift.
                        assert!(
                            (actual - expected).abs() <= 1.5,
                            "{layout:?}, {window:?}, {scale:?}, seat {i}: {actual} != {expected}"
                        );
                    }
                }
                let [l, t, r, b] = bounds([255, 0, 0]);
                assert!((r - l).abs_diff(b - t) <= 1, "HUD aspect changed");
            }
        }
    }
}
