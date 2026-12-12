//! GPU projection of the shared descriptor colour; scene base colours stay intact.
use openmt2001::hover_colour::colour;
pub use openmt2001::hover_colour::property;
use openmt2001::render_scene::Scene;
#[derive(Default, Debug)]
pub struct State {
    pub clock: openmt2001::hover_colour::Handle,
    pub target: Option<crate::tooltip::world::Target>,
    pub cursor: usize,
    uploaded: Vec<usize>,
}
impl State {
    /// Draws whose GPU vertices currently carry this state's hover tint, so
    /// they differ from the scene's own data.
    pub fn tinted_draws(&self) -> &[usize] {
        &self.uploaded
    }

    /// Mode 3 submits the same property descriptors (4b2e48–4b2e62).
    pub fn property_colours(&self, base: [u32; 52]) -> Result<[u32; 52], String> {
        self.clock.property_colours(base)
    }

    /// Scene colours remain the authoritative unmodified lighting/base input.
    /// Restore last frame's affected GPU batches, then override only vertices
    /// submitted by the retained descriptor. Reframes and daylight updates can
    /// therefore never bake the pulse into the next restoration colour.
    pub fn upload(
        &mut self,
        renderer: &openmt2001::render::Renderer,
        prepared: &mut openmt2001::render::PreparedScene,
        scene: &Scene,
    ) -> Result<(), String> {
        let output = self.clock.output().ok().flatten();
        let active: Vec<_> = scene
            .descriptor_spans
            .iter()
            .filter(|span| output.is_some_and(|(id, _)| id == span.descriptor))
            .collect();
        let mut indices = std::mem::take(&mut self.uploaded);
        indices.extend(active.iter().map(|span| span.draw));
        indices.sort_unstable();
        indices.dedup();
        let mut draws = indices
            .into_iter()
            .map(|i| {
                scene
                    .draws
                    .get(i)
                    .cloned()
                    .map(|draw| (i, draw))
                    .ok_or("hover draw missing")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if let Some((_, factor)) = output {
            for span in active {
                let tint = colour(span.base_colour, factor);
                // 4f2580 uses normal lighting only for the white sentinel.
                if tint == u32::MAX {
                    continue;
                }
                let draw = &mut draws
                    .iter_mut()
                    .find(|(i, _)| *i == span.draw)
                    .ok_or("hover batch missing")?
                    .1;
                let rgb = [16, 8, 0].map(|shift| ((tint >> shift) & 255) as f32 / 255.);
                for i in span.vertices.clone() {
                    draw.vertices.get_mut(i).ok_or("hover vertex missing")?[3..6]
                        .copy_from_slice(&rgb);
                    if let Some(specular) = &mut draw.specular {
                        specular[i] = [0.; 3];
                    }
                    // Direct hover colour overrides any light-key lookup while hovered.
                    if let Some(keys) = &mut draw.light_keys {
                        keys[i] = 0;
                    }
                }
                self.uploaded.push(span.draw);
            }
        }
        let updates = draws
            .iter()
            .map(|(i, draw)| (*i, draw.borrowed()))
            .collect::<Vec<_>>();
        renderer.update_dynamic_vertices_batch(prepared, &updates)
    }
}
