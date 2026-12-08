use std::path::PathBuf;

pub struct TrashOutcome {
    pub path: PathBuf,
    pub trashed: bool,
    pub message: Option<String>,
}

pub fn move_to_trash(paths: &[PathBuf]) -> Vec<TrashOutcome> {
    paths
        .iter()
        .map(|path| match ::trash::delete(path) {
            Ok(()) => TrashOutcome {
                path: path.clone(),
                trashed: true,
                message: None,
            },
            Err(error) => TrashOutcome {
                path: path.clone(),
                trashed: false,
                message: Some(error.to_string()),
            },
        })
        .collect()
}
