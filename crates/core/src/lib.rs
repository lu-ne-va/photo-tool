mod group;
mod hash;
mod query;
mod scan;
mod similar;
mod store;
mod trash;
mod walk;

pub use group::{assemble_groups, Group, Member, MemberKind, ScoredPhoto};
pub use hash::{group_exact, ContentHash, ExactGroup, HashError};
pub use query::{
    folder_tree, group_detail, groups_for_folder, FolderGroupRef, FolderNode, FolderTag,
    GroupDetail, MemberView,
};
pub use scan::{ensure_thumbnail, run_scan, Progress, ScanError, ScanOutcome};
pub use similar::{similarity_percent, SimilarError, JOIN_PERCENT};
pub use store::{app_support_dir, open_store, Store, StoreError};
pub use trash::{move_to_trash, TrashOutcome};
pub use walk::{list_files, FileEntry, WalkError};
