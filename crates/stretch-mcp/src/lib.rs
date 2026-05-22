pub mod federation;
pub mod upstream;
pub mod error;

pub use error::{Error, Result};
pub use federation::FederationGateway;
pub use upstream::{UpstreamServer, UpstreamTransport};
