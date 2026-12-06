//! Retained city surfaces are prepared once at load and refreshed every frame;
//! a frame that needs more geometry or another material must not end the game.
use openmt2001::render::{PreparedScene, Renderer, SurfaceMode};

const IDENTITY: [f32; 16] = [
    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
];

fn renderer() -> Renderer {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
    }
    pollster::block_on(Renderer::new(descriptor)).unwrap()
}

/// `sets` marker sets of eight corners, three vertices each (invented geometry).
fn markers(sets: usize) -> openmt_frontend::ui::Surface {
    let mut surface = openmt_frontend::ui::Surface::solid();
    surface.vertices = vec![[0., 0., 0.5, 1., 1., 1., 0., 0.]; sets * 8 * 3];
    surface.alpha = vec![255; sets * 8 * 3];
    surface
}

fn draw(
    surface: &openmt_frontend::ui::Surface,
    mode: SurfaceMode,
) -> openmt2001::render::TexturedDraw<'_> {
    let mut draw = surface.draw();
    draw.mode = mode;
    draw
}

fn prepare(renderer: &Renderer, surface: &openmt_frontend::ui::Surface) -> PreparedScene {
    renderer
        .prepare(&[draw(surface, SurfaceMode::StaticLit)], IDENTITY, None)
        .unwrap()
}

#[test]
fn marker_surface_grows_past_its_load_time_size() {
    let renderer = renderer();
    // Load time reserves a selected target and one hovered property.
    let mut prepared = prepare(&renderer, &markers(2));
    let update = |prepared: &mut PreparedScene, sets| {
        renderer.update_surface(
            prepared,
            0,
            &draw(&markers(sets), SurfaceMode::StaticLit),
            IDENTITY,
            None,
        )
    };
    // A selected building, a hovered property, its building and two residents.
    update(&mut prepared, 5).unwrap();
    // Dropping back to one set, then up again, keeps working.
    update(&mut prepared, 1).unwrap();
    update(&mut prepared, 5).unwrap();
}

#[test]
fn a_changed_material_rebuilds_the_surface_instead_of_failing() {
    let renderer = renderer();
    let mut prepared = prepare(&renderer, &markers(1));
    renderer
        .update_surface(
            &mut prepared,
            0,
            &draw(&markers(3), SurfaceMode::Overlay),
            IDENTITY,
            None,
        )
        .unwrap();
    renderer
        .update_surface(
            &mut prepared,
            0,
            &draw(&markers(1), SurfaceMode::Overlay),
            IDENTITY,
            None,
        )
        .unwrap();
}
