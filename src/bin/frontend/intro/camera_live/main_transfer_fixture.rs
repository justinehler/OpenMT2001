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
        let c = p.construction_cells().unwrap();
        for (offset, value) in [
            (0x39c, 0),
            (0x4e8, 71),
            (0x4ec, 91),
            (0x4f0, 43),
            (0x3ac, 57),
            (0x4f4, u32::MAX),
        ] {
            c.set_word(A + offset, value).unwrap();
        }
        c.set_byte(A + 0x508, 1).unwrap();
        c.set_byte(A + 0x509, 0).unwrap();
        for i in 0..4 {
            c.set_word(0x560820 + i * 4, 201 + i).unwrap();
        }
        for i in 0..7 {
            c.set_word(0x560930 + i * 4, 301 + i).unwrap();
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
impl CompletedMainLayout {
    /// Invented control arena for lifecycle tests; no skipped registration slots.
    pub(crate) fn add_invented_toolbar_controls(&mut self) {
        let product = &mut self.prefix.prefix.prefix.prefix.inner;
        let texts = product.node(product.root).unwrap().children.clone();
        product.aliases.insert(0x3a0, texts[0]);
        product.aliases.insert(0x4b8, texts[1]);
        for (offset, label, key) in std::iter::once((0x488, Label::Overlay, 43))
            .chain((0..6).map(|i| (0x48c + i * 4, Label::Mode(i as usize), 71 + i)))
            .chain((0..5).map(|i| (0x4a4 + i * 4, Label::Info(i as usize), 91 + i)))
        {
            let id = product
                .make_visual(label, [1., 3., 111., 43., 0.5], product.root, key, 0x1234)
                .unwrap();
            let v = product.visual_mut(id).unwrap();
            v.policy338 = 1;
            v.selected336 = 1;
            v.down335 = 1;
            product.aliases.insert(offset, id);
        }
    }
}

impl CompletedMainLayout {
    /// All real layout stages over invented model/font/image data. Unlike the
    /// transfer-only fixture this creates every child through its constructor.
    pub(crate) fn construct_invented(
        p: &mut Primitives,
        model: CpuModel,
        text: &mut UiTextResources,
        images: &mut Images,
    ) -> Result<Self, String> {
        p.claim_main()?;
        let mut prefix = Some(Prefix::construct_claimed(model, text, p, images)?);
        p.main_complete_prefix();
        let mut one = Some(AwaitingChild5::continue_child1(
            &mut prefix,
            text,
            p,
            images,
        )?);
        let mut five = Some(AwaitingChild2::continue_child5(&mut one, text, p, images)?);
        let mut two = Some(AwaitingParentTail::continue_child2(
            &mut five, text, p, images,
        )?);
        CompletedMainLayout::continue_parent_tail(&mut two, text, p, images)
    }
}
