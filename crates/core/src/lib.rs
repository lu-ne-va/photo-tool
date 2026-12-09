mod group;
mod hash;
mod query;
mod rename;
mod scan;
mod similar;
mod store;
mod trash;
mod walk;

pub use group::{
    file_names_match, groups_from_exact, with_lookalike_matches, with_lookalike_matches_until,
    with_name_matches, with_name_matches_progress, Group, LookalikeMatches, LookalikePhoto, Member,
    MemberKind, NameCandidate,
};
pub use hash::{group_exact, ContentHash, ExactGroup, HashError};
pub use query::{
    files_for_folder, fill_content_created, folder_tree, group_detail, groups_for_folder,
    list_folder_files, FolderFile, FolderGroupRef, FolderNode, FolderTag, GroupDetail,
    ListedFolderFile, MemberView,
};
pub use rename::{rename_member, RenameError};
pub use scan::{
    ensure_thumbnail, run_scan, MatchOptions, Progress, ScanError, ScanOutcome, ScanStage,
};
pub use similar::{
    color_percent, color_signature, decode_photo, embed_image, lookalike_joins,
    lookalike_joins_with, lookalike_score, model_runs, photo_features, structure_percent,
    ColorSignature, Embedding, LookalikeThresholds, PhotoFeatures, SimilarError, COLOR_SOFT,
    MODEL_ENV, STRUCTURE_COLOR_WAIVE, STRUCTURE_JOIN,
};
pub use store::{
    app_support_dir, delete_scan, list_saved_scans, open_store, prune_saved_scans, ScanSummary,
    Store, StoreError,
};
pub use trash::{move_to_trash, TrashOutcome};
pub use walk::{list_files, FileEntry, WalkError};
