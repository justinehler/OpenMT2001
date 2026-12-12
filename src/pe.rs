//! Game-facing executable reads at canonical 1.4 keys. This never executes code.

mod player_data;

use crate::executable::{
    ExecutableData,
    raw_pe::RawPe,
    resolver::Resolver,
    schema::{CanonicalSpan, CanonicalVa, UserVa},
};

pub struct PeImage<'a> {
    native_text_rows: Option<usize>,
    pub(crate) map_names:
        std::sync::OnceLock<Result<crate::executable::world::map_names::MapNames, String>>,
    view: View<'a>,
    retained_data: Option<&'a crate::game_data::GameDataStore>,
    named_data: std::sync::OnceLock<Result<crate::game_data::GameDataStore, String>>,
    text_namespace: std::sync::OnceLock<Option<crate::executable::text::TextNamespace>>,
    names: crate::executable::registrations::names::Names,
    registrations:
        std::sync::OnceLock<Result<crate::executable::registrations::Registrations, String>>,
}

enum View<'a> {
    /// Existing call sites and authored fixtures retain their direct 1.4 view.
    Identity {
        raw: RawPe<'a>,
        bytes: &'a [u8],
    },
    Resolved(&'a ExecutableData),
}

impl<'a> PeImage<'a> {
    /// Compatibility constructor: preferred image addresses are canonical keys.
    /// This assumes the current 1.4 layout; it does not detect or adapt a build.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        Ok(Self {
            native_text_rows: None,
            retained_data: None,
            named_data: std::sync::OnceLock::new(),
            map_names: std::sync::OnceLock::new(),

            registrations: std::sync::OnceLock::new(),
            text_namespace: std::sync::OnceLock::new(),
            names: Default::default(),
            view: View::Identity {
                raw: RawPe::parse(bytes)?,
                bytes,
            },
        })
    }

    /// Borrow validated raw/normalized/derived data from its shared owner.
    pub fn resolved(data: &'a ExecutableData) -> Self {
        Self {
            native_text_rows: None,
            retained_data: None,
            named_data: std::sync::OnceLock::new(),
            map_names: std::sync::OnceLock::new(),

            view: View::Resolved(data),
            registrations: std::sync::OnceLock::new(),
            text_namespace: std::sync::OnceLock::new(),
            names: Default::default(),
        }
    }

    /// Read within one canonical region. The returned slice borrows the user
    /// file or the resolved owner, so callers keep the existing read API.
    pub fn at(&self, address: u32, length: usize) -> Result<&'a [u8], String> {
        match &self.view {
            View::Identity { raw, bytes } => {
                let offset = raw.file_offset(UserVa(address), length)?.0;
                Ok(&bytes[offset..offset + length])
            }
            View::Resolved(data) => {
                let len = u32::try_from(length).map_err(|_| "canonical read length overflow")?;
                Ok(data
                    .span(CanonicalSpan {
                        start: CanonicalVa(address),
                        len,
                    })
                    .map_err(|error| error.to_string())?
                    .bytes)
            }
        }
    }

    /// The original release this executable is, by whole-file identity.
    pub fn release(&self) -> crate::executable::release::Release {
        match &self.view {
            View::Identity { raw, .. } => {
                crate::executable::release::Release::from_digest(&raw.sha256_hex())
            }
            View::Resolved(data) => data.release(),
        }
    }

    /// Native input for typed extractors. Ordinary game payload reads retain
    /// the canonical at() boundary; native addresses never enter dispatch.
    pub fn raw(&self) -> &RawPe<'_> {
        match &self.view {
            View::Identity { raw, .. } => raw,
            View::Resolved(data) => data.raw(),
        }
    }

    /// Cached typed products, including the native binding graph that other
    /// registration families must agree with.
    pub fn registration_data(
        &self,
    ) -> Result<&crate::executable::registrations::Registrations, String> {
        match &self.view {
            View::Identity { raw, .. } => self
                .registrations
                .get_or_init(|| crate::executable::registrations::Registrations::discover(raw))
                .as_ref()
                .map_err(Clone::clone),
            View::Resolved(data) => data.registration_data().map_err(|error| error.to_string()),
        }
    }

    pub fn registrations(
        &self,
        family: crate::executable::schema::RegistrationFamily,
    ) -> Result<&[crate::executable::schema::Registration], String> {
        self.registration_data()?.family(family)
    }

    /// Translate only a declared source text field. Engine constants and Lua
    /// callback numbers already inhabit their caller's namespace and bypass this.
    pub(crate) fn canonical_text_id(&self, native: u32) -> u32 {
        use crate::executable::text::NativeTextRow;
        match self.source_text_namespace() {
            None => native, // Compatibility views without a source bank.
            Some(namespace) => namespace
                .canonical_key(NativeTextRow(native))
                .map_or(i32::MAX as u32, |key| key.0),
        }
    }

    fn source_text_namespace(&self) -> &Option<crate::executable::text::TextNamespace> {
        use crate::executable::text::TextNamespace;
        self.text_namespace.get_or_init(|| match &self.view {
            View::Identity { raw, .. } => TextNamespace::for_raw(raw),
            View::Resolved(data) => data.source_text_namespace().cloned(),
        })
    }

    /// Pair extraction with this installation's own source bank. Known
    /// executable bindings retain precedence; otherwise the bank's validated
    /// namespace supplies the native-to-canonical relationship. This also
    /// supports structurally located catalogues in unrecognized executables.
    pub fn with_source_language(mut self, bank: &crate::packed_language::PackedLanguage) -> Self {
        self.native_text_rows = Some(bank.native_row_count());
        if self.source_text_namespace().is_none() {
            self.text_namespace = std::sync::OnceLock::from(Some(bank.source_namespace().clone()));
        }
        self
    }

    /// The selected source bank supplies the extraction bound independently
    /// of canonical key count (older banks can have inserted/deleted rows).
    pub fn with_native_text_rows(mut self, rows: usize) -> Self {
        self.native_text_rows = Some(rows);
        self
    }

    pub(crate) fn checked_text_id(&self, native: u32) -> Option<u32> {
        let source_rows = self
            .source_text_namespace()
            .as_ref()
            .map(|ns| ns.native_row_count());
        let limit = self
            .native_text_rows
            .or(source_rows)
            .unwrap_or(crate::executable::text::UI_TEXT_KEYS);
        if native > i32::MAX as u32 || native as usize >= limit {
            return None;
        }
        let key = self.canonical_text_id(native);
        (key != i32::MAX as u32).then_some(key)
    }

    /// A supplied resolver's family is authoritative, including explicit
    /// absence. Structural extraction must never retry a failed located item
    /// at the legacy native address.
    pub(crate) fn located_family(
        &self,
        start: u32,
        len: usize,
    ) -> Option<Result<&[u8], crate::game_data::Absence>> {
        match &self.view {
            View::Resolved(data)
                if data.resolution().bindings().iter().any(|b| {
                    b.schema.span.start.0 == start && b.schema.span.len as usize == len
                }) =>
            {
                use crate::{
                    executable::{resolver::ResolveError, schema::DependencyState},
                    game_data::Absence,
                };
                Some(
                    data.span(CanonicalSpan {
                        start: CanonicalVa(start),
                        len: len as u32,
                    })
                    .map(|span| span.bytes)
                    .map_err(|error| match error {
                        ResolveError::Ambiguous(_) => Absence::Ambiguous,
                        ResolveError::Unresolved(_) => Absence::Missing,
                        ResolveError::Unavailable(value) => match value.state {
                            DependencyState::Missing => Absence::Missing,
                            DependencyState::Ambiguous => Absence::Ambiguous,
                            DependencyState::Malformed => Absence::Malformed,
                        },
                        _ => Absence::Malformed,
                    }),
                )
            }
            _ => None,
        }
    }

    /// Request a named text entry through the executable data-source seam.
    pub fn text_id(
        &self,
        entry: crate::executable::text_fields::TextEntry<'_>,
    ) -> Result<u32, String> {
        crate::executable::text_fields::read(self, entry)
    }

    /// Attach source relationships supplied by a structural decoder. This is
    /// independent of the language bank selected for rendering.
    pub fn with_text_namespace(
        mut self,
        namespace: crate::executable::text::TextNamespace,
    ) -> Self {
        self.text_namespace = std::sync::OnceLock::from(Some(namespace));
        self
    }

    /// Semantic script symbols paired with native language-bank rows.
    pub fn language_bindings(
        &self,
    ) -> Result<&[crate::executable::registrations::names::LanguageBinding], String> {
        match &self.view {
            View::Identity { raw, .. } => self.names.languages(raw),
            View::Resolved(data) => data.names.languages(data.raw()),
        }
    }

    pub fn demand_names(&self) -> Result<&[Vec<u8>], String> {
        match &self.view {
            View::Identity { raw, .. } => self.names.demand(raw),
            View::Resolved(data) => data.names.demand(data.raw()),
        }
    }

    pub fn f32_at(&self, address: u32) -> Result<f32, String> {
        let bytes = self.at(address, 4)?;
        Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Transitional PE facade: migrated consumers use named products while
    /// later subsystem tasks remove the remaining address reads.
    pub fn with_game_data(
        bytes: &'a [u8],
        data: &'a crate::game_data::GameDataStore,
    ) -> Result<Self, String> {
        let mut image = Self::parse(bytes)?;
        image.retained_data = Some(data);
        Ok(image)
    }

    pub fn game_data(&self) -> Result<&crate::game_data::GameDataStore, String> {
        if let Some(data) = self.retained_data {
            return Ok(data);
        }
        if let View::Resolved(data) = &self.view {
            return data.game_data();
        }
        // Compatibility constructors used by isolated tools/tests. The live
        // Assets/SceneInputs and headless path supply a retained store instead.
        self.named_data
            .get_or_init(|| {
                crate::executable::game_data::extract(
                    self,
                    crate::executable::notice::Report::current(),
                )
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Explicit invented inputs for fixtures that test session behavior rather
    /// than extraction. Normal builds cannot construct this source substitute.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_test_game_data(
        bytes: &'a [u8],
        data: crate::game_data::GameDataStore,
    ) -> Result<Self, String> {
        let mut image = Self::parse(bytes)?;
        image.named_data = std::sync::OnceLock::from(Ok(data));
        Ok(image)
    }

    pub fn auction_retry_cutoff(&self) -> Result<f32, String> {
        Ok(self
            .game_data()?
            .get(crate::game_data::OFFER_RETRY)
            .map_err(|e| e.to_string())?
            .loan_cash_cutoff)
    }

    /// Extract once; this source-only hook cannot be reached through GameData.
    pub(crate) fn extract_auction_retry_cutoff(
        &self,
    ) -> Result<(f32, bool), crate::executable::resolver::ResolveError> {
        use crate::executable::{
            resolver::{BindingSource, ResolveError, Resolver},
            schema::*,
        };
        let derived = |binding: crate::executable::resolver::Binding| match binding.source {
            BindingSource::Derived { bytes, .. } => <[u8; 4]>::try_from(bytes)
                .map(|scalar| (f32::from_le_bytes(scalar), true))
                .map_err(|_| ResolveError::Malformed("invalid auction scalar length".into())),
            _ => Err(ResolveError::Malformed("auction scalar not derived".into())),
        };
        if let View::Identity { raw, bytes } = &self.view
            && let Some(binding) = crate::executable::known::auction_retry(raw, bytes)?
        {
            return derived(binding);
        }
        match &self.view {
            View::Resolved(data) => {
                let product = data.span(AUCTION_RETRY_CUTOFF.span)?;
                let scalar: [u8; 4] = product
                    .bytes
                    .try_into()
                    .map_err(|_| ResolveError::Malformed("invalid auction scalar length".into()))?;
                Ok((
                    f32::from_le_bytes(scalar),
                    matches!(product.provenance, Provenance::Derived { .. }),
                ))
            }
            View::Identity { raw, .. } => {
                use crate::executable::derived::{float_auction_retry, locate_disc_auction_retry};
                match float_auction_retry(raw) {
                    // No loan cash comparison at all: an unreviewed copy of
                    // the disc build supplies the parameter from its cap.
                    Err(ResolveError::Unresolved(_)) => {
                        locate_disc_auction_retry(raw).and_then(derived)
                    }
                    other => other.map(|value| (value, false)),
                }
            }
        }
    }
}
