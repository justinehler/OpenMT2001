//! Auction(6) retains its own instance of the shared native modal family.
use super::super::super::visual_construction::ImageRef;
use super::prompt_construction::{Host, InitialText};
use super::*;
impl Tertiary {
    pub fn construct_modal(
        &mut self,
        fonts: &mut Fonts,
        images: [ImageRef; 3],
        text: InitialText<'_>,
        host: &mut impl Host,
    ) -> Result<(), String> {
        self.require_next(PanelId::Auction(6))?;
        if self.prompt.is_some() {
            return Err("Auction modal cannot replay".into());
        }
        let result = (|| {
            self.prompt = Some(prompt_construction::Prompt::begin_for(
                &mut self.builder,
                PanelId::Auction(6),
            )?);
            self.prompt
                .as_mut()
                .unwrap()
                .layout(&mut self.builder, fonts, images, text, host)?;
            let mut prompt = self.prompt.take().unwrap();
            let result = self.register(&mut prompt.owner);
            self.prompt = Some(prompt);
            result
        })();
        self.failed = result.is_err();
        result
    }
}
