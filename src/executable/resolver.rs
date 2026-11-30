//! Validated, schema-bound reads. Discovery supplies candidates; it cannot bind
//! overlapping candidates or silently fall back to native address arithmetic.

use std::fmt;

use super::{raw_pe::RawPe, schema::*};

#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    Malformed(String),
    Unresolved(CanonicalSpan),
    CrossesSchema(CanonicalSpan),
    Ambiguous(CanonicalSpan),
    Unavailable(Unavailable),
    UnresolvedIdentity(UserVa, PointerRole),
    UnresolvedRegistrations(RegistrationFamily),
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(reason) => write!(f, "malformed executable mapping: {reason}"),
            Self::Unresolved(span) => write!(
                f,
                "unresolved canonical read {:08x} length {}",
                span.start.0, span.len
            ),
            Self::CrossesSchema(span) => write!(
                f,
                "canonical read {:08x} length {} crosses a schema boundary",
                span.start.0, span.len
            ),
            Self::Ambiguous(span) => write!(
                f,
                "ambiguous canonical binding {:08x} length {}",
                span.start.0, span.len
            ),
            Self::Unavailable(dependency) => {
                write!(f, "{}: {:?}", dependency.feature, dependency.state)
            }
            Self::UnresolvedIdentity(address, role) => {
                write!(f, "unresolved native {role:?} identity {:08x}", address.0)
            }
            Self::UnresolvedRegistrations(family) => {
                write!(f, "unresolved {family:?} registrations")
            }
        }
    }
}

impl std::error::Error for ResolveError {}

/// Owned output must be produced by a decoder using the user's inputs. These
/// variants distinguish normalization from derivation without embedding data.
#[derive(Debug)]
pub enum BindingSource {
    Raw(SourceSpan),
    Normalized {
        bytes: Vec<u8>,
        inputs: Vec<SourceSpan>,
    },
    Derived {
        bytes: Vec<u8>,
        method: Derivation,
        inputs: Vec<SourceSpan>,
    },
    Unavailable(Unavailable),
}

#[derive(Debug)]
pub struct Binding {
    pub schema: Schema,
    pub source: BindingSource,
}

pub struct ResolvedSpan<'a> {
    pub bytes: &'a [u8],
    /// None only for the explicit legacy identity view.
    pub schema: Option<SchemaId>,
    pub provenance: Provenance,
}

pub trait Resolver {
    fn span(&self, key: CanonicalSpan) -> Result<ResolvedSpan<'_>, ResolveError>;
    fn identity(
        &self,
        native: UserVa,
        role: PointerRole,
    ) -> Result<CanonicalIdentity, ResolveError>;
    fn registrations(&self, family: RegistrationFamily) -> Result<&[Registration], ResolveError>;
}

/// Schema metadata and private derived storage, built once and borrowed by views.
/// No known-build hash gate or automatic discovery is implemented here.
pub struct Resolution {
    bindings: Vec<Binding>,
    identities: Vec<IdentityBinding>,
}

impl Resolution {
    pub fn new(
        mut bindings: Vec<Binding>,
        identities: Vec<IdentityBinding>,
    ) -> Result<Self, ResolveError> {
        bindings.sort_by_key(|binding| binding.schema.span.start);
        for (index, binding) in bindings.iter().enumerate() {
            if !binding.schema.is_valid() {
                return Err(ResolveError::Malformed(
                    "invalid schema extent or encoding".into(),
                ));
            }
            if index > 0
                && bindings[index - 1]
                    .schema
                    .span
                    .end()
                    .is_some_and(|end| end > u64::from(binding.schema.span.start.0))
            {
                return Err(ResolveError::Ambiguous(binding.schema.span));
            }
            let len = binding.schema.span.len as usize;
            match &binding.source {
                BindingSource::Raw(source) if source.len != len => {
                    return Err(ResolveError::Malformed(
                        "raw binding length differs from schema".into(),
                    ));
                }
                BindingSource::Normalized { bytes, inputs }
                | BindingSource::Derived { bytes, inputs, .. }
                    if bytes.len() != len || inputs.is_empty() =>
                {
                    return Err(ResolveError::Malformed(
                        "owned binding needs matching bytes and source provenance".into(),
                    ));
                }
                _ => {}
            }
        }
        for (index, identity) in identities.iter().enumerate() {
            if identity.len == 0
                || identity.native.0 == 0
                || identity.canonical.0 == 0
                || u64::from(identity.native.0) + u64::from(identity.len) > 1u64 << 32
                || (CanonicalSpan {
                    start: identity.canonical,
                    len: identity.len,
                })
                .end()
                .is_none()
            {
                return Err(ResolveError::Malformed("invalid identity range".into()));
            }
            for other in &identities[..index] {
                // A role is part of an identity. Within that role the mapping
                // must be invertible in both directions, including interiors.
                if identity.role == other.role
                    && (ranges_overlap(identity.native.0, identity.len, other.native.0, other.len)
                        || ranges_overlap(
                            identity.canonical.0,
                            identity.len,
                            other.canonical.0,
                            other.len,
                        ))
                {
                    return Err(ResolveError::Malformed("ambiguous identity binding".into()));
                }
            }
        }
        Ok(Self {
            bindings,
            identities,
        })
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }
    pub fn identities(&self) -> &[IdentityBinding] {
        &self.identities
    }

    pub(crate) fn validate_sources(&self, raw: &RawPe<'_>) -> Result<(), ResolveError> {
        for binding in &self.bindings {
            let inputs = match &binding.source {
                BindingSource::Raw(source) => std::slice::from_ref(source),
                BindingSource::Normalized { inputs, .. }
                | BindingSource::Derived { inputs, .. } => inputs,
                BindingSource::Unavailable(_) => continue,
            };
            for &source in inputs {
                if source.len == 0 || !raw.contains_source(source) {
                    return Err(ResolveError::Malformed(
                        "source is not within one initialized PE section".into(),
                    ));
                }
            }
        }
        for identity in &self.identities {
            if !raw.contains_virtual(identity.native, identity.len) {
                return Err(ResolveError::Malformed(
                    "identity lies outside PE virtual storage".into(),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn span<'a>(
        &'a self,
        raw: &'a RawPe<'_>,
        key: CanonicalSpan,
    ) -> Result<ResolvedSpan<'a>, ResolveError> {
        if key.end().is_none() {
            return Err(ResolveError::Unresolved(key));
        }
        // At a shared boundary, a zero-length read belongs to the following
        // region. A read at the end of the final region is also harmless.
        let index = self
            .bindings
            .partition_point(|binding| binding.schema.span.start <= key.start);
        let Some(binding) = index
            .checked_sub(1)
            .and_then(|index| self.bindings.get(index))
        else {
            return Err(ResolveError::Unresolved(key));
        };
        let span = binding.schema.span;
        if !span.contains(key) {
            let error = if span.end().is_some_and(|end| u64::from(key.start.0) < end) {
                ResolveError::CrossesSchema(key)
            } else {
                ResolveError::Unresolved(key)
            };
            return Err(error);
        }
        let (bytes, provenance) = match &binding.source {
            BindingSource::Raw(source) => (
                raw.file_at(*source).map_err(ResolveError::Malformed)?,
                Provenance::Executable(*source),
            ),
            BindingSource::Normalized { bytes, inputs } => (
                bytes.as_slice(),
                Provenance::Normalized {
                    inputs: inputs.clone(),
                },
            ),
            BindingSource::Derived {
                bytes,
                method,
                inputs,
            } => (
                bytes.as_slice(),
                Provenance::Derived {
                    method: *method,
                    inputs: inputs.clone(),
                },
            ),
            BindingSource::Unavailable(dependency) => {
                return Err(ResolveError::Unavailable(dependency.clone()));
            }
        };
        let delta = (key.start.0 - span.start.0) as usize;
        Ok(ResolvedSpan {
            bytes: &bytes[delta..delta + key.len as usize],
            schema: Some(binding.schema.id),
            provenance,
        })
    }

    pub(crate) fn identity(
        &self,
        native: UserVa,
        role: PointerRole,
    ) -> Result<CanonicalIdentity, ResolveError> {
        if native.0 == 0 {
            return Ok(CanonicalIdentity {
                address: CanonicalVa(0),
                role,
            });
        }
        for identity in &self.identities {
            if identity.role == role
                && let Some(delta) = native.0.checked_sub(identity.native.0)
                && delta < identity.len
            {
                return Ok(CanonicalIdentity {
                    address: CanonicalVa(identity.canonical.0 + delta),
                    role,
                });
            }
        }
        Err(ResolveError::UnresolvedIdentity(native, role))
    }
}

fn ranges_overlap(start: u32, len: u32, other: u32, other_len: u32) -> bool {
    u64::from(start) < u64::from(other) + u64::from(other_len)
        && u64::from(other) < u64::from(start) + u64::from(len)
}
