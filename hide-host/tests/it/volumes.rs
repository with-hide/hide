//! A project on another drive than Windows' own (PRD S5.5 B8, B13-B18): a
//! second NTFS drive, and a Dev Drive, which Windows 11 formats as ReFS and
//! whose file ids are 128 bits. Each is a virtual disk the test makes and
//! takes away, which needs the elevated account a runner has.
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use hide_host::document::revision_of;
use hide_host::mutate::{create, move_into, rename, trash};
use hide_host::save::save;
use hide_host::{ErrorCode, Root, bytes, list};

fn powershell(script: &str) -> String {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success(), "{script}: {said} {output:?}");
    said
}

/// Sets `$key` to where the shell keeps a drive's Recycle Bin settings.
fn bin_key(letter: char) -> String {
    format!(
        "$key = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\BitBucket\\Volume\\' + [regex]::Match((Get-Volume -DriveLetter {letter}).UniqueId, '\\{{.*\\}}').Value"
    )
}

/// A new drive `letter` in the file system `system`.
struct Drive {
    letter: char,
    image: PathBuf,
    root: PathBuf,
    _folder: tempfile::TempDir,
}

impl Drive {
    fn new(system: &str, letter: char) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let image = folder.path().join("drive.vhdx");
        let steps = folder.path().join("make.txt");
        fs::write(
            &steps,
            format!(
                "create vdisk file=\"{0}\" maximum=20000 type=expandable\r\nselect vdisk file=\"{0}\"\r\nattach vdisk\r\nconvert gpt\r\ncreate partition primary\r\nassign letter={letter}\r\n",
                image.display()
            ),
        )
        .unwrap();
        let drive = Self {
            letter,
            image,
            root: PathBuf::from(format!("{letter}:\\")),
            _folder: folder,
        };
        powershell(&format!(
            "diskpart /s '{}'; Format-Volume -DriveLetter {letter} -FileSystem {system} -Force | Out-Null",
            steps.display()
        ));
        drive
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        let _ = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!(
                "{}; Remove-Item -Path $key -ErrorAction SilentlyContinue; Dismount-DiskImage -ImagePath '{}'",
                bin_key(self.letter),
                self.image.display()
            ))
            .output();
    }
}

fn inode_of(root: &Root, folder: &str, name: &str) -> u64 {
    list::list(root.dir(), Path::new(folder), root.real_path(), None)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.name == name)
        .unwrap_or_else(|| panic!("{name} is not listed in {folder:?}"))
        .inode
}

/// Restore, as the Recycle Bin's own menu does it, of the one item with this
/// name. The shell may finish it after the call, so its caller stays until
/// the bin holds the item no more.
fn restore(name: &str) {
    powershell(&format!(
        "function Held {{ (New-Object -ComObject Shell.Application).NameSpace(10).Items() | Where-Object {{ $_.Name -eq '{name}' }} }}; $found = @(Held); if ($found.Count -ne 1) {{ throw \"$($found.Count) items named {name}\" }}; $found[0].InvokeVerb('undelete'); for ($i = 0; @(Held).Count -and $i -lt 100; $i++) {{ Start-Sleep -Milliseconds 100 }}"
    ));
}

fn a_project_works_on(system: &str, letter: char) {
    let drive = Drive::new(system, letter);
    let checkout = drive.root.join("dev").join("project");
    fs::create_dir_all(checkout.join("src")).unwrap();
    fs::create_dir(checkout.join("docs")).unwrap();
    fs::write(checkout.join("src").join("a.txt"), "old").unwrap();
    fs::write(checkout.join("docs").join("b.txt"), "b").unwrap();
    let root = Root::open(&checkout).unwrap();
    Root::open_pinned(&checkout, root.identity()).unwrap();
    let dir = root.dir();

    let read = bytes::read(dir, Path::new("src/a.txt"), 0, 16).unwrap();
    assert_eq!(read.bytes().unwrap(), b"old");
    save(dir, Path::new("src/a.txt"), b"new", &revision_of(b"old")).unwrap();
    assert_eq!(
        fs::read_to_string(checkout.join("src").join("a.txt")).unwrap(),
        "new"
    );

    create(dir, Path::new("src"), "made.txt", false).unwrap();
    rename(dir, Path::new("src/made.txt"), "named.txt").unwrap();
    move_into(dir, Path::new("src/named.txt"), Path::new("docs")).unwrap();
    assert!(checkout.join("docs").join("named.txt").is_file());

    // Two files are two items wherever they are, and one that replaced the
    // confirmed one stays.
    let confirmed = inode_of(&root, "src", "a.txt");
    assert_ne!(confirmed, inode_of(&root, "docs", "b.txt"));
    let refused = trash(&root, Path::new("docs/b.txt"), Some(confirmed)).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Conflict);
    assert!(checkout.join("docs").join("b.txt").is_file());

    // No extension: the Recycle Bin shows a name without the one it knows.
    let (file, folder) = (
        format!("hide-volume-file-{system}"),
        format!("hide-volume-folder-{system}"),
    );
    rename(dir, Path::new("src/a.txt"), &file).unwrap();
    rename(dir, Path::new("docs"), &folder).unwrap();
    for (inside, name) in [("src", &file), ("", &folder)] {
        let relative = Path::new(inside).join(name);
        let confirmed = inode_of(&root, inside, name);
        trash(&root, &relative, Some(confirmed)).unwrap();
        assert!(!checkout.join(&relative).exists(), "{name} is still there");
        restore(name);
    }
    assert_eq!(
        fs::read_to_string(checkout.join("src").join(&file)).unwrap(),
        "new"
    );
    assert_eq!(
        fs::read_to_string(checkout.join(&folder).join("b.txt")).unwrap(),
        "b"
    );
}

#[test]
fn a_project_on_a_dev_drive_opens_saves_moves_and_comes_back_from_the_recycle_bin() {
    a_project_works_on("ReFS", 'R');
}

#[test]
fn a_project_on_a_second_drive_opens_saves_moves_and_comes_back_from_the_recycle_bin() {
    a_project_works_on("NTFS", 'S');
}

/// The shell deletes a file its Recycle Bin is too small for and reports
/// success, so nothing but the file itself can say what became of it.
#[test]
fn an_item_larger_than_the_recycle_bin_holds_stays() {
    let drive = Drive::new("NTFS", 'N');
    // One megabyte, as the Recycle Bin's own properties set it for a drive.
    powershell(&format!(
        "{}; New-Item -Path $key -Force | Out-Null; New-ItemProperty -Path $key -Name MaxCapacity -Value 1 -PropertyType DWord | Out-Null; New-ItemProperty -Path $key -Name NukeOnDelete -Value 0 -PropertyType DWord | Out-Null",
        bin_key('N')
    ));
    let checkout = drive.root.join("project");
    fs::create_dir_all(checkout.join("folder")).unwrap();
    let large = vec![7_u8; 3 << 20];
    fs::write(checkout.join("large.bin"), &large).unwrap();
    fs::write(checkout.join("folder").join("large.bin"), &large).unwrap();
    fs::write(checkout.join("small.txt"), "small").unwrap();
    let mut read_only = fs::metadata(checkout.join("small.txt"))
        .unwrap()
        .permissions();
    read_only.set_readonly(true);
    fs::set_permissions(checkout.join("small.txt"), read_only).unwrap();
    let root = Root::open(&checkout).unwrap();

    for name in ["large.bin", "folder"] {
        let confirmed = inode_of(&root, "", name);
        let refused = trash(&root, Path::new(name), Some(confirmed)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::Unsupported, "{refused:?}");
        assert_eq!(inode_of(&root, "", name), confirmed);
    }
    assert_eq!(fs::read(checkout.join("large.bin")).unwrap(), large);
    assert_eq!(
        fs::read(checkout.join("folder").join("large.bin")).unwrap(),
        large
    );

    // One it does hold goes, and no second name stays beside it.
    trash(&root, Path::new("small.txt"), None).unwrap();
    let mut left: Vec<_> = fs::read_dir(&checkout)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["folder", "large.bin"]);
}
