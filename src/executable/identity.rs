//! Controller identities belong to the engine's player layout. Native vtable
//! addresses and targets are input identities, never callable function pointers.

use super::{
    resolver::{ResolveError, Resolver},
    schema::{CanonicalIdentity, CanonicalVa, PointerRole, UserVa},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Controller {
    /// Common player before the Human/AI constructor installs its final role.
    Base,
    Human,
    Ai,
}

impl Controller {
    /// Preserve the existing 1.4 record bytes, including V2 save continuations.
    pub const fn vtable(self) -> u32 {
        match self {
            Self::Base => 0x525dc8,
            Self::Human => 0x525e04,
            Self::Ai => 0x525c88,
        }
    }

    pub fn from_record(bytes: &[u8]) -> Result<Self, String> {
        let marker = bytes.get(..4).ok_or("truncated controller identity")?;
        let marker = u32::from_le_bytes(marker.try_into().map_err(|_| "controller marker size")?);
        match marker {
            0x525dc8 => Ok(Self::Base),
            0x525e04 => Ok(Self::Human),
            0x525c88 => Ok(Self::Ai),
            _ => Err(format!(
                "unresolved engine controller identity {marker:08x}"
            )),
        }
    }

    /// Decode a schema-bound native vtable before it enters engine-owned data.
    /// Native identities require a unique role; unknown and conflicting roles fail.
    pub fn from_native(resolver: &impl Resolver, native: UserVa) -> Result<Self, ResolveError> {
        let mut found = None;
        for (controller, role) in [
            (Self::Base, PointerRole::Object),
            (Self::Human, PointerRole::HumanController),
            (Self::Ai, PointerRole::AiController),
        ] {
            match resolver.identity(native, role) {
                Ok(identity)
                    if identity
                        == (CanonicalIdentity {
                            address: CanonicalVa(controller.vtable()),
                            role,
                        }) =>
                {
                    if found.replace(controller).is_some() {
                        return Err(ResolveError::Malformed(
                            "conflicting controller roles".into(),
                        ));
                    }
                }
                Ok(_) => {
                    return Err(ResolveError::Malformed(
                        "invalid controller identity".into(),
                    ));
                }
                Err(ResolveError::UnresolvedIdentity(..)) => {}
                Err(error) => return Err(error),
            }
        }
        found.ok_or(ResolveError::UnresolvedIdentity(
            native,
            PointerRole::Object,
        ))
    }

    pub const fn periodic(self) -> ControllerHandler {
        match self {
            Self::Base => ControllerHandler::Abstract,
            Self::Human => ControllerHandler::HumanTick,
            Self::Ai => ControllerHandler::AiTick,
        }
    }

    pub const fn commands(self) -> ControllerHandler {
        match self {
            Self::Base => ControllerHandler::Abstract,
            Self::Human => ControllerHandler::HumanCommands,
            Self::Ai => ControllerHandler::AiCommands,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControllerHandler {
    Abstract,
    HumanTick,
    AiTick,
    HumanCommands,
    AiCommands,
}

impl ControllerHandler {
    /// Existing synchronous callback IDs, independent of supplied code addresses.
    pub const fn callback(self) -> u32 {
        match self {
            Self::Abstract => 0x50ea4f,
            Self::HumanTick => 0x48c140,
            Self::AiTick => 0x466ca0,
            Self::HumanCommands => 0x48bc70,
            Self::AiCommands => 0x469210,
        }
    }

    pub fn from_native(resolver: &impl Resolver, native: UserVa) -> Result<Self, ResolveError> {
        let identity = resolver.identity(native, PointerRole::Function)?;
        for handler in [
            Self::Abstract,
            Self::HumanTick,
            Self::AiTick,
            Self::HumanCommands,
            Self::AiCommands,
        ] {
            if identity
                == (CanonicalIdentity {
                    address: CanonicalVa(handler.callback()),
                    role: PointerRole::Function,
                })
            {
                return Ok(handler);
            }
        }
        Err(ResolveError::UnresolvedIdentity(
            native,
            PointerRole::Function,
        ))
    }
}

#[cfg(test)]
mod tests;
