//! Unpacks `.zip` and `.skill` files. A `.skill` file is a zip file.
//!
//! An archive is untrusted. It may try to write outside its folder, to create
//! links, or to fill the disk. Any such trick refuses the whole archive.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    pub entries: usize,
    pub bytes: u64,
}

pub(super) const LIMITS: Limits = Limits { entries: 10_000, bytes: 200 * 1024 * 1024 };

/// Unpacks `file` into the new folder `into`.
pub(super) fn unpack(file: &Path, into: &Path, limits: Limits) -> Result<()> {
    let opened = File::open(file).map_err(|error| Error::io(file, error))?;
    let size = opened.metadata().map_err(|error| Error::io(file, error))?.len();
    if size > limits.bytes {
        return Err(too_big());
    }
    let mut archive = ZipArchive::new(opened).map_err(explain)?;
    if archive.len() > limits.entries {
        return Err(Error::invalid("This archive holds too many files."));
    }

    fs::create_dir(into).map_err(|error| Error::io(into, error))?;
    let mut bytes_left = limits.bytes;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(explain)?;
        let name = entry.name().map_err(explain)?.into_owned();
        let path = safe_path(&name)?;
        if path.starts_with("__MACOSX") {
            continue; // Extra data that macOS adds.
        }
        if entry.is_symlink() {
            return Err(Error::invalid("This archive holds a link, which is not allowed."));
        }
        let target = into.join(path);
        // Some Windows programs mark folders only with a `\` at the end.
        if entry.is_dir() || name.ends_with('\\') {
            fs::create_dir_all(&target).map_err(|error| Error::io(&target, error))?;
        } else {
            let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
            bytes_left -= write_entry(&mut entry, &target, bytes_left)?;
            if executable {
                make_executable(&target)?;
            }
        }
    }
    Ok(())
}

/// Writes one file and returns its size. Counts the bytes that really come
/// out, because the size written in the archive can be a lie.
fn write_entry(entry: &mut impl Read, target: &Path, bytes_left: u64) -> Result<u64> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
    }
    // `create_new` fails if two entries have the same name.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(|error| Error::io(target, error))?;
    let written = io::copy(&mut entry.take(bytes_left + 1), &mut file)
        .map_err(|error| Error::io(target, error))?;
    if written > bytes_left {
        return Err(too_big());
    }
    Ok(written)
}

/// Turns the name in the archive into a path that stays inside the folder.
fn safe_path(name: &str) -> Result<PathBuf> {
    let name = name.replace('\\', "/");
    let has_drive = name.as_bytes().get(1) == Some(&b':');
    let mut path = PathBuf::new();
    for part in name.split('/') {
        match part {
            "" | "." if !name.starts_with('/') => {}
            "" | ".." => return Err(unsafe_name()),
            // Windows gives `:` a special meaning anywhere in a name.
            _ if has_drive || part.contains('\0') || (cfg!(windows) && part.contains(':')) => {
                return Err(unsafe_name());
            }
            // Windows drops these, so `.. ` would become `..`.
            _ if cfg!(windows) && part.ends_with(['.', ' ']) => return Err(unsafe_name()),
            _ => path.push(part),
        }
    }
    if path.as_os_str().is_empty() { Err(unsafe_name()) } else { Ok(path) }
}

fn unsafe_name() -> Error {
    Error::invalid("This archive tries to write outside its own folder. It was not opened.")
}

fn too_big() -> Error {
    Error::invalid("This archive is too large to be a skill.")
}

fn explain(error: ZipError) -> Error {
    Error::invalid(format!("This is not a zip file we can open: {error}"))
}

fn make_executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|error| Error::io(path, error))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn archive(folder: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let path = folder.join("test.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default().unix_permissions(0o755)).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn unpacks_files_and_keeps_them_executable() {
        let folder = tempfile::tempdir().unwrap();
        let zip = archive(folder.path(), &[("pdf/SKILL.md", b"hi"), ("pdf/a/run.sh", b"x")]);
        let out = folder.path().join("out");
        unpack(&zip, &out, LIMITS).unwrap();
        assert_eq!(fs::read(out.join("pdf/SKILL.md")).unwrap(), b"hi");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(out.join("pdf/a/run.sh")).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111);
        }
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        for name in
            ["../x", "a/../../x", "/etc/x", "\\x", "C:\\x", "C:x", "a\\..\\x", "..", "", "a\0b"]
        {
            assert!(safe_path(name).is_err(), "{name:?}");
        }
        assert_eq!(safe_path("a\\b/./c").unwrap(), Path::new("a/b/c"));
    }

    #[test]
    fn a_zip_slip_writes_nothing_outside() {
        let folder = tempfile::tempdir().unwrap();
        let zip = archive(folder.path(), &[("../evil.txt", b"x")]);
        assert!(unpack(&zip, &folder.path().join("out"), LIMITS).is_err());
        assert!(!folder.path().join("evil.txt").exists());
    }

    #[test]
    fn a_zip_bomb_is_stopped() {
        let folder = tempfile::tempdir().unwrap();
        let limits = Limits { entries: 2, bytes: 10_000 };
        // A million zeros pack into about one thousand bytes.
        let bomb = archive(folder.path(), &[("big", &vec![0; 1_000_000])]);
        assert!(fs::metadata(&bomb).unwrap().len() < limits.bytes);
        assert!(unpack(&bomb, &folder.path().join("one"), limits).is_err());
        // Together too large, though each file alone is fine.
        let bomb = archive(folder.path(), &[("a", &[0; 6000]), ("b", &[0; 6000])]);
        assert!(unpack(&bomb, &folder.path().join("two"), limits).is_err());
        let many = archive(folder.path(), &[("a", b""), ("b", b""), ("c", b"")]);
        assert!(unpack(&many, &folder.path().join("three"), limits).is_err());
    }

    #[test]
    fn links_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("link.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        zip.add_symlink("a", "/etc/passwd", SimpleFileOptions::default()).unwrap();
        zip.finish().unwrap();
        assert!(unpack(&path, &folder.path().join("out"), LIMITS).is_err());
    }

    #[test]
    fn other_files_are_refused_politely() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("no.zip");
        fs::write(&path, "hello").unwrap();
        let error = unpack(&path, &folder.path().join("out"), LIMITS).unwrap_err();
        assert!(error.message.contains("not a zip"));
    }
}
