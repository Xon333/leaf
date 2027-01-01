use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::spinner;

const BEGIN: &str = "-- >>> leaf >>>";
const END: &str = "-- <<< leaf <<<";
const SOURCE: &str = include_str!("../lua/leaf/init.lua");

pub fn install() -> Result<String, String> {
    let bin =
        std::env::current_exe().map_err(|e| format!("could not find this leaf binary: {e}"))?;
    let config = config_path();
    let plugin_path = config
        .parent()
        .unwrap_or(Path::new("."))
        .join("plugins")
        .join("leaf")
        .join("init.lua");
    let previous = fs::read_to_string(&config).unwrap_or_default();
    let resume = Installed::read(&previous).is_none_or(|installed| installed.resume);
    let next = with_block(&previous, Some(&loader(&plugin_path, &bin, resume)));
    spinner::step("Writing the plugin into Rex's config", |_| {
        write_if_changed(&plugin_path, SOURCE)?;
        write_if_changed(&config, &next)
    })?;
    let checked = spinner::step("Checking Rex's config", |_| {
        rex(&["config", "check", &config.display().to_string()])
    });
    if let Err(error) = checked {
        let _ = fs::write(&config, previous);
        return Err(error);
    }
    let reloaded = spinner::step("Reloading Rex", |_| rex(&["config", "reload"])).is_ok();
    let palette_key = if cfg!(windows) {
        "ctrl+shift+p"
    } else {
        "cmd+shift+p"
    };
    Ok(format!(
        "Leaf is in Rex's command palette{}. Press {palette_key} and type Leaf.\nUse Leaf: Manage Extensions… to see what is installed and Leaf: Run Extension… to choose a community command. In remote sessions both use the host's installation.",
        if reloaded {
            ""
        } else {
            " (rex config reload did not run; reload Rex's config)"
        }
    ))
}

pub fn refresh() -> Result<bool, String> {
    let config = config_path();
    let Ok(content) = fs::read_to_string(&config) else {
        return Ok(false);
    };
    let Some(installed) = Installed::read(&content) else {
        return Ok(false);
    };
    let this = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| format!("could not find this leaf binary: {e}"))?;
    if fs::canonicalize(&installed.bin).ok().as_ref() != Some(&this) {
        return Ok(false);
    }
    let current = fs::read_to_string(&installed.plugin).ok();
    let version = format!("{PLUGIN}{:016x}", fnv1a(SOURCE));
    if current.as_deref() == Some(SOURCE) && content.contains(&version) {
        return Ok(false);
    }
    let next = with_open(
        &with_block(
            &content,
            Some(&loader(&installed.plugin, &installed.bin, installed.resume)),
        ),
        &installed.open,
    );
    write_if_changed(&installed.plugin, SOURCE)?;
    write_if_changed(&config, &next)?;
    if let Err(error) = rex(&["config", "check", &config.display().to_string()]) {
        let _ = fs::write(&config, &content);
        if let Some(previous) = current {
            let _ = fs::write(&installed.plugin, previous);
        }
        return Err(error);
    }
    if let Ok(bin) = crate::agent::rex_program() {
        let _ = Command::new(bin)
            .args(["config", "reload"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    Ok(true)
}

#[derive(Debug, PartialEq, Eq)]
struct Installed {
    plugin: PathBuf,
    bin: PathBuf,
    open: String,
    resume: bool,
}

impl Installed {
    fn read(content: &str) -> Option<Self> {
        let start = content.find(BEGIN)?;
        let end = start + content[start..].find(END)?;
        let block = &content[start..end];
        let quoted = |after: &str| -> Option<(PathBuf, &str)> {
            let rest = &block[block.find(after)? + after.len()..];
            let rest = rest.strip_prefix('"')?;
            let mut out = String::new();
            let mut chars = rest.char_indices();
            while let Some((i, c)) = chars.next() {
                match c {
                    '"' => return Some((PathBuf::from(out), &rest[i + 1..])),
                    '\\' => out.push(chars.next()?.1),
                    c => out.push(c),
                }
            }
            None
        };
        let (bin, options) = quoted("bin = { ")?;
        let options = options.lines().next().unwrap_or_default();
        Some(Installed {
            plugin: quoted("dofile(")?.0,
            bin,
            open: block
                .lines()
                .find_map(|line| line.strip_prefix(OPEN))
                .unwrap_or("idle")
                .trim()
                .to_owned(),
            resume: !options.contains("resume = false"),
        })
    }
}

pub fn uninstall() -> Result<String, String> {
    let config = config_path();
    let plugin_path = config
        .parent()
        .unwrap_or(Path::new("."))
        .join("plugins")
        .join("leaf")
        .join("init.lua");
    let previous = fs::read_to_string(&config).unwrap_or_default();
    let next = with_block(&previous, None);
    let changed = next != previous;
    if changed {
        write_if_changed(&config, &next)?;
        if let Err(error) = rex(&["config", "check", &config.display().to_string()]) {
            let _ = fs::write(&config, previous);
            return Err(error);
        }
        let _ = rex(&["config", "reload"]);
    }
    if plugin_path.is_file() {
        fs::remove_file(&plugin_path).map_err(|e| e.to_string())?;
    }
    if let Some(folder) = plugin_path.parent() {
        let _ = fs::remove_dir(folder);
    }
    Ok("Removed Leaf from the command palette.".into())
}

fn config_path() -> PathBuf {
    if let Some(path) = std::env::var_os("REX_CONFIG").filter(|path| !path.is_empty()) {
        return PathBuf::from(path);
    }
    #[cfg(windows)]
    if let Some(app_data) = std::env::var_os("APPDATA").filter(|path| !path.is_empty()) {
        return PathBuf::from(app_data).join("rex").join("init.lua");
    }
    if let Some(home) = std::env::var_os("XDG_CONFIG_HOME").filter(|path| !path.is_empty()) {
        return PathBuf::from(home).join("rex").join("init.lua");
    }
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home)
        .join(".config")
        .join("rex")
        .join("init.lua")
}

fn loader(plugin_path: &Path, bin: &Path, resume: bool) -> String {
    format!(
        "{BEGIN}\n-- Managed by `leaf rex install`; `leaf rex uninstall` removes it.\n{PLUGIN}{:016x}\ndofile({}).setup({{ bin = {{ {} }}{} }})\n{OPEN}idle\n{END}\n",
        fnv1a(SOURCE),
        lua_string(&plugin_path.display().to_string()),
        lua_string(&bin.display().to_string()),
        if resume { "" } else { ", resume = false" },
    )
}

pub(crate) fn fnv1a(text: &str) -> u64 {
    fnv1a_bytes(text.as_bytes())
}

pub(crate) fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    fnv1a_continue(0xcbf2_9ce4_8422_2325, bytes)
}

pub(crate) fn fnv1a_continue(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

const OPEN: &str = "-- open: ";
const PALETTE_STATE: &str = "-- leaf palette state: ";
const PLUGIN: &str = "-- plugin: ";

pub fn with_open(content: &str, open: &str) -> String {
    palette_update(content, open).unwrap_or_else(|| content.to_owned())
}

fn palette_update(content: &str, open: &str) -> Option<String> {
    let Some(start) = content.find(BEGIN) else {
        return with_palette_state(content, open);
    };
    let end = start + content[start..].find(END)?;
    let block: Vec<&str> = content[start..end]
        .lines()
        .filter(|line| !line.starts_with(OPEN))
        .collect();
    Some(format!(
        "{}{}\n{OPEN}{open}\n{}",
        &content[..start],
        block.join("\n"),
        &content[end..]
    ))
}

fn with_palette_state(content: &str, open: &str) -> Option<String> {
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        if let Some(value) = line.strip_prefix(PALETTE_STATE) {
            let start = offset + PALETTE_STATE.len();
            let end = start + value.trim_end_matches(['\r', '\n']).len();
            let mut updated = content.to_owned();
            updated.replace_range(start..end, open);
            return Some(updated);
        }
        offset += line.len();
    }
    None
}

pub fn note_open(open: &str) -> Result<(), String> {
    note_open_at(&config_path(), open, || rex(&["config", "reload"]))
}

fn note_open_at(
    config: &Path,
    open: &str,
    reload: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    update_palette(config, open, false, reload)
}

pub(crate) fn notify_install(retry: bool) -> Result<(), String> {
    update_palette(&config_path(), &crate::remote::state(), retry, || {
        rex(&["config", "reload"])
    })
}

fn update_palette(
    config: &Path,
    open: &str,
    force_reload: bool,
    reload: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let previous = match fs::read_to_string(config) {
        Ok(content) => content,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("couldn't read {}: {e}", config.display())),
    };
    let Some(next) = palette_update(&previous, open) else {
        return Ok(());
    };
    let changed = next != previous;
    if changed {
        crate::config::atomic_write(config, &next)
            .map_err(|e| format!("couldn't write {}: {e}", config.display()))?;
    }
    let pending = config.with_added_extension("leaf-reload");
    let retry = match fs::remove_dir(&pending) {
        Ok(()) => true,
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(format!("couldn't clear {}: {e}", pending.display())),
    };
    if !changed && !retry && !force_reload {
        return Ok(());
    }
    if let Err(error) = reload() {
        if let Err(e) = fs::create_dir(&pending)
            && e.kind() != ErrorKind::AlreadyExists
        {
            return Err(format!(
                "{error}. Couldn't save a retry at {}: {e}",
                pending.display()
            ));
        }
        return Err(error);
    }
    Ok(())
}

pub(crate) fn notify_extensions_changed() {
    if let Err(error) = note_open(&crate::remote::state()) {
        eprintln!(
            "leaf: the extension changes are saved, but Rex's palette didn't update ({error}). Run `rex config reload` or restart Rex."
        );
    }
}

fn lua_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn with_block(content: &str, block: Option<&str>) -> String {
    let replacement = block.unwrap_or("");
    if let Some(start) = content.find(BEGIN)
        && let Some(end_at) = content[start..].find(END)
    {
        let end = start + end_at + END.len();
        let mut after = &content[end..];
        if let Some(stripped) = after.strip_prefix('\n') {
            after = stripped;
        }
        return format!("{}{replacement}{after}", &content[..start]);
    }
    if replacement.is_empty() {
        return content.to_owned();
    }
    if content.trim().is_empty() {
        replacement.to_owned()
    } else {
        format!("{}\n\n{replacement}", content.trim_end_matches('\n'))
    }
}

fn write_if_changed(path: &Path, contents: &str) -> Result<(), String> {
    if path.is_file() && fs::read_to_string(path).ok().as_deref() == Some(contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    }
    fs::write(path, contents).map_err(|e| format!("could not write {}: {e}", path.display()))
}

fn rex(args: &[&str]) -> Result<(), String> {
    let bin = crate::agent::rex_program()?;
    let output = Command::new(bin)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("could not run rex: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if text.is_empty() {
        text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    Err(format!("rex {} failed: {text}", args.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_line_is_rewritten_inside_the_block_only() {
        let block = loader(Path::new("/p/init.lua"), Path::new("/bin/leaf"), true);
        let config = format!("rex.bind(\"cmd+b\", \"x\")\n\n{block}-- after\n");
        assert!(config.contains("-- open: idle\n-- <<< leaf <<<"));
        let open = with_open(&config, "document diff");
        assert!(open.contains("-- open: document diff\n-- <<< leaf <<<"));
        assert!(!open.contains("-- open: idle"));
        assert!(open.starts_with("rex.bind") && open.ends_with("-- after\n"));
        assert_eq!(with_open(&open, "idle"), config);
        assert_eq!(with_open("no block here\n", "diff"), "no block here\n");
    }

    #[test]
    fn the_palette_state_comment_can_opt_in_without_a_managed_block() {
        let config = "local amber = load_amber()\r\n-- leaf palette state: idle\r\namber.setup({})";
        let open = with_open(config, "document classic");
        assert_eq!(
            open,
            "local amber = load_amber()\r\n-- leaf palette state: document classic\r\namber.setup({})"
        );
        assert_eq!(with_open(&open, "document classic"), open);
        assert_eq!(with_open(&open, "idle"), config);
        assert_eq!(
            with_open("-- leaf palette state: idle", "diff"),
            "-- leaf palette state: diff"
        );
    }

    #[test]
    fn similar_text_cannot_opt_in_to_palette_updates() {
        let config = "local example = '-- leaf palette state: idle'\n-- open: idle\n";
        assert_eq!(with_open(config, "document"), config);
    }

    #[test]
    fn the_managed_block_takes_precedence_over_the_palette_state_comment() {
        let comment = "-- leaf palette state: idle\n";
        let block = loader(Path::new("/p/init.lua"), Path::new("/bin/leaf"), true);
        let config = format!("{comment}{block}");
        assert_eq!(
            with_open(&config, "diff"),
            format!("{comment}{}", with_open(&block, "diff"))
        );
    }

    #[test]
    fn missing_or_unmanaged_rex_configs_need_no_reload() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("init.lua");
        note_open_at(&config, "document", || panic!("no config")).unwrap();
        assert!(!config.exists());
        fs::write(&config, "-- no palette\n").unwrap();
        note_open_at(&config, "document", || panic!("not opted in")).unwrap();
        assert_eq!(fs::read_to_string(&config).unwrap(), "-- no palette\n");
        fs::write(&config, [0xff]).unwrap();
        assert!(note_open_at(&config, "document", || panic!("unreadable")).is_err());
    }

    #[test]
    fn the_same_state_retries_a_failed_reload_without_undoing_rex_config_edits() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("init.lua");
        let original = loader(Path::new("/p/init.lua"), Path::new("/bin/leaf"), true);
        fs::write(&config, &original).unwrap();
        let state = "idle classic extensions:abc";
        let next = with_open(&original, state);
        let edited = format!("{next}-- another edit\n");
        let result = note_open_at(&config, state, || {
            assert_eq!(fs::read_to_string(&config).unwrap(), next);
            fs::write(&config, &edited).unwrap();
            Err("Rex is offline".into())
        });
        assert_eq!(result.unwrap_err(), "Rex is offline");
        assert_eq!(fs::read_to_string(&config).unwrap(), edited);
        let mut retried = false;
        note_open_at(&config, state, || {
            retried = true;
            Ok(())
        })
        .unwrap();
        assert!(retried);
        note_open_at(&config, state, || panic!("already reloaded")).unwrap();
        assert_eq!(fs::read_to_string(&config).unwrap(), edited);
    }

    #[test]
    fn retrying_an_interrupted_install_reloads_even_if_the_palette_was_already_written() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("init.lua");
        fs::write(&config, "-- leaf palette state: reader\n").unwrap();
        let mut reloaded = false;
        update_palette(&config, "reader", true, || {
            reloaded = true;
            Ok(())
        })
        .unwrap();
        assert!(reloaded);
        note_open_at(&config, "reader", || panic!("already reloaded")).unwrap();
    }

    #[test]
    fn a_successful_reload_does_not_clear_a_newer_failed_notification() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("init.lua");
        fs::write(&config, "-- leaf palette state: idle\n").unwrap();
        note_open_at(&config, "diff", || {
            note_open_at(&config, "document", || Err("offline".into())).unwrap_err();
            Ok(())
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            "-- leaf palette state: document\n"
        );
        let result = note_open_at(&config, "document", || Err("retried".into()));
        assert_eq!(result.unwrap_err(), "retried");
    }

    #[test]
    fn the_block_changes_when_the_plugin_does() {
        let block = loader(Path::new("/p/init.lua"), Path::new("/bin/leaf"), true);
        assert!(block.contains(&format!("-- plugin: {:016x}\n", fnv1a(SOURCE))));
        assert_ne!(fnv1a("rex.action{a}"), fnv1a("rex.action{b}"));
        assert_eq!(fnv1a(""), 0xcbf2_9ce4_8422_2325);
        assert!(with_open(&block, "diff").contains("-- plugin: "));
    }

    #[test]
    fn the_installed_block_names_the_plugin_the_leaf_and_what_is_open() {
        let block = loader(
            Path::new("/p/leaf/init.lua"),
            Path::new("/bin/le\"af"),
            true,
        );
        let config = format!("x = 1\n{}", with_open(&block, "document diff"));
        assert_eq!(
            Installed::read(&config),
            Some(Installed {
                plugin: PathBuf::from("/p/leaf/init.lua"),
                bin: PathBuf::from("/bin/le\"af"),
                open: "document diff".to_owned(),
                resume: true,
            })
        );
        assert_eq!(Installed::read("no leaf here"), None);
        let installed = Installed::read(&config).unwrap();
        let next = with_open(
            &with_block(
                &config,
                Some(&loader(&installed.plugin, &installed.bin, installed.resume)),
            ),
            &installed.open,
        );
        assert_eq!(next, config);
    }

    #[test]
    fn an_update_keeps_resume_false_in_the_setup_call() {
        let block = loader(Path::new("/p/init.lua"), Path::new("/bin/leaf"), true);
        let edited = block.replace("/bin/leaf\" }", "/bin/leaf\" }, resume = false");
        assert!(edited.contains(".setup({ bin = { \"/bin/leaf\" }, resume = false })"));
        let installed = Installed::read(&edited).unwrap();
        assert!(!installed.resume);
        assert_eq!(
            loader(&installed.plugin, &installed.bin, installed.resume),
            edited
        );
        assert!(Installed::read(&block).unwrap().resume);
        let odd = loader(
            Path::new("/opt/resume = false/init.lua"),
            Path::new("/opt/resume = false/leaf"),
            true,
        );
        assert!(Installed::read(&odd).unwrap().resume);
    }

    #[test]
    fn a_block_is_appended_and_replaced_and_removed() {
        let first = with_block(
            "rex.bind(\"cmd+b\", \"client.sidebar.toggle\")\n",
            Some("BLOCK\n"),
        );
        assert!(first.contains("cmd+b"));
        assert!(first.trim_end().ends_with("BLOCK"));
        let marked = with_block("keep\n", Some(&format!("{BEGIN}\nold\n{END}\n")));
        let replaced = with_block(&marked, Some(&format!("{BEGIN}\nnew\n{END}\n")));
        assert!(replaced.contains("new"));
        assert!(!replaced.contains("old"));
        assert!(replaced.starts_with("keep"));
        let removed = with_block(&replaced, None);
        assert!(removed.starts_with("keep"));
        assert!(!removed.contains("leaf"));
    }
}
