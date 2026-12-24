//! Files with the secrets of the server, which only its owner may read. On
//! Windows the folder of the user takes care of that.

use std::io::{self, Write};
use std::path::Path;

/// Write `content` to `path`, in a folder of the owner. A folder that is
/// already there keeps its mode, for it may be any folder of the person.
pub(crate) fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        let mut folder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.recursive(true).create(parent)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    // The mode above is only for a new file.
    tighten(path);
    file.write_all(content)
}

/// Take away what others may do with `path`, a file or folder that an older
/// version made. A server that can't do so still works.
pub(crate) fn tighten(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let changed = std::fs::metadata(path).and_then(|meta| {
            let mode = meta.permissions().mode() & 0o7777;
            if mode & 0o077 == 0 {
                return Ok(());
            }
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & !0o077))
        });
        if let Err(e) = changed {
            tracing::warn!(target: "claudette::ws", path = %path.display(), error = %e, "others may be able to read this");
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// [`tighten`] a folder if it is the server's own.
pub(crate) fn tighten_own_folder(folder: &Path, own: &Path) {
    if folder == own {
        tighten(folder);
    }
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    pub(crate) fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    pub(crate) fn set_mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn only_the_folder_of_the_server_is_tightened() {
        let dir = tempfile::tempdir().unwrap();
        set_mode(dir.path(), 0o755);
        tighten_own_folder(dir.path(), &dir.path().join("other"));
        assert_eq!(mode(dir.path()), 0o755);
        tighten_own_folder(dir.path(), dir.path());
        assert_eq!(mode(dir.path()), 0o700);
    }

    #[test]
    fn a_file_that_is_not_there_is_no_reason_to_stop() {
        tighten(Path::new("/nowhere/at/all"));
    }
}
