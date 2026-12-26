//! Reading the operator's agent definition folder
//! ([`layout::agent_definitions`](crate::layout::agent_definitions)) into
//! the catalog `hide_agent_adapter::definition` checks (PRD
//! engine-bundle-3-core-owns D-17).
//!
//! The folder is read whole each time it is asked for, on the caller's
//! thread, which is never the core's lock: no watch, no cache. Only `.toml`
//! files directly in it count, in name order; the first
//! [`MAX_USER_FILES`] are read when each is at most [`MAX_FILE_BYTES`], and
//! every other is named as left out without being opened, so a full folder
//! costs at most 64 reads of 256 KiB. A file whose name is not UTF-8 is
//! named as unreadable, with the bytes it cannot spell replaced, rather than
//! passed over in silence.
//!
//! The picture an operator's file names (`logo`) is read with it, held to a
//! skill owner's picture's size and kind (`store::avatar`) and to
//! [`LOGOS_TOTAL_BYTES`] together; one it cannot use keeps its reason and
//! leaves the agent in, drawn with the neutral mark. Settings › Agents' 빼기
//! moves a file aside into [`layout::agent_definitions_removed`](crate::layout::agent_definitions_removed)
//! ([`remove`]) and its 되돌리기 moves it back ([`restore`]).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use hide_agent_adapter::definition::{
    Catalog, Definition, MAX_FILE_BYTES, MAX_USER_FILES, Source, UserFile,
};

use crate::store::avatar;

/// The most bytes the operator's agents' pictures take together, each at
/// most `store::avatar::BYTES_LIMIT`: the snapshot carries them all. A
/// picture past it, in the folder's name order, is not used.
pub const LOGOS_TOTAL_BYTES: u64 = 512 * 1024;

/// The built-in agents and the operator's files in `home`'s folder. A
/// missing folder holds no files; a folder that cannot be listed is the
/// error, which leaves the caller with the built-in agents and the reason.
pub fn read(home: &Path) -> Result<Catalog, String> {
    let mut catalog = definitions(home)?;
    catalog.logos = logos(
        &crate::layout::agent_definitions(home),
        &catalog.definitions,
    );
    (catalog.set_aside, catalog.set_aside_total) = set_aside(home);
    Ok(catalog)
}

/// [`read`] without the pictures and the files kept aside: what a node asks
/// of its own machine's folder, which draws nothing.
pub fn definitions(home: &Path) -> Result<Catalog, String> {
    Ok(Catalog::read(files(&crate::layout::agent_definitions(
        home,
    ))?))
}

/// Each operator's definition's picture, in the folder's order, so the
/// total cap leaves out the later ones.
fn logos(folder: &Path, definitions: &[Definition]) -> BTreeMap<String, Result<String, String>> {
    let mut total = 0;
    definitions
        .iter()
        .filter_map(|definition| {
            let Source::User(file) = &definition.source else {
                return None;
            };
            let written = definition.logo.as_deref()?;
            let picture = logo(folder, written, &mut total)
                .map_err(|why| format!("{file}: logo {written:?} {why}"));
            Some((definition.id.clone(), picture))
        })
        .collect()
}

/// One picture as a `data:` address, or why it is not used.
fn logo(folder: &Path, written: &str, total: &mut u64) -> Result<String, String> {
    let relative = Path::new(written);
    if written.is_empty()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err("is not a path inside the definition's folder".to_owned());
    }
    let path = folder.join(relative);
    let metadata =
        std::fs::metadata(&path).map_err(|error| format!("could not be read: {error}"))?;
    if !metadata.is_file() {
        return Err("is not a file".to_owned());
    }
    if metadata.len() > avatar::BYTES_LIMIT {
        return Err(format!(
            "is {} bytes, more than the {} a picture may hold",
            metadata.len(),
            avatar::BYTES_LIMIT
        ));
    }
    if *total + metadata.len() > LOGOS_TOTAL_BYTES {
        return Err(format!(
            "is past the {LOGOS_TOTAL_BYTES} bytes the agents' pictures take together"
        ));
    }
    let bytes = std::fs::read(&path).map_err(|error| format!("could not be read: {error}"))?;
    let address =
        avatar::data_address(&bytes).ok_or_else(|| "is not a PNG or JPEG picture".to_owned())?;
    *total += bytes.len() as u64;
    Ok(address)
}

/// A definition file's name as the folder holds it: one `.toml` name, no
/// folder.
fn file_name(file: &str) -> Result<&str, String> {
    let mut parts = Path::new(file).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    if !plain || !file.ends_with(".toml") || file.contains(['/', '\\']) {
        return Err(format!("{file:?} is not a definition file's name"));
    }
    Ok(file)
}

/// Moves the operator's definition file `file` out of the folder into
/// [`layout::agent_definitions_removed`](crate::layout::agent_definitions_removed),
/// so the next read no longer has its agent; the file is kept whole, under
/// its own name. The removed folder keeps one file of each name: a copy an
/// earlier 빼기 left there is replaced, the newest removal kept and the
/// older one dropped (engineering rule 15).
pub fn remove(home: &Path, file: &str) -> Result<(), String> {
    let file = file_name(file)?;
    let from = crate::layout::agent_definitions(home).join(file);
    if !from.is_file() {
        return Err(format!("{file} is not in the agent folder"));
    }
    let removed = crate::layout::agent_definitions_removed(home);
    std::fs::create_dir_all(&removed).map_err(|error| format!("{}: {error}", removed.display()))?;
    let to = removed.join(file);
    // A rename replaces a file already at `to` on every system (`MoveFileExW`
    // with `MOVEFILE_REPLACE_EXISTING` on Windows).
    move_file(&from, &to)?;
    // A move keeps the file's own time, and the list reads the newest 빼기
    // first by it, so it becomes the time of the move; a file that refuses
    // it stays listed by its earlier time.
    if let Err(error) = std::fs::File::options()
        .append(true)
        .open(&to)
        .and_then(|moved| moved.set_modified(std::time::SystemTime::now()))
    {
        crate::store::log(
            "agent_definitions.removed_time",
            None,
            &format!("{file}: {error}"),
        );
    }
    Ok(())
}

/// Moves the file [`remove`] kept aside as `file` back into the folder;
/// refused while the folder holds a file of that name again.
pub fn restore(home: &Path, file: &str) -> Result<(), String> {
    let file = file_name(file)?;
    let from = crate::layout::agent_definitions_removed(home).join(file);
    if !from.is_file() {
        return Err(format!("{file} is no longer kept aside"));
    }
    let to = crate::layout::agent_definitions(home).join(file);
    if to.exists() {
        return Err(format!("the agent folder holds a {file} again"));
    }
    move_file(&from, &to)
}

/// The names of the files kept aside, the newest first by when each was
/// moved there, at most [`MAX_USER_FILES`] of them, and how many there are
/// in all: the folder grows with every name 빼기 moves there, so a read
/// lists its newest part and says how much more there is (engineering rule
/// 15). A folder that cannot be read lists none.
pub fn set_aside(home: &Path) -> (Vec<String>, usize) {
    let Ok(entries) = std::fs::read_dir(crate::layout::agent_definitions_removed(home)) else {
        return (Vec::new(), 0);
    };
    let mut kept: Vec<(std::time::SystemTime, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().to_str()?.to_owned();
            let metadata = entry
                .metadata()
                .ok()
                .filter(|metadata| metadata.is_file())?;
            file.ends_with(".toml")
                .then(|| (metadata.modified().unwrap_or(std::time::UNIX_EPOCH), file))
        })
        .collect();
    let total = kept.len();
    kept.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    kept.truncate(MAX_USER_FILES);
    (kept.into_iter().map(|(_, file)| file).collect(), total)
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to)
        .map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))
}

/// The files of `home`'s folder whose text [`definitions`] reads, for a
/// caller that asks whether they moved.
pub fn files_read(home: &Path) -> Result<Vec<PathBuf>, String> {
    let folder = crate::layout::agent_definitions(home);
    Ok(names(&folder)?
        .into_iter()
        .take(MAX_USER_FILES)
        .filter(|(_, spelled)| *spelled)
        .map(|(name, _)| folder.join(name))
        .collect())
}

/// Each `.toml` file directly in `folder`, in name order, by the name it is
/// shown with, and whether that name is the file's own (UTF-8) or a lossy
/// spelling of it.
fn names(folder: &Path) -> Result<Vec<(String, bool)>, String> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{}: {error}", folder.display())),
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", folder.display()))?;
        let file_name = entry.file_name();
        let (name, spelled) = match file_name.to_str() {
            Some(name) => (name.to_owned(), true),
            None => (file_name.to_string_lossy().into_owned(), false),
        };
        if name.ends_with(".toml") && entry.path().is_file() {
            names.push((name, spelled));
        }
    }
    names.sort();
    Ok(names)
}

fn files(folder: &Path) -> Result<Vec<UserFile>, String> {
    Ok(names(folder)?
        .into_iter()
        .enumerate()
        .map(|(index, (name, spelled))| {
            if index >= MAX_USER_FILES {
                return UserFile::BeyondLimit { name };
            }
            if !spelled {
                return UserFile::Unreadable {
                    name,
                    error: "its name is not UTF-8".to_owned(),
                };
            }
            let path = folder.join(&name);
            match std::fs::metadata(&path) {
                Ok(metadata) if metadata.len() > MAX_FILE_BYTES => UserFile::TooLarge {
                    name,
                    bytes: metadata.len(),
                },
                Ok(_) => match std::fs::read_to_string(&path) {
                    Ok(text) => UserFile::Text { name, text },
                    Err(error) => UserFile::Unreadable {
                        name,
                        error: error.to_string(),
                    },
                },
                Err(error) => UserFile::Unreadable {
                    name,
                    error: error.to_string(),
                },
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_read_in_name_order_and_only_its_toml_files_count() {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::layout::agent_definitions(home.path());
        assert_eq!(
            read(home.path()).unwrap().definitions.len(),
            hide_agent_adapter::definition::builtins().len()
        );
        std::fs::create_dir_all(folder.join("sub.toml")).unwrap();
        std::fs::write(folder.join("notes.txt"), "not a definition").unwrap();
        for id in ["b", "a"] {
            std::fs::write(
                folder.join(format!("{id}.toml")),
                format!("schema = 1\nid = \"{id}\"\nname = \"{id}\"\nexecutables = [\"{id}\"]\nhooks = \"none\"\n"),
            )
            .unwrap();
        }
        std::fs::write(
            folder.join("large.toml"),
            vec![b'#'; MAX_FILE_BYTES as usize + 1],
        )
        .unwrap();
        let catalog = read(home.path()).unwrap();
        let mine: Vec<&str> = catalog
            .definitions
            .iter()
            .rev()
            .take(2)
            .map(|definition| definition.id.as_str())
            .collect();
        assert_eq!(mine, ["b", "a"]);
        assert_eq!(catalog.rejected.len(), 1);
        assert_eq!(catalog.rejected[0].file, "large.toml");
    }

    #[test]
    fn files_past_the_limit_are_named_without_being_read() {
        let folder = tempfile::tempdir().unwrap();
        for index in 0..=MAX_USER_FILES {
            std::fs::write(
                folder.path().join(format!("{index:03}.toml")),
                "unreadable on purpose",
            )
            .unwrap();
        }
        let files = files(folder.path()).unwrap();
        assert_eq!(files.len(), MAX_USER_FILES + 1);
        assert!(
            matches!(&files[MAX_USER_FILES], UserFile::BeyondLimit { name } if name == "064.toml")
        );
        assert!(matches!(&files[0], UserFile::Text { .. }));
    }

    // macOS and Windows file systems refuse a name that is not Unicode.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_whose_name_is_not_utf8_is_named_as_unreadable() {
        use std::os::unix::ffi::OsStrExt;
        let folder = tempfile::tempdir().unwrap();
        let name = std::ffi::OsStr::from_bytes(b"bad\xff.toml");
        std::fs::write(folder.path().join(name), "schema = 1").unwrap();
        let files = files(folder.path()).unwrap();
        assert!(matches!(
            files.as_slice(),
            [UserFile::Unreadable { name, error }]
                if name == "bad\u{fffd}.toml" && error == "its name is not UTF-8"
        ));
    }

    fn added(folder: &Path, id: &str, logo: Option<&str>) {
        let logo = logo.map_or(String::new(), |logo| format!("logo = {logo:?}\n"));
        std::fs::write(
            folder.join(format!("{id}.toml")),
            format!("schema = 1\nid = \"{id}\"\nname = \"{id}\"\nexecutables = [\"{id}\"]\nhooks = \"none\"\n{logo}"),
        )
        .unwrap();
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest of a picture";

    #[test]
    fn a_file_s_picture_is_read_as_a_data_address_and_one_it_cannot_use_keeps_the_agent_and_says_why()
     {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::layout::agent_definitions(home.path());
        std::fs::create_dir_all(folder.join("pictures")).unwrap();
        std::fs::write(folder.join("pictures/good.png"), PNG).unwrap();
        std::fs::write(folder.join("words.png"), b"not a picture").unwrap();
        std::fs::write(home.path().join("outside.png"), PNG).unwrap();
        std::fs::write(
            folder.join("large.png"),
            [PNG, &vec![0; avatar::BYTES_LIMIT as usize]].concat(),
        )
        .unwrap();
        added(&folder, "good", Some("pictures/good.png"));
        added(&folder, "gone", Some("gone.png"));
        added(&folder, "words", Some("words.png"));
        added(&folder, "outside", Some("../../outside.png"));
        added(&folder, "large", Some("large.png"));
        added(&folder, "plain", None);
        let catalog = read(home.path()).unwrap();
        // Every file is read, its picture or not.
        assert!(catalog.rejected.is_empty(), "{:?}", catalog.rejected);
        let logos = &catalog.logos;
        assert!(
            logos["good"]
                .as_ref()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert!(
            logos["gone"]
                .as_ref()
                .unwrap_err()
                .starts_with("gone.toml: logo \"gone.png\" could not be read")
        );
        assert!(
            logos["words"]
                .as_ref()
                .unwrap_err()
                .ends_with("is not a PNG or JPEG picture")
        );
        assert!(
            logos["outside"]
                .as_ref()
                .unwrap_err()
                .ends_with("is not a path inside the definition's folder")
        );
        assert!(
            logos["large"]
                .as_ref()
                .unwrap_err()
                .contains("more than the 65536 a picture may hold")
        );
        assert!(!logos.contains_key("plain"));
    }

    #[test]
    fn the_pictures_past_their_total_in_the_folder_s_order_are_not_used() {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::layout::agent_definitions(home.path());
        std::fs::create_dir_all(&folder).unwrap();
        let picture = [PNG, &vec![0; avatar::BYTES_LIMIT as usize - PNG.len()]].concat();
        std::fs::write(folder.join("p.png"), &picture).unwrap();
        let fit = (LOGOS_TOTAL_BYTES / avatar::BYTES_LIMIT) as usize;
        for index in 0..=fit {
            added(&folder, &format!("a{index:02}"), Some("p.png"));
        }
        let logos = read(home.path()).unwrap().logos;
        assert!((0..fit).all(|index| logos[&format!("a{index:02}")].is_ok()));
        assert!(
            logos[&format!("a{fit:02}")]
                .as_ref()
                .unwrap_err()
                .contains("together")
        );
    }

    #[test]
    fn a_removed_file_is_kept_aside_unread_once_per_name_and_comes_back() {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::layout::agent_definitions(home.path());
        std::fs::create_dir_all(&folder).unwrap();
        let ids = |home: &Path| -> Vec<String> {
            read(home)
                .unwrap()
                .definitions
                .into_iter()
                .filter(|definition| matches!(definition.source, Source::User(_)))
                .map(|definition| definition.id)
                .collect()
        };
        added(&folder, "muser", None);
        remove(home.path(), "muser.toml").unwrap();
        assert!(ids(home.path()).is_empty());
        added(&folder, "claw", None);
        remove(home.path(), "claw.toml").unwrap();
        let removed = crate::layout::agent_definitions_removed(home.path());
        // Removed a minute before the next 빼기, so the order below is the
        // removals' and never a tie of two times a coarse clock reads alike.
        std::fs::File::options()
            .append(true)
            .open(removed.join("claw.toml"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
            .unwrap();
        // A second file of a name already kept aside replaces the older copy:
        // the newest removal is the one kept.
        let newer = "schema = 1\nid = \"muser\"\nname = \"Muser again\"\nexecutables = [\"muser\"]\nhooks = \"none\"\n";
        std::fs::write(folder.join("muser.toml"), newer).unwrap();
        remove(home.path(), "muser.toml").unwrap();
        assert_eq!(
            std::fs::read_to_string(removed.join("muser.toml")).unwrap(),
            newer
        );
        // The newest removal first, ahead of a name that sorts before it, one
        // per name, and never read as a definition.
        assert_eq!(
            set_aside(home.path()),
            (vec!["muser.toml".to_owned(), "claw.toml".to_owned()], 2)
        );
        assert!(ids(home.path()).is_empty() && read(home.path()).unwrap().rejected.is_empty());
        restore(home.path(), "muser.toml").unwrap();
        assert_eq!(ids(home.path()), ["muser"]);
        assert_eq!(set_aside(home.path()), (vec!["claw.toml".to_owned()], 1));
        // The folder holds that name again, so the copy kept aside waits.
        added(&folder, "claw", None);
        assert!(
            restore(home.path(), "claw.toml")
                .unwrap_err()
                .contains("again")
        );
        assert!(remove(home.path(), "../claw.toml").is_err());
        assert!(remove(home.path(), "nothing.toml").is_err());
        assert!(restore(home.path(), "../muser.toml").is_err());
        assert!(restore(home.path(), "2/muser.toml").is_err());
    }
}
