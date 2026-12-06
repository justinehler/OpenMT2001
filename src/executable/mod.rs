//! The boundary between the user's executable and the engine's 1.4 data keys.
//! All parsing is read-only; native code and addresses are never executed.

pub mod ai;
mod ai_behaviour;
pub mod audio;
pub mod cards;
pub mod character_names;
pub mod derived;
pub mod game_data;
pub mod identity;
pub(crate) mod instruction_shape;
pub mod known;
pub(crate) mod loader;
pub mod model_references;
pub mod notice;
mod panels;
pub mod presentation;
pub mod process;
pub mod product_version;
pub mod raw_pe;
pub mod registrations;
pub mod release;
mod render_scenes;
#[cfg(any(test, feature = "test-support"))]
pub mod resident_testing;
mod residents;
pub mod resolver;
pub mod schema;
mod session_text;
pub mod text;
mod text_banks;
pub mod text_fields;
pub mod transport;
pub mod world;

use raw_pe::RawPe;
use resolver::{Resolution, ResolveError, ResolvedSpan, Resolver};
use schema::*;

/// Owns the supplied file and its resolution products. An installation
/// can share this owner (e.g. via Arc) and issue cheap PeImage views. There is no
/// global cache or lifetime extension; derived bytes live exactly as long as it.
pub struct ExecutableData {
    named_data: std::sync::OnceLock<Result<crate::game_data::GameDataStore, String>>,
    raw: RawPe<'static>,
    resolution: Resolution,
    text_namespace: Option<text::TextNamespace>,
    release: release::Release,
    pub(crate) names: registrations::names::Names,
    registrations: std::sync::OnceLock<Result<registrations::Registrations, String>>,
}

impl ExecutableData {
    pub fn resolve(bytes: Vec<u8>, resolution: Resolution) -> Result<Self, ResolveError> {
        let text_namespace = text::TextNamespace::for_executable(&bytes);
        let release = release::Release::identify(&bytes);
        let raw = RawPe::parse_owned(bytes).map_err(ResolveError::Malformed)?;
        resolution.validate_sources(&raw)?;
        notice::Report::current().include_resolution(&resolution);
        Ok(Self {
            named_data: std::sync::OnceLock::new(),
            raw,
            resolution,
            text_namespace,
            release,
            names: Default::default(),
            registrations: std::sync::OnceLock::new(),
        })
    }

    pub(crate) fn source_text_namespace(&self) -> Option<&text::TextNamespace> {
        self.text_namespace.as_ref()
    }

    pub fn release(&self) -> release::Release {
        self.release
    }

    pub fn raw(&self) -> &RawPe<'_> {
        &self.raw
    }
    pub fn resolution(&self) -> &Resolution {
        &self.resolution
    }

    pub fn registration_data(&self) -> Result<&registrations::Registrations, ResolveError> {
        self.registrations
            .get_or_init(|| registrations::Registrations::discover(&self.raw))
            .as_ref()
            .map_err(|error| ResolveError::Malformed(error.clone()))
    }

    pub fn view(&self) -> crate::pe::PeImage<'_> {
        crate::pe::PeImage::resolved(self)
    }

    pub fn game_data(&self) -> Result<&crate::game_data::GameDataStore, String> {
        self.named_data
            .get_or_init(|| game_data::extract(&self.view(), notice::Report::current()))
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl Resolver for ExecutableData {
    fn span(&self, key: CanonicalSpan) -> Result<ResolvedSpan<'_>, ResolveError> {
        self.resolution.span(&self.raw, key)
    }

    fn identity(
        &self,
        native: UserVa,
        role: PointerRole,
    ) -> Result<CanonicalIdentity, ResolveError> {
        self.resolution.identity(native, role)
    }

    fn registrations(&self, family: RegistrationFamily) -> Result<&[Registration], ResolveError> {
        self.registration_data()?
            .family(family)
            .map_err(|_| ResolveError::UnresolvedRegistrations(family))
    }
}

#[cfg(test)]
mod tests;
