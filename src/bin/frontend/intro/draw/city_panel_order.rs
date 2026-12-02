//! 0x43cb40 paints the same primary links that input promotion changes.
//! Concrete city painters borrow the graph between calls, so the previous link
//! is read after the painter, rather than retaining an independent draw list.
use super::camera_live::{
    navigation::Group,
    registration::PRIMARY,
    ui_graph::{PanelId, UiGraphState},
};

const AUCTION_NOTICE: PanelId = PanelId::OtherPrimary(8);

pub(super) fn tail(graph: Option<&UiGraphState>, auction_visible: bool) -> Option<PanelId> {
    if let Some(graph) = graph {
        let group = graph.group(Group::Primary);
        return (group.enabled != 0).then_some(group.links.tail).flatten();
    }
    // The legacy city presenter has no process graph. Fresh registration paints
    // in bind order. 0x41d700 requests promotion when an auction notice opens;
    // no general click-to-raise behavior is inferred for the other panels.
    fallback_next(None, auction_visible)
}

pub(super) fn previous(
    graph: Option<&UiGraphState>,
    auction_visible: bool,
    id: PanelId,
) -> Result<Option<PanelId>, String> {
    if let Some(graph) = graph {
        return graph.group(Group::Primary).links.previous(id);
    }
    Ok(fallback_next(Some(id), auction_visible))
}

fn fallback_next(after: Option<PanelId>, auction_visible: bool) -> Option<PanelId> {
    let mut panels = PRIMARY
        .iter()
        .map(|entry| entry.id)
        .filter(|&id| !auction_visible || id != AUCTION_NOTICE)
        .chain(auction_visible.then_some(AUCTION_NOTICE));
    if let Some(after) = after {
        panels.find(|&id| id == after)?;
    }
    panels.next()
}

#[cfg(test)]
mod tests {
    use super::super::camera_live::{group_dispatch::Links, ui_graph};
    use super::*;

    fn draw_list(graph: Option<&UiGraphState>, auction: bool) -> Vec<PanelId> {
        let mut out = Vec::new();
        let mut at = tail(graph, auction);
        while let Some(id) = at {
            out.push(id);
            at = previous(graph, auction, id).unwrap();
        }
        out
    }

    #[test]
    fn city_painter_follows_registration_and_auction_open_promotion() {
        let ordinary = draw_list(None, false);
        assert_eq!(ordinary, PRIMARY.map(|entry| entry.id));
        let promoted = draw_list(None, true);
        assert_eq!(promoted.len(), ordinary.len());
        assert_eq!(promoted.last(), Some(&AUCTION_NOTICE));
        assert_eq!(
            &promoted[..promoted.len() - 1],
            ordinary
                .iter()
                .copied()
                .filter(|&id| id != AUCTION_NOTICE)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn overlapping_city_panels_follow_the_live_links_after_promotion() {
        use PanelId::*;
        let mut graph = ui_graph::refresh_fixture([0; 600]);
        let group = graph.group_mut(Group::Primary);
        group.enabled = 1;
        group.links = Links::synthetic_draw_order(&PRIMARY.map(|entry| entry.id));
        // Invented rectangles exercise the card/auction overlap without
        // copying asset coordinates. The city submits their prepared scenes
        // through this same traversal. A third synthetic panel tests promotion
        // against a panel originally nearer the head.
        let panels = [
            (OtherPrimary(1), [10., 10., 90., 90.]),
            (OtherPrimary(9), [20., 20., 80., 80.]),
            (AUCTION_NOTICE, [30., 30., 70., 70.]),
        ];
        let top_at = |graph: &UiGraphState| {
            draw_list(Some(graph), false).into_iter().rfind(|id| {
                panels.iter().any(|(p, r)| {
                    p == id && r[0] <= 50. && r[2] >= 50. && r[1] <= 50. && r[3] >= 50.
                })
            })
        };
        assert_eq!(top_at(&graph), Some(OtherPrimary(9)));
        graph
            .group_mut(Group::Primary)
            .links
            .promote(AUCTION_NOTICE)
            .unwrap();
        assert_eq!(top_at(&graph), Some(AUCTION_NOTICE));
        // A callback can change the same list during paint. Read its new link.
        assert_eq!(tail(Some(&graph), false), Some(PRIMARY[0].id));
        graph
            .group_mut(Group::Primary)
            .links
            .promote(PRIMARY[1].id)
            .unwrap();
        assert_eq!(
            previous(Some(&graph), false, PRIMARY[0].id).unwrap(),
            Some(PRIMARY[2].id)
        );
        graph.group_mut(Group::Primary).enabled = 0;
        assert_eq!(tail(Some(&graph), true), None);
    }
}
