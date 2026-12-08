mod group;
mod hash;
mod scan;
mod similar;
mod store;
mod walk;

pub use group::{assemble_groups, Group, Member, MemberKind, ScoredPhoto};
pub use hash::{group_exact, ContentHash, ExactGroup, HashError};
pub use scan::{run_scan, Progress, ScanError, ScanOutcome};
pub use similar::{similarity_percent, SimilarError, JOIN_PERCENT};
pub use store::{app_support_dir, open_store, Store, StoreError};
pub use walk::{list_files, FileEntry, WalkError};
