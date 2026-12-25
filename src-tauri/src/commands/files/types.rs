use serde::Serialize;

pub use owlroom::workspace_files::{FileBytesContent, FileContent, FileEntry};

#[derive(Clone, Serialize)]
pub struct WorkspacePathMoveResult {
    pub old_path: String,
    pub new_path: String,
    pub is_directory: bool,
}

#[derive(Clone, Serialize)]
pub struct WorkspacePathTrashResult {
    pub old_path: String,
    pub is_directory: bool,
    pub undo_token: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct WorkspacePathCreateResult {
    pub path: String,
}

#[derive(Clone, Serialize)]
pub struct WorkspacePathRestoreResult {
    pub restored_path: String,
    pub is_directory: bool,
}
