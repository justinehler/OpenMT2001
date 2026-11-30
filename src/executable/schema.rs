//! Address and data contracts shared by executable metadata and decoders.

/// Schema format version, independent of any executable version.
pub const SCHEMA_VERSION: u16 = 1;

/// A logical key in the engine's 1.4 namespace, never a host pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CanonicalVa(pub u32);

/// An address in the supplied executable's preferred image, never executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UserVa(pub u32);

/// An offset into the supplied executable file, unrelated to its image base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileOffset(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanonicalSpan {
    pub start: CanonicalVa,
    pub len: u32,
}

impl CanonicalSpan {
    pub fn end(self) -> Option<u64> {
        let end = u64::from(self.start.0) + u64::from(self.len);
        (end <= 1u64 << 32).then_some(end)
    }

    pub fn contains(self, other: Self) -> bool {
        match (self.end(), other.end()) {
            (Some(end), Some(other_end)) => other.start >= self.start && other_end <= end,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SchemaId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarEncoding {
    U8,
    U16,
    U32,
    F32,
    F64,
}

impl ScalarEncoding {
    pub fn size(self) -> u32 {
        match self {
            Self::U8 => 1,
            Self::U16 => 2,
            Self::U32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaKind {
    Bytes,
    Scalar(ScalarEncoding),
    Table { count: u32, stride: u32 },
}

/// One compatible read region. Adjacent schemas do not permit a combined read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schema {
    pub id: SchemaId,
    pub span: CanonicalSpan,
    pub kind: SchemaKind,
}

/// Canonical 1.4 loan-gated speculative auction retry parameter (477dcf).
pub const AUCTION_RETRY_CUTOFF: Schema = Schema {
    id: SchemaId(0x2000),
    span: CanonicalSpan {
        start: CanonicalVa(0x525cc0),
        len: 4,
    },
    kind: SchemaKind::Scalar(ScalarEncoding::F32),
};

impl Schema {
    pub fn is_valid(self) -> bool {
        self.span.len != 0
            && self.span.end().is_some()
            && match self.kind {
                SchemaKind::Bytes => true,
                SchemaKind::Scalar(encoding) => self.span.len == encoding.size(),
                SchemaKind::Table { count, stride } => {
                    count != 0 && stride != 0 && count.checked_mul(stride) == Some(self.span.len)
                }
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceSpan {
    pub offset: FileOffset,
    pub len: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Derivation {
    UnsignedToF32,
    Parameter,
    Registration,
    Resource,
}

/// Metadata only; payload bytes remain private, in the user's in-memory view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Provenance {
    Executable(SourceSpan),
    Normalized {
        inputs: Vec<SourceSpan>,
    },
    Derived {
        method: Derivation,
        inputs: Vec<SourceSpan>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyState {
    Missing,
    Ambiguous,
    Malformed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unavailable {
    pub feature: String,
    pub state: DependencyState,
}

/// Roles distinguish identity queries from equal-value scalar queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PointerRole {
    Object,
    Table,
    Function,
    VmReceiver,
    Binder,
    HumanController,
    AiController,
    Resource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanonicalIdentity {
    pub address: CanonicalVa,
    pub role: PointerRole,
}

/// An affine interior range for one entity, including virtual zero-fill data.
/// Decoders must split ranges when native and canonical field layouts differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdentityBinding {
    pub native: UserVa,
    pub canonical: CanonicalVa,
    pub len: u32,
    pub role: PointerRole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegistrationFamily {
    Blocks,
    Businesses,
    Languages,
    DemandNames,
    CommodityNames,
}

/// A typed decoder product. Names come from the user's file, not a signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    pub name: Vec<u8>,
    pub ordinal: u32,
    pub receiver: CanonicalIdentity,
    pub binder: CanonicalIdentity,
}
