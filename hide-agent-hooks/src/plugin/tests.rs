//! Each script file's states, its bytes and its writes, and each plugin's as
//! the set of its files (PRD pi-omp-extension B1, B12, B13), and the plugin
//! builds before 1.3.0 wrote for OpenCode, retired or replaced. Every test
//! builds its own `HOME`; the operator's real agent folders are never a
//! target.

use std::fs;
use std::path::PathBuf;

use super::*;

const PLUGINS: [&Plugin; 4] = [
    &crate::pi_extension::PI_PLUGIN,
    &crate::pi_extension::OMP_PLUGIN,
    &crate::hermes_plugin::PLUGIN,
    &crate::opencode_plugin::PLUGIN,
];

/// Settings an agent wrote, with the operator's own lines in them.
const SETTINGS: &str =
    "# mine\nplugins:\n  # why\n  enabled:\n    - theirs  # keep\n  disabled: []\nmodel: x\n";

#[test]
fn extension_routes_are_updated_without_treating_operator_edits_as_generated() {
    for plugin in PLUGINS {
        let fixture = Fixture::new(plugin);
        let state = fixture.home().join("daemon ' $경로");
        let target = HookTarget::new(&fixture.helper, &state).unwrap();
        plugin.install(fixture.home(), target).unwrap();
        assert_eq!(
            plugin.observe(fixture.home(), target),
            PluginObserved::Current
        );
        assert!(matches!(
            plugin.observe(fixture.home(), &fixture.helper),
            PluginObserved::Stale(_)
        ));
        let path = plugin.path(fixture.home(), None);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("--state-dir-b64"));
        fs::write(path, format!("{text}\n// operator edit\n")).unwrap();
        assert_eq!(
            plugin.observe(fixture.home(), target),
            PluginObserved::Edited
        );
    }
}

fn files() -> impl Iterator<Item = &'static PluginFile> {
    PLUGINS.into_iter().flat_map(|plugin| plugin.files)
}

struct Fixture {
    plugin: &'static Plugin,
    home: tempfile::TempDir,
    helper: PathBuf,
}

impl Fixture {
    /// A home where the agent has made its own folder, and a helper.
    fn new(plugin: &'static Plugin) -> Self {
        let fixture = Self::without_agent(plugin);
        fs::create_dir_all(plugin.config_directory(fixture.home())).unwrap();
        if let Some(settings) = fixture.settings() {
            fs::write(settings, SETTINGS).unwrap();
        }
        fixture
    }

    /// The settings file the plugin is turned on in, for an agent that has one.
    fn settings(&self) -> Option<PathBuf> {
        let listing = self.plugin.listing?;
        Some(self.plugin.config_directory(self.home()).join(listing.file))
    }

    fn without_agent(plugin: &'static Plugin) -> Self {
        let home = tempfile::tempdir().unwrap();
        let helper = home
            .path()
            .join("hide.app/Contents/Resources/hide-agent-hooks");
        fs::create_dir_all(helper.parent().unwrap()).unwrap();
        fs::write(&helper, b"binary").unwrap();
        Self {
            plugin,
            home,
            helper,
        }
    }

    fn home(&self) -> &Path {
        self.home.path()
    }

    fn observe(&self) -> PluginObserved {
        self.plugin.observe(self.home(), &self.helper)
    }

    fn install(&self) -> Result<bool, String> {
        self.plugin.install(self.home(), &self.helper)
    }

    fn remove(&self) -> Result<bool, String> {
        self.plugin.remove(self.home(), None)
    }

    /// The folder the agent loads scripts from.
    fn folder(&self) -> PathBuf {
        self.plugin.entry().scripts_directory(self.home())
    }

    /// The file Settings names.
    fn read(&self) -> String {
        fs::read_to_string(self.plugin.path(self.home(), None)).unwrap()
    }

    /// Whether every file of the plugin is this build's.
    fn all_current(&self) -> bool {
        self.plugin.files.iter().all(|file| {
            fs::read_to_string(file.path(self.home(), None)).ok() == Some(file.text(&self.helper))
        })
    }
}

#[test]
fn each_file_is_its_template_with_the_helper_and_a_marker_that_hashes_the_rest() {
    for file in files() {
        let text = file.text(Path::new("/kit path/it's \"here\"/hide-agent-hooks"));
        let (first, body) = text.split_once('\n').unwrap();
        assert_eq!(
            first,
            format!(
                "{}{}@{} sha256={}",
                file.language.comment(),
                file.source_name,
                file.version,
                digest(body)
            )
        );
        assert!(!body.contains(HELPER_PLACEHOLDER), "{}", file.name(None));
        // A JSON string literal: quotes and the apostrophe survive as they do
        // in JavaScript and in Python.
        if let Some((before, after)) = file.helper_line() {
            let line = format!(r#"{before}"/kit path/it's \"here\"/hide-agent-hooks"{after}"#);
            assert!(body.lines().any(|own| own == line), "{line}");
            assert_eq!(
                file.helper_of(body).as_deref(),
                Some("/kit path/it's \"here\"/hide-agent-hooks")
            );
        }
        assert!(!body.contains("__HIDE_"), "{}", file.name(None));
        for (placeholder, _) in file.constants {
            assert!(!body.contains(placeholder), "{}: {placeholder}", file.agent);
        }
    }
}

#[test]
fn each_template_names_its_helper_and_its_constants_once() {
    for plugin in PLUGINS {
        assert!(
            plugin.entry().helper_line().is_some(),
            "{}: the file Settings names is the one that names the helper",
            plugin.agent()
        );
    }
    for file in files() {
        let named = usize::from(file.helper_line().is_some());
        assert_eq!(file.template.matches(HELPER_PLACEHOLDER).count(), named);
        assert_eq!(
            file.template
                .lines()
                .filter(|line| {
                    file.language
                        .helper_line()
                        .is_some_and(|(before, _)| line.starts_with(before))
                })
                .count(),
            named,
            "{}",
            file.name(None)
        );
        for (placeholder, _) in file.constants {
            assert_eq!(
                file.template.matches(placeholder).count(),
                1,
                "{placeholder}"
            );
        }
    }
}

#[test]
fn a_helper_path_that_spells_a_placeholder_keeps_it_and_the_constants_still_go_in() {
    let named =
        |file: &&PluginFile| file.language == Language::JavaScript && file.helper_line().is_some();
    for file in files().filter(named) {
        let helper = Path::new("/kit/__HIDE_AGENT__/__HIDE_VERSION__/hide-agent-hooks");
        let body = file.body(helper);
        assert_eq!(
            file.helper_of(&body).as_deref(),
            Some(helper.to_str().unwrap())
        );
        for (placeholder, value) in file.constants {
            let named = helper.to_str().unwrap().matches(placeholder).count();
            assert_eq!(
                body.matches(placeholder).count(),
                named,
                "{placeholder}: the path's own"
            );
            if named > 0 {
                assert!(body.contains(&format!("= {value};")), "{placeholder}");
            }
        }
    }
}

#[test]
fn pi_and_omp_get_one_source_that_differs_only_in_the_agents_name() {
    let pi = &crate::pi_extension::PI;
    let omp = &crate::pi_extension::OMP;
    assert_eq!(pi.template, omp.template);
    let helper = Path::new("/kit/hide-agent-hooks");
    let (pi_body, omp_body) = (pi.body(helper), omp.body(helper));
    let differing: Vec<_> = pi_body
        .lines()
        .zip(omp_body.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(
        differing,
        [(r#"const AGENT = "pi";"#, r#"const AGENT = "omp";"#)]
    );
}

#[test]
fn install_writes_beside_herdrs_file_and_leaves_it_byte_for_byte() {
    for plugin in PLUGINS {
        let fixture = Fixture::new(plugin);
        fs::create_dir_all(fixture.folder()).unwrap();
        let herdr = b"export default function () {}\n";
        fs::write(fixture.folder().join("herdr-agent-state.ts"), herdr).unwrap();
        assert_eq!(fixture.observe(), PluginObserved::Missing);

        assert_eq!(fixture.install(), Ok(true));

        assert_eq!(fixture.observe(), PluginObserved::Current);
        assert!(fixture.all_current(), "{}", plugin.agent());
        assert_eq!(
            fs::read(fixture.folder().join("herdr-agent-state.ts")).unwrap(),
            herdr
        );
        // Installing twice converges and writes nothing.
        assert_eq!(fixture.install(), Ok(false));
    }
}

#[test]
fn install_makes_the_extension_folder_but_never_the_agents() {
    for plugin in PLUGINS {
        let missing = Fixture::without_agent(plugin);
        assert_eq!(missing.observe(), PluginObserved::ConfigAbsent);
        let refused = missing.install().unwrap_err();
        assert!(refused.contains("does not exist"), "{refused}");
        assert!(!plugin.config_directory(missing.home()).exists());

        let fixture = Fixture::new(plugin);
        assert!(!fixture.folder().exists());
        assert_eq!(fixture.install(), Ok(true));
        assert_eq!(fixture.observe(), PluginObserved::Current);
    }
}

#[test]
fn an_edit_of_any_file_reads_edited_and_only_install_puts_hides_back() {
    for file in files() {
        let plugin = PLUGINS
            .into_iter()
            .find(|plugin| plugin.files.iter().any(|own| std::ptr::eq(own, file)))
            .unwrap();
        let fixture = Fixture::new(plugin);
        fixture.install().unwrap();
        let path = file.path(fixture.home(), None);
        let edited = format!(
            "{}\n// the operator's line\n",
            fs::read_to_string(&path).unwrap()
        );
        fs::write(&path, &edited).unwrap();

        assert_eq!(
            fixture.observe(),
            PluginObserved::Edited,
            "{}",
            file.name(None)
        );
        // The kit's switch-off takes no file of an edited plugin, and turns it
        // off all the same where the agent's settings load it.
        assert_eq!(fixture.remove(), Ok(plugin.listing.is_some()));
        if let Some(settings) = fixture.settings() {
            assert_eq!(fs::read_to_string(settings).unwrap(), SETTINGS);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        for own in plugin.files {
            assert!(
                own.path(fixture.home(), None).is_file(),
                "{}",
                own.name(None)
            );
        }
        // Reinstall is the kit calling install on an edited plugin.
        assert_eq!(fixture.install(), Ok(true));
        assert_eq!(fixture.observe(), PluginObserved::Current);
        assert!(fixture.all_current());
    }
}

#[test]
fn another_builds_plugin_or_a_gone_helper_reads_stale_with_the_reason() {
    for plugin in PLUGINS {
        let fixture = Fixture::new(plugin);
        let other = fixture.home().join("other/hide-agent-hooks");
        fs::create_dir_all(other.parent().unwrap()).unwrap();
        fs::write(&other, b"binary").unwrap();
        plugin.install(fixture.home(), &other).unwrap();
        match fixture.observe() {
            PluginObserved::Stale(reason) => {
                assert!(reason.contains("not this build's"), "{reason}");
                assert!(reason.contains(plugin.noun()), "{reason}");
            }
            observed => panic!("{observed:?}"),
        }

        fs::remove_file(&other).unwrap();
        match fixture.observe() {
            PluginObserved::Stale(reason) => assert!(reason.contains("which is gone"), "{reason}"),
            observed => panic!("{observed:?}"),
        }
        assert_eq!(fixture.install(), Ok(true));
        assert!(fixture.all_current());

        // An older version Hide wrote, unedited, is replaced without Reinstall.
        let entry = plugin.entry();
        let body = entry.body(&fixture.helper);
        fs::write(
            entry.path(fixture.home(), None),
            format!(
                "{}{}@0 sha256={}\n{body}",
                entry.language.comment(),
                entry.source_name,
                digest(&body)
            ),
        )
        .unwrap();
        match fixture.observe() {
            PluginObserved::Stale(reason) => assert!(reason.contains("version 0"), "{reason}"),
            observed => panic!("{observed:?}"),
        }
        assert_eq!(fixture.install(), Ok(true));
        assert_eq!(fixture.observe(), PluginObserved::Current);
    }
}

#[test]
fn a_file_hide_did_not_write_anywhere_in_a_plugin_holds_every_file_back() {
    for file in files() {
        let plugin = PLUGINS
            .into_iter()
            .find(|plugin| plugin.files.iter().any(|own| std::ptr::eq(own, file)))
            .unwrap();
        let fixture = Fixture::new(plugin);
        let path = file.path(fixture.home(), None);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let theirs = "export default function () {}\n";
        fs::write(&path, theirs).unwrap();

        assert_eq!(fixture.observe(), PluginObserved::Foreign(file.name(None)));
        assert!(fixture.install().is_err());
        assert_eq!(fixture.remove(), Ok(false));
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
        // Nothing of Hide's went in beside it.
        for own in plugin.files.iter().filter(|own| !std::ptr::eq(*own, file)) {
            assert!(
                !own.path(fixture.home(), None).exists(),
                "{}",
                own.name(None)
            );
        }
    }
}

#[test]
fn the_other_agents_file_in_an_agents_folder_reads_stale_and_is_replaced() {
    let fixture = Fixture::new(&crate::pi_extension::PI_PLUGIN);
    fs::create_dir_all(fixture.folder()).unwrap();
    // omp's file copied into Pi's folder by hand is Hide's, but not Pi's.
    fs::write(
        crate::pi_extension::PI.path(fixture.home(), None),
        crate::pi_extension::OMP.text(&fixture.helper),
    )
    .unwrap();
    assert!(matches!(fixture.observe(), PluginObserved::Stale(_)));
    assert_eq!(fixture.install(), Ok(true));
    assert!(fixture.read().contains(r#"const AGENT = "pi";"#));
}

/// An agent that loads only the plugins its settings name: Hide's name goes
/// into the list with its files and out with them, and no other byte moves.
#[test]
fn a_plugin_the_settings_turn_on_is_added_to_them_and_taken_out_with_every_other_byte_kept() {
    for plugin in PLUGINS
        .into_iter()
        .filter(|plugin| plugin.listing.is_some())
    {
        let fixture = Fixture::new(plugin);
        let settings = fixture.settings().unwrap();
        let read = || fs::read_to_string(&settings).unwrap();
        fixture.install().unwrap();
        assert_eq!(
            read(),
            SETTINGS.replace(
                "    - theirs  # keep\n",
                "    - theirs  # keep\n    - hide\n"
            )
        );
        assert_eq!(fixture.remove(), Ok(true));
        assert_eq!(read(), SETTINGS);
        assert!(!fixture.folder().join("hide").exists());

        // Settings Hide cannot edit by line: nothing goes in, and what is
        // there stays.
        let theirs = "plugins: {enabled: [theirs]}\n";
        fs::write(&settings, theirs).unwrap();
        assert!(matches!(fixture.observe(), PluginObserved::Unreadable(_)));
        assert!(fixture.install().is_err());
        assert_eq!(read(), theirs);
        assert!(!fixture.folder().join("hide").exists());

        // An agent that has written no settings yet gets none from Hide.
        fs::remove_file(&settings).unwrap();
        assert_eq!(fixture.observe(), PluginObserved::ConfigAbsent);
        assert!(fixture.install().is_err());
        assert!(!settings.exists());
    }
}

/// The operator turned the plugin off with the agent's own command, or took
/// its line out: that is theirs until Reinstall, as an edit is.
/// A name in the settings with none of Hide's files is somebody's plugin from
/// elsewhere, and a name whose files could not be written goes with them.
#[test]
fn a_name_goes_out_of_the_settings_only_with_hides_files() {
    for plugin in PLUGINS
        .into_iter()
        .filter(|plugin| plugin.listing.is_some())
    {
        let fixture = Fixture::new(plugin);
        let settings = fixture.settings().unwrap();
        let theirs = SETTINGS.replace("    - theirs", "    - hide\n    - theirs");
        fs::write(&settings, &theirs).unwrap();
        assert_eq!(fixture.remove(), Ok(false));
        assert_eq!(fs::read_to_string(&settings).unwrap(), theirs);

        fs::write(&settings, SETTINGS).unwrap();
        // A file where the agent's plugins folder goes keeps Hide's out.
        fs::write(fixture.folder(), "in the way").unwrap();
        assert!(fixture.install().is_err());
        assert_eq!(fs::read_to_string(&settings).unwrap(), SETTINGS);
    }
}

#[test]
fn a_plugin_the_operator_turned_off_in_the_settings_stays_off_until_reinstall() {
    for plugin in PLUGINS
        .into_iter()
        .filter(|plugin| plugin.listing.is_some())
    {
        for off in [
            SETTINGS.to_owned(),
            SETTINGS.replace("  disabled: []\n", "  disabled:\n    - hide\n"),
            SETTINGS.replace(
                "    - theirs  # keep\n  disabled: []\n",
                "    - hide\n    - theirs  # keep\n  disabled: [hide]\n",
            ),
        ] {
            let fixture = Fixture::new(plugin);
            let settings = fixture.settings().unwrap();
            fixture.install().unwrap();
            fs::write(&settings, &off).unwrap();
            assert_eq!(fixture.observe(), PluginObserved::Edited, "{off}");
            assert_eq!(fixture.install(), Ok(true));
            assert_eq!(fixture.observe(), PluginObserved::Current, "{off}");
        }
    }
}

#[test]
fn remove_takes_hides_unedited_files_and_nothing_else() {
    for plugin in PLUGINS {
        let fixture = Fixture::new(plugin);
        fixture.install().unwrap();
        fs::write(fixture.folder().join("herdr-agent-state.ts"), b"herdr").unwrap();

        assert_eq!(fixture.remove(), Ok(true));

        assert_eq!(fixture.observe(), PluginObserved::Missing);
        assert_eq!(
            fs::read(fixture.folder().join("herdr-agent-state.ts")).unwrap(),
            b"herdr"
        );
        assert_eq!(fs::read_dir(fixture.folder()).unwrap().count(), 1);
        assert_eq!(fixture.remove(), Ok(false));
    }
}

/// The desktop app's plugin and a device helper's sit side by side under
/// their own names, each judged, written and taken out alone; the device
/// helper's first pass takes out what its earlier build wrote under the
/// app's names (docs/agent-hooks.md, More than one Hide on an account).
#[test]
fn each_installation_keeps_its_own_plugin_files() {
    for plugin in PLUGINS {
        let fixture = Fixture::new(plugin);
        let device_helper = fixture.home().join("helper-root/current/hide-agent-hooks");
        fs::create_dir_all(device_helper.parent().unwrap()).unwrap();
        fs::write(&device_helper, b"binary").unwrap();
        let state = fixture.home().join("state");
        let device = "root:/helper-root";
        let app = HookTarget::new(&fixture.helper, &state)
            .unwrap()
            .of_install(crate::route::APP_INSTALL)
            .unwrap();
        let device_target = HookTarget::new(&device_helper, &state)
            .unwrap()
            .of_install(device)
            .unwrap();
        // What an earlier build of the device helper wrote, under the app's
        // names and naming no installation.
        let earlier = HookTarget::new(&device_helper, &state).unwrap();
        plugin.install(fixture.home(), earlier).unwrap();

        assert!(plugin.install(fixture.home(), device_target).unwrap());
        assert_ne!(
            plugin.path(fixture.home(), Some(device)),
            plugin.path(fixture.home(), None)
        );
        assert_eq!(
            plugin.observe(fixture.home(), device_target),
            PluginObserved::Current,
            "{}",
            plugin.agent()
        );
        assert_eq!(
            plugin.observe(fixture.home(), app),
            PluginObserved::Missing,
            "the earlier device build's files went: {}",
            plugin.agent()
        );

        plugin.install(fixture.home(), app).unwrap();
        assert_eq!(plugin.observe(fixture.home(), app), PluginObserved::Current);
        assert_eq!(
            plugin.observe(fixture.home(), device_target),
            PluginObserved::Current
        );
        assert!(plugin.remove(fixture.home(), Some(device)).unwrap());
        assert_eq!(
            plugin.observe(fixture.home(), device_target),
            PluginObserved::Missing
        );
        assert_eq!(plugin.observe(fixture.home(), app), PluginObserved::Current);
    }
}

/// A file as a build before 1.3.0 wrote it for OpenCode: Hide's marker over
/// the hash of the rest.
fn old_opencode_file(path: &Path, source_name: &str, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        format!("// {source_name}@7 sha256={}\n{body}", digest(body)),
    )
    .unwrap();
}

/// OpenCode's plugin folder as an earlier build of the app left it, beside
/// a plugin of the operator's and OpenCode's own configuration.
fn opencode_as_an_earlier_build_left_it(folder: &Path) {
    old_opencode_file(
        &folder.join("hide.js"),
        "hide-opencode-plugin",
        "export const v1 = 1;\n",
    );
    old_opencode_file(
        &folder.join("hide-opencode/server.js"),
        "hide-opencode-server",
        "export const server = 1;\n",
    );
    old_opencode_file(
        &folder.join("hide-opencode/tui.js"),
        "hide-opencode-tui",
        "export const tui = 1;\n",
    );
    fs::write(folder.join("mine.js"), "export default {};\n").unwrap();
    fs::write(
        folder.parent().unwrap().join("opencode.json"),
        r#"{"model":"mine"}"#,
    )
    .unwrap();
}

/// Today's plugin for OpenCode goes in where a build before 1.3.0 left its
/// own, and one of the two is there after every pass: beside the old one it
/// reads as one to be replaced, a pass and a Reinstall put it in that one's
/// place, and a switch-off takes both.
#[test]
fn todays_opencode_plugin_takes_the_place_of_an_earlier_builds() {
    let left = |fixture: &Fixture| {
        let mut left = Vec::new();
        let mut folders = vec![fixture.folder()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let name = path.strip_prefix(fixture.folder()).unwrap();
                    left.push(name.to_str().unwrap().replace('\\', "/"));
                }
            }
        }
        left.sort();
        left
    };
    let ours = ["hide/server.js", "hide/tui.js", "mine.js"];
    let old_one = [
        "hide-opencode/server.js",
        "hide-opencode/tui.js",
        "hide.js",
        "mine.js",
    ];
    let edit = |fixture: &Fixture| {
        let old = fixture.folder().join("hide-opencode/server.js");
        let text = fs::read_to_string(&old).unwrap();
        fs::write(old, format!("{text}// the operator's line\n")).unwrap();
    };
    for edited in [false, true] {
        let fixture = Fixture::new(&crate::opencode_plugin::PLUGIN);
        opencode_as_an_earlier_build_left_it(&fixture.folder());
        if edited {
            edit(&fixture);
            assert_eq!(fixture.observe(), PluginObserved::Edited);
        } else {
            match fixture.observe() {
                PluginObserved::Stale(reason) => {
                    assert!(reason.contains("an earlier Hide wrote"), "{reason}");
                }
                observed => panic!("{observed:?}"),
            }
        }
        assert_eq!(fixture.install(), Ok(true));
        assert_eq!(fixture.observe(), PluginObserved::Current);
        assert_eq!(left(&fixture), ours, "edited: {edited}");
        assert_eq!(fixture.install(), Ok(false));
    }
    // A switch-off before any pass takes the old one out, but not an edit.
    let fixture = Fixture::new(&crate::opencode_plugin::PLUGIN);
    opencode_as_an_earlier_build_left_it(&fixture.folder());
    edit(&fixture);
    assert_eq!(fixture.remove(), Ok(false));
    assert_eq!(left(&fixture), old_one);
    let fixture = Fixture::new(&crate::opencode_plugin::PLUGIN);
    opencode_as_an_earlier_build_left_it(&fixture.folder());
    assert_eq!(fixture.remove(), Ok(true));
    assert_eq!(left(&fixture), ["mine.js"]);
    // A file of that name Hide did not write is nobody's plugin of Hide's.
    let fixture = Fixture::new(&crate::opencode_plugin::PLUGIN);
    fs::create_dir_all(fixture.folder()).unwrap();
    fs::write(fixture.folder().join("hide.js"), "export default {};\n").unwrap();
    assert_eq!(fixture.install(), Ok(true));
    assert_eq!(left(&fixture), ["hide.js", "hide/server.js", "hide/tui.js"]);
}

/// The retirement takes out exactly Hide's three unedited files and the
/// folder of Hide's they leave empty; the operator's plugin and OpenCode's
/// configuration stay byte for byte, and a second pass changes nothing.
#[test]
fn the_retired_opencode_plugin_goes_and_nothing_of_the_operators_does() {
    let home = tempfile::tempdir().unwrap();
    let folder = RETIRED_OPENCODE.default_folder(home.path());
    assert_eq!(folder, home.path().join(".config/opencode/plugins"));
    opencode_as_an_earlier_build_left_it(&folder);

    assert_eq!(RETIRED_OPENCODE.remove(&folder, None), Ok(true));

    let mut left: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["mine.js"]);
    assert_eq!(
        fs::read_to_string(folder.join("mine.js")).unwrap(),
        "export default {};\n"
    );
    assert_eq!(
        fs::read_to_string(home.path().join(".config/opencode/opencode.json")).unwrap(),
        r#"{"model":"mine"}"#
    );
    assert_eq!(RETIRED_OPENCODE.remove(&folder, None), Ok(false));
    // A machine OpenCode never ran on has nothing to take out.
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        RETIRED_OPENCODE.remove(&RETIRED_OPENCODE.default_folder(empty.path()), None),
        Ok(false)
    );
}

/// An edit makes the plugin the operator's, so every file of it stays; a
/// `hide.js` without Hide's marker is someone else's and stays too.
#[test]
fn an_edited_or_foreign_opencode_file_keeps_what_the_operator_has() {
    let home = tempfile::tempdir().unwrap();
    let folder = RETIRED_OPENCODE.default_folder(home.path());
    opencode_as_an_earlier_build_left_it(&folder);
    let tui = folder.join("hide-opencode/tui.js");
    let edited = format!(
        "{}// the operator's line\n",
        fs::read_to_string(&tui).unwrap()
    );
    fs::write(&tui, &edited).unwrap();

    assert_eq!(RETIRED_OPENCODE.remove(&folder, None), Ok(false));
    assert!(folder.join("hide.js").is_file());
    assert!(folder.join("hide-opencode/server.js").is_file());
    assert_eq!(fs::read_to_string(&tui).unwrap(), edited);

    let other = tempfile::tempdir().unwrap();
    let folder = RETIRED_OPENCODE.default_folder(other.path());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("hide.js"), "export default {};\n").unwrap();
    assert_eq!(RETIRED_OPENCODE.remove(&folder, None), Ok(false));
    assert_eq!(
        fs::read_to_string(folder.join("hide.js")).unwrap(),
        "export default {};\n"
    );
}

/// Each installation takes out only the files under its own names: a device
/// helper's marked files go with its own pass, and the app's stay for the
/// app's; a profile account's folder is under the account's `config`.
#[test]
fn each_installation_retires_only_its_own_opencode_files() {
    let account = tempfile::tempdir().unwrap();
    let folder = RETIRED_OPENCODE.profile_folder(account.path());
    assert_eq!(folder, account.path().join("config/opencode/plugins"));
    let device = "root:/helper-root";
    let mark = crate::route::mark(device).expect("a device installation carries a mark");
    old_opencode_file(
        &folder.join("hide.js"),
        "hide-opencode-plugin",
        "export const app = 1;\n",
    );
    old_opencode_file(
        &folder.join(format!("hide-{mark}.js")),
        "hide-opencode-plugin",
        "export const device = 1;\n",
    );
    old_opencode_file(
        &folder.join(format!("hide-opencode-{mark}/server.js")),
        "hide-opencode-server",
        "export const server = 1;\n",
    );

    assert_eq!(RETIRED_OPENCODE.remove(&folder, Some(device)), Ok(true));
    assert!(!folder.join(format!("hide-{mark}.js")).exists());
    assert!(!folder.join(format!("hide-opencode-{mark}")).exists());
    assert!(
        folder.join("hide.js").is_file(),
        "the app's file is the app's"
    );

    assert_eq!(RETIRED_OPENCODE.remove(&folder, None), Ok(true));
    assert!(!folder.join("hide.js").exists());
}
