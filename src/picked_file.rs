//! Reads a file that the person at this computer picked, whatever is in it.

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::path::Path;

pub const MAX_BYTES: u64 = 45 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct PickedFile {
    pub name: String,
    pub media_type: &'static str,
    pub data: Vec<u8>,
}

/// Blocks. Folders, devices and pipes are refused.
pub fn read(path: &Path) -> Result<PickedFile, String> {
    read_up_to(path, MAX_BYTES)
}

fn read_up_to(path: &Path, limit: u64) -> Result<PickedFile, String> {
    let failed = |e: io::Error| format!("Failed to read file: {e}");
    let too_large = || format!("File too large (max {} MB)", limit / (1024 * 1024));
    let check = |file: std::fs::Metadata| match () {
        () if file.is_dir() => Err("This is a folder, not a file".to_string()),
        () if !file.is_file() => Err("This is not a regular file".to_string()),
        () if file.len() > limit => Err(too_large()),
        () => Ok(()),
    };
    // Opening something else could already change it, or wait forever.
    check(std::fs::metadata(path).map_err(failed)?)?;
    let file = open(path).map_err(failed)?;
    // It may be another one by now, or still grow.
    let meta = file.metadata().map_err(failed)?;
    let len = meta.len();
    check(meta)?;
    let mut data = Vec::with_capacity(usize::try_from(len).unwrap_or_default());
    file.take(limit + 1)
        .read_to_end(&mut data)
        .map_err(failed)?;
    if data.len() as u64 > limit {
        return Err(too_large());
    }
    let name = path.file_name().and_then(|name| name.to_str());
    let ending = path.extension().and_then(|ending| ending.to_str());
    Ok(PickedFile {
        name: name.unwrap_or("attachment").to_string(),
        media_type: media_type(ending.unwrap_or_default()),
        data,
    })
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A pipe put there meanwhile would wait for a writer.
        options.custom_flags(libc::O_NONBLOCK);
    }
    options.open(path)
}

fn media_type(ending: &str) -> &'static str {
    match ending.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "avif" => "image/avif",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "md" | "markdown" => "text/markdown",
        "html" | "htm" => "text/html",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_regular_file_is_read_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        for (name, data, media_type) in [
            ("Ảnh chụp.PNG", &b"\x89PNG\0\xff"[..], "image/png"),
            ("data.bin", b"\0\x01\xfe", "application/octet-stream"),
            ("Makefile", b"all:\n", "application/octet-stream"),
            ("empty.txt", b"", "text/plain"),
        ] {
            let path = dir.path().join(name);
            std::fs::write(&path, data).unwrap();
            let expected = PickedFile {
                name: name.into(),
                media_type,
                data: data.to_vec(),
            };
            assert_eq!(read(&path), Ok(expected));
        }
    }

    #[test]
    fn the_size_has_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big");
        std::fs::write(&path, [1; 1000]).unwrap();
        assert_eq!(read_up_to(&path, 1000).unwrap().data.len(), 1000);
        assert!(read_up_to(&path, 999).unwrap_err().contains("too large"));
        // Takes no room on the disk, and is refused before it is read.
        File::create(&path).unwrap().set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(read(&path).unwrap_err(), "File too large (max 45 MB)");
    }

    #[test]
    fn folders_and_missing_files_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(dir.path()).unwrap_err().contains("folder"));
        assert!(read(&dir.path().join("none")).is_err());
        // As given: nothing is filled in.
        assert!(read(Path::new("~")).is_err());
        assert!(read(Path::new("$HOME")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn devices_and_pipes_are_refused_without_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let pipe = dir.path().join("pipe");
        let name = std::ffi::CString::new(pipe.to_str().unwrap()).unwrap();
        // SAFETY: `name` ends with a zero and lives through the call.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        for path in [pipe.as_path(), Path::new("/dev/zero")] {
            assert!(read(path).unwrap_err().contains("regular"), "{path:?}");
        }
    }
}
