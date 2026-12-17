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
use std::path::{Component, Path};

pub use hide_agent_adapter::definition::SetAside;
use hide_agent_adapter::definition::{
    Catalog, Definition, MAX_FILE_BYTES, MAX_USER_FILES, Source, UserFile,
};

use crate::store::avatar;

/// The most bytes the operator's agents' pictures take together, each at
/// most `store::avatar::BYTES_LIMIT`: the snapshot carries them all. A
/// picture past it, in the folder's name order, is not used.
pub const LOGOS_TOTAL_BYTES: u64 = 512 * 1024;
/// The numbered subfolders [`remove`] keeps a file in when the removed
/// folder already holds one of its name, `2` to this.
const REMOVED_SLOTS: usize = 100;

/// The built-in agents and the operator's files in `home`'s folder. A
/// missing folder holds no files; a folder that cannot be listed is the
/// error, which leaves the caller with the built-in agents and the reason.
pub fn read(home: &Path) -> Result<Catalog, String> {
    let folder = crate::layout::agent_definitions(home);
    let mut catalog = Catalog::read(files(&folder)?);
    catalog.logos = logos(&folder, &catalog.definitions);
    (catalog.set_aside, catalog.set_aside_total) = set_aside(home);
    Ok(catalog)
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

/// The place `kept` names in the removed folder, and the file's own name:
/// `<file>` or `<n>/<file>`, `n` a number from 2.
fn kept_place(kept: &str) -> Result<(Vec<&str>, &str), String> {
    let parts: Vec<&str> = kept.split('/').collect();
    let file = match parts.as_slice() {
        [file] => *file,
        [slot, file]
            if slot
                .parse::<usize>()
                .is_ok_and(|n| (2..=REMOVED_SLOTS).contains(&n)) =>
        {
            *file
        }
        _ => return Err(format!("{kept:?} is not a place in the removed folder")),
    };
    Ok((parts, file_name(file)?))
}

/// Moves the operator's definition file `file` out of the folder into
/// [`layout::agent_definitions_removed`](crate::layout::agent_definitions_removed),
/// so the next read no longer has its agent; the file is kept whole, under
/// its own name, in the removed folder or, when that holds one of the name
/// already, in its first numbered subfolder that does not. Answers where it
/// is kept.
pub fn remove(home: &Path, file: &str) -> Result<SetAside, String> {
    let file = file_name(file)?;
    let from = crate::layout::agent_definitions(home).join(file);
    if !from.is_file() {
        return Err(format!("{file} is not in the agent folder"));
    }
    let removed = crate::layout::agent_definitions_removed(home);
    let kept = std::iter::once(file.to_owned())
        .chain((2..=REMOVED_SLOTS).map(|slot| format!("{slot}/{file}")))
        .find(|kept| !removed.join(kept).exists())
        .ok_or_else(|| {
            format!(
                "{} already keeps {REMOVED_SLOTS} files named {file}",
                removed.display()
            )
        })?;
    let to = removed.join(&kept);
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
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
            &format!("{kept}: {error}"),
        );
    }
    Ok(SetAside {
        kept,
        file: file.to_owned(),
    })
}

/// Moves a file [`remove`] kept as `kept` back into the folder under its own
/// name; refused while the folder holds a file of that name again.
pub fn restore(home: &Path, kept: &str) -> Result<SetAside, String> {
    let (parts, file) = kept_place(kept)?;
    let from = parts.iter().fold(
        crate::layout::agent_definitions_removed(home),
        |path, part| path.join(part),
    );
    if !from.is_file() {
        return Err(format!("{kept} is no longer kept aside"));
    }
    let to = crate::layout::agent_definitions(home).join(file);
    if to.exists() {
        return Err(format!("the agent folder holds a {file} again"));
    }
    move_file(&from, &to)?;
    Ok(SetAside {
        kept: kept.to_owned(),
        file: file.to_owned(),
    })
}

/// The files kept aside, the newest first by when each was moved there, at
/// most [`MAX_USER_FILES`] of them, and how many there are in all: the
/// folder grows with every 빼기, so a read lists its newest part and says
/// how much more there is (engineering rule 15). A folder that cannot be
/// read lists none.
pub fn set_aside(home: &Path) -> (Vec<SetAside>, usize) {
    let removed = crate::layout::agent_definitions_removed(home);
    let tomls = |folder: &Path, slot: Option<usize>| -> Vec<(std::time::SystemTime, SetAside)> {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let file = entry.file_name().to_str()?.to_owned();
                let metadata = entry
                    .metadata()
                    .ok()
                    .filter(|metadata| metadata.is_file())?;
                file.ends_with(".toml").then(|| {
                    let kept = slot.map_or_else(|| file.clone(), |slot| format!("{slot}/{file}"));
                    (
                        metadata.modified().unwrap_or(std::time::UNIX_EPOCH),
                        SetAside { kept, file },
                    )
                })
            })
            .collect()
    };
    let mut kept = tomls(&removed, None);
    for slot in 2..=REMOVED_SLOTS {
        let folder = removed.join(slot.to_string());
        if folder.is_dir() {
            kept.extend(tomls(&folder, Some(slot)));
        }
    }
    let total = kept.len();
    kept.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.kept.cmp(&b.1.kept)));
    kept.truncate(MAX_USER_FILES);
    (kept.into_iter().map(|(_, one)| one).collect(), total)
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to)
        .map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))
}

fn files(folder: &Path) -> Result<Vec<UserFile>, String> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{}: {error}", folder.display())),
    };
    // Each `.toml` file by the name it is shown with, and whether that name
    // is the file's own (UTF-8) or a lossy spelling of it.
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
    Ok(names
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
    fn a_removed_file_is_kept_aside_unread_and_comes_back_by_its_kept_name() {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::layout::agent_definitions(home.path());
        std::fs::create_dir_all(&folder).unwrap();
        added(&folder, "claw", None);
        let ids = |home: &Path| -> Vec<String> {
            read(home)
                .unwrap()
                .definitions
                .into_iter()
                .filter(|definition| matches!(definition.source, Source::User(_)))
                .map(|definition| definition.id)
                .collect()
        };
        let first = remove(home.path(), "claw.toml").unwrap();
        assert_eq!(
            first,
            SetAside {
                kept: "claw.toml".into(),
                file: "claw.toml".into()
            }
        );
        assert!(ids(home.path()).is_empty());
        // A second file of the same name is kept beside the first, never over
        // it, and keeps its own name.
        added(&folder, "claw", None);
        assert_eq!(
            remove(home.path(), "claw.toml").unwrap().kept,
            "2/claw.toml"
        );
        // The newest first; the numbered subfolder is never read as a
        // definition.
        let (listed, total) = set_aside(home.path());
        assert_eq!(total, 2);
        assert_eq!(
            listed
                .iter()
                .map(|one| one.kept.as_str())
                .collect::<Vec<_>>(),
            ["2/claw.toml", "claw.toml"]
        );
        assert!(ids(home.path()).is_empty() && read(home.path()).unwrap().rejected.is_empty());
        assert_eq!(
            restore(home.path(), "2/claw.toml").unwrap().file,
            "claw.toml"
        );
        assert_eq!(ids(home.path()), ["claw"]);
        assert_eq!(set_aside(home.path()).1, 1);
        // The folder holds that name again, so the other one waits.
        assert!(
            restore(home.path(), "claw.toml")
                .unwrap_err()
                .contains("again")
        );
        assert!(remove(home.path(), "../claw.toml").is_err());
        assert!(remove(home.path(), "nothing.toml").is_err());
        assert!(restore(home.path(), "../claw.toml").is_err());
        assert!(restore(home.path(), "1/claw.toml").is_err());
    }
}
