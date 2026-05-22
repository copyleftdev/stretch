pub mod intent;
pub mod policy;
pub mod router;
pub mod registry;
pub mod error;

pub use error::{Error, Result};

/// The kernel version — named after IBM Project Stretch (IBM 7030, 1961),
/// which pioneered pipelining, byte-addressable memory, and hardware interrupts.
pub const KERNEL_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const KERNEL_NAME: &str = "stretch";
