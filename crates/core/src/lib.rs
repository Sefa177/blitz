#![forbid(unsafe_code)]

mod db;
mod dupes;
mod index;
mod ops;
mod search;
mod stats;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use db::{default_db_path, Db};
pub use dupes::{duplicates, DupeGroup};
pub use index::{index_tree, IndexReport};
pub use ops::{execute, plan_delete, plan_rename, Op, Plan};
pub use search::{search, Hit};
pub use stats::{stats, Stats};
