//! Invented transfer-boundary fixture, not a stand-in for the full constructor.
use super::*;
impl CompletedMainLayout {
    pub(crate) fn invented_transfer_layout(
        p: &mut Primitives,
        model: CpuModel,
        fonts: &mut Fonts,
    ) -> Self {
        p.claim_main().unwrap();
        p.construct_main(model).unwrap();
        let owner = NEXT_OWNER.fetch_add(1, Ordering::Relaxed);
        p.retain_main_node_owner(owner);
        let root = NodeId { owner, slot: 0 };
        let mut product = Product {
            text_identity: ResourceIdentity::new(),
            image_identity: ResourceIdentity::new(),
            child1: None,
            child5: None,
            child2: None,
            phase: MainPhase::Constructing,
            owner,
            nodes: Vec::new(),
            journal: Vec::new(),
            root,
            aliases: BTreeMap::new(),
            buttons: BTreeMap::new(),
            infos: [None; 5],
            counter: 0,
            regions: Vec::new(),
            mode_metadata: Vec::new(),
            main_window: [1., 2., 101., 22., 0.5],
            scrollbar_width: 0.,
            child0: None,
            source_static_preimage: Vec::new(),
            child0_preimage: Vec::new(),
        };
        product.allocate(
            Label::Main,
            Family::Panel,
            [1., 2., 101., 22.],
            Subtype::Panel {
                caption_source: A + 0x188,
            },
            0x1234,
        );
        for (key, bytes) in [b"Amber".as_slice(), b"Birch".as_slice()]
            .into_iter()
            .enumerate()
        {
            let id = product
                .make_text(
                    Label::Additional(key as u32),
                    [1., 2., 101., 22., 0.5],
                    key as u32,
                    0x1234,
                )
                .unwrap();
            product
                .text_mut(id)
                .unwrap()
                .literal(fonts, bytes, &[])
                .unwrap();
        }
        product.phase = MainPhase::AwaitingBinding;
        p.main_layout_returned();
        Self {
            prefix: AwaitingParentTail {
                prefix: AwaitingChild2 {
                    prefix: AwaitingChild5 {
                        prefix: AwaitingOtherMainChildren {
                            inner: Box::new(product),
                        },
                    },
                },
            },
        }
    }
}
