//! One range of a regular file's bytes under an opened root, for a device
//! file's image, PDF and video viewers and its download (PRD S5.5 B8, B39).
//!
//! A range is at most `MAX_RANGE`, the size of one binary frame on the
//! daemon's socket, so a device read is as bounded as a local one. Each range
//! names the file it was read from (`FileStamp`); the daemon stops a read whose
//! file changed between ranges rather than joining two files' bytes.

use base64::Engine;
use cap_std::fs::{Dir, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::{ErrorCode, HostError, HostResult};
pub use hide_node_link::bytes::{FileStamp, Range};

/// The most one range carries: one binary frame on the daemon's socket.
pub const MAX_RANGE: u64 = 4 * 1024 * 1024;

/// Reads at most `length` bytes (and never more than `MAX_RANGE`) of the
/// regular file `relative` from `offset`. An offset past the end reads none.
pub fn read(dir: &Dir, relative: &Path, offset: u64, length: u64) -> HostResult<Range> {
    let mut file = open_regular(dir, relative)?;
    let failed =
        |error: &std::io::Error| HostError::io(error, "The selected file could not be read");
    let metadata = file.metadata().map_err(|error| failed(&error))?;
    let total = metadata.len();
    let start = offset.min(total);
    let wanted = length.min(MAX_RANGE).min(total - start);
    file.seek(SeekFrom::Start(start))
        .map_err(|error| failed(&error))?;
    let mut bytes = Vec::with_capacity(wanted as usize);
    file.by_ref()
        .take(wanted)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(&error))?;
    Ok(Range {
        total,
        offset: start,
        data: base64::engine::general_purpose::STANDARD.encode(&bytes),
        file: stamp(&file, &metadata).map_err(|error| failed(&error))?,
    })
}

/// Capability-confined, nonblocking regular-file open shared by viewers and
/// session issue templates. Special files cannot occupy a helper worker.
pub(crate) fn open_regular(dir: &Dir, relative: &Path) -> HostResult<std::fs::File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        // A FIFO must not stall the reader waiting for a writer.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    let failed =
        |error: &std::io::Error| HostError::io(error, "The selected file could not be read");
    let not_a_file = || {
        HostError::new(
            ErrorCode::NotAFile,
            "Only existing regular files can be read",
        )
    };
    let file = match dir.open_with(relative, &options) {
        Ok(file) => file.into_std(),
        // Windows opens no folder as a file and says only "access denied".
        Err(_) if dir.metadata(relative).is_ok_and(|found| found.is_dir()) => {
            return Err(not_a_file());
        }
        Err(error) => return Err(failed(&error)),
    };
    let metadata = file.metadata().map_err(|error| failed(&error))?;
    if !metadata.is_file() {
        return Err(not_a_file());
    }
    Ok(file)
}

/// Which file this is and when it last changed, so a later read can tell
/// that another file now stands at the path.
fn stamp(file: &std::fs::File, metadata: &std::fs::Metadata) -> std::io::Result<FileStamp> {
    use std::time::UNIX_EPOCH;
    let id = hide_platform::fs::identity::file_id_of(file)?;
    // The wire carries a 64-bit inode; a 128-bit file id (ReFS) is refused
    // rather than cut short.
    let inode = u64::try_from(id.index()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "this volume's file identity does not fit the wire",
        )
    })?;
    let modified_ns = match metadata.modified()?.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_nanos() as i128,
        Err(before) => -(before.duration().as_nanos() as i128),
    };
    Ok(FileStamp {
        device: id.volume(),
        inode,
        modified_ns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_bounded_and_names_its_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.bin"), b"0123456789").unwrap();
        let root = Dir::open_ambient_dir(dir.path(), cap_std::ambient_authority()).unwrap();
        let range = read(&root, Path::new("a.bin"), 3, 4).unwrap();
        assert_eq!(range.total, 10);
        assert_eq!(range.offset, 3);
        assert_eq!(range.bytes().unwrap(), b"3456");
        let past = read(&root, Path::new("a.bin"), 50, 4).unwrap();
        assert_eq!((past.offset, past.bytes().unwrap().len()), (10, 0));
        std::fs::write(dir.path().join("b.bin"), b"x").unwrap();
        std::fs::rename(dir.path().join("b.bin"), dir.path().join("a.bin")).unwrap();
        let replaced = read(&root, Path::new("a.bin"), 0, 4).unwrap();
        assert_ne!(replaced.file, range.file, "another file is another stamp");
    }

    #[test]
    fn a_folder_is_not_read_as_bytes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let root = Dir::open_ambient_dir(dir.path(), cap_std::ambient_authority()).unwrap();
        let error = read(&root, Path::new("sub"), 0, 4).unwrap_err();
        assert_eq!(error.code, ErrorCode::NotAFile);
    }
}
