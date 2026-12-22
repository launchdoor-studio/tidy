//! Tidy's engine: storage, recurrence, scheduling and script execution.
//! The desktop app and the CLI are both thin layers over this crate.
pub mod apply;
pub mod backup;
pub mod error;
pub mod host;
pub mod legacy;
pub mod model;
pub mod occur;
pub mod recur;
pub mod runner;
pub mod store;
pub mod time;

pub use error::{Error, Result};
pub use model::*;
pub use store::Store;
