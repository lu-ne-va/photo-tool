mod hash;
mod similar;
mod store;
mod walk;

pub use hash::{group_exact, ContentHash, ExactGroup, HashError};
pub use similar::{similarity_percent, SimilarError, JOIN_PERCENT};
pub use store::{app_support_dir, open_store, Store, StoreError};
pub use walk::{list_files, FileEntry, WalkError};
