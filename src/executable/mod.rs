//! The boundary between the user's executable and the engine's 1.4 data keys.
//! All parsing is read-only; native code and addresses are never executed.

pub mod notice;
pub mod raw_pe;
pub mod resolver;
pub mod schema;

use raw_pe::RawPe;
use resolver::{Resolution, ResolveError, ResolvedSpan, Resolver};
use schema::*;

/// Owns the supplied file and its resolution products. An installation
/// can share this owner (e.g. via Arc) and issue cheap PeImage views. There is no
/// global cache or lifetime extension; derived bytes live exactly as long as it.
pub struct ExecutableData {
    raw: RawPe<'static>,
    resolution: Resolution,
}

impl ExecutableData {
    pub fn resolve(bytes: Vec<u8>, resolution: Resolution) -> Result<Self, ResolveError> {
        let raw = RawPe::parse_owned(bytes).map_err(ResolveError::Malformed)?;
        resolution.validate_sources(&raw)?;
        notice::Report::current().include_resolution(&resolution);
        Ok(Self { raw, resolution })
    }

    pub fn raw(&self) -> &RawPe<'_> {
        &self.raw
    }
    pub fn resolution(&self) -> &Resolution {
        &self.resolution
    }

    pub fn view(&self) -> crate::pe::PeImage<'_> {
        crate::pe::PeImage::resolved(self)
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
        // Registration decoders add typed products here, rather than pretending
        // normalized instruction bytes are payload tables.
        Err(ResolveError::UnresolvedRegistrations(family))
    }
}

#[cfg(test)]
mod tests;
