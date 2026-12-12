//! Opt-in self-hostable public server directory and room-code TCP relay for OpenMT2001.
//!
//! Both services are standalone, bounded-memory Rust servers with no external
//! runtime dependencies. Public game releases do not enable or contact these
//! services by default.

pub mod directory;
pub mod protocol;
mod random;
pub mod relay;
