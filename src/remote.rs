use std::io::Write;

use base64::Engine;
use crossterm::event::KeyCode;

pub const WAKE: KeyCode = KeyCode::F(12);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Document,
    Diff,
}

impl Kind {
    pub fn record(self) -> &'static str {
        match self {
            Kind::Document => "leaf/reader",
            Kind::Diff => "leaf/diff",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Document => "document",
            Kind::Diff => "diff",
        }
    }

    fn parse(name: &str) -> Option<Kind> {
        match name.trim() {
            "document" | "" => Some(Kind::Document),
            "diff" => Some(Kind::Diff),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Play,
    Stop,
    Faster,
    Slower,
    Next,
    Previous,
    Voices,
    Quit,
    Voice(String),
    Ask(String),
}

impl Command {
    pub fn parse(line: &str) -> Result<Command, String> {
        let line = line.trim();
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        match (verb, rest.is_empty()) {
            ("play", true) => Ok(Command::Play),
            ("stop", true) => Ok(Command::Stop),
            ("faster", true) => Ok(Command::Faster),
            ("slower", true) => Ok(Command::Slower),
            ("next", true) => Ok(Command::Next),
            ("previous", true) => Ok(Command::Previous),
            ("voices", true) => Ok(Command::Voices),
            ("quit", true) => Ok(Command::Quit),
            ("voice", false) if is_voice_name(rest) => Ok(Command::Voice(rest.to_owned())),
            ("ask", _) => Ok(Command::Ask(rest.to_owned())),
            _ => Err(format!(
                "Rex sent \"{line}\", which this leaf doesn't know; update it with cargo install leaf-reader --locked --git https://github.com/DeepanshuMishraa/leaf"
            )),
        }
    }
}

pub fn is_voice_name(name: &str) -> bool {
    name.len() <= 80
        && name.contains('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub const LONGEST: usize = 2000;

pub fn announcement(kind: Kind, title: &str) -> String {
    let title = encoded_text(title, 190);
    format!(
        "\x1b]7501;id={}:state=idle:app=leaf:title={title}\x1b\\",
        kind.record()
    )
}

pub(crate) fn encoded_text(text: &str, bytes: usize) -> String {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control())
        .scan(0, |used, c| {
            *used += c.len_utf8();
            (*used <= bytes).then_some(c)
        })
        .collect();
    base64::engine::general_purpose::STANDARD.encode(text)
}

pub fn withdrawal(kind: Kind) -> String {
    format!("\x1b]7501;id={}:state=clear\x1b\\", kind.record())
}

pub fn announce(kind: Kind, title: &str) -> bool {
    if !inside_rex() {
        return false;
    }
    let readers = Readers::here();
    let before = readers.open();
    readers.add(std::process::id(), kind);
    if readers.open() != before {
        reload_rex();
    }
    emit(&announcement(kind, title))
}

pub fn withdraw(kind: Kind) {
    if inside_rex() {
        emit(&withdrawal(kind));
        let readers = Readers::here();
        let before = readers.open();
        readers.remove(std::process::id());
        if readers.open() != before {
            refresh_palettes();
        }
    }
}

pub struct Readers {
    dir: std::path::PathBuf,
}

impl Readers {
    pub fn here() -> Readers {
        Readers {
            dir: crate::progress::default_path().with_file_name("readers"),
        }
    }

    fn add(&self, pid: u32, kind: Kind) {
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.dir.join(pid.to_string()), kind.name());
    }

    fn remove(&self, pid: u32) {
        let _ = std::fs::remove_file(self.dir.join(pid.to_string()));
    }

    pub fn open(&self) -> Vec<Kind> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut kinds = Vec::new();
        for entry in entries.flatten() {
            let pid = entry.file_name().to_string_lossy().parse::<i32>().ok();
            let kind = std::fs::read_to_string(entry.path())
                .ok()
                .and_then(|text| Kind::parse(&text));
            match (pid, kind) {
                (Some(pid), Some(kind)) if alive(pid) => kinds.push(kind),
                _ => {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        kinds.sort();
        kinds.dedup();
        kinds
    }
}

#[cfg(unix)]
pub(crate) fn alive(pid: i32) -> bool {
    pid > 0 && unsafe { libc::kill(pid, 0) } == 0
}

#[cfg(windows)]
pub(crate) fn alive(pid: i32) -> bool {
    use std::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn GetExitCodeProcess(process: *mut c_void, code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    if pid <= 0 {
        return false;
    }
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        if process.is_null() {
            return false;
        }
        let mut code = 0;
        let ok = GetExitCodeProcess(process, &mut code) != 0;
        CloseHandle(process);
        ok && code == STILL_ACTIVE
    }
}

fn reload_rex() {
    std::thread::spawn(refresh_palettes);
}

fn refresh_palettes() {
    let _ = crate::plugin::note_open(&state());
}

pub fn state() -> String {
    let open: Vec<&str> = Readers::here().open().into_iter().map(Kind::name).collect();
    let open = if open.is_empty() {
        "idle".to_owned()
    } else {
        open.join(" ")
    };
    let ui = crate::progress::Store::open(&crate::progress::default_path())
        .ok()
        .and_then(|store| store.load_ui().ok())
        .unwrap_or_default();
    let bar = if crate::browser::minimal_bar() {
        " minimal"
    } else {
        ""
    };
    let simulator = if crate::Feature::Sim.enabled()
        && crate::config::load_for(crate::Feature::Sim).is_ok_and(|config| config.simulator.enabled)
    {
        " simulator"
    } else {
        ""
    };
    let extensions = crate::extension::palette_revision();
    format!(
        "{open} {}{bar}{simulator} extensions:{extensions}",
        ui.as_str()
    )
}

fn inside_rex() -> bool {
    crate::agent::inside_rex()
}

fn emit(sequence: &str) -> bool {
    let mut out = std::io::stdout();
    out.write_all(sequence.as_bytes())
        .and_then(|_| out.flush())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_parsed_and_unknown_ones_explained() {
        assert_eq!(Command::parse("play\n"), Ok(Command::Play));
        assert_eq!(
            Command::parse("voice en-GB-RyanNeural"),
            Ok(Command::Voice("en-GB-RyanNeural".into()))
        );
        assert_eq!(
            Command::parse("ask what does this mean?"),
            Ok(Command::Ask("what does this mean?".into()))
        );
        assert_eq!(Command::parse("ask"), Ok(Command::Ask(String::new())));
        assert!(Command::parse("voice").is_err());
        assert!(Command::parse("voice ../../etc").is_err());
        assert!(Command::parse("dance").unwrap_err().ends_with(
            "cargo install leaf-reader --locked --git https://github.com/DeepanshuMishraa/leaf"
        ));
    }

    #[test]
    fn only_running_readers_count_as_open() {
        let dir = std::env::temp_dir().join(format!("leaf-readers-{}", std::process::id()));
        let readers = Readers { dir: dir.clone() };
        assert!(readers.open().is_empty());
        readers.add(std::process::id(), Kind::Diff);
        assert_eq!(readers.open(), [Kind::Diff]);
        readers.remove(std::process::id());
        readers.add(i32::MAX as u32 - 7, Kind::Document);
        assert!(readers.open().is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_record_names_the_document_within_rex_limits() {
        let long = "é".repeat(500);
        let sequence = announcement(Kind::Document, &format!("A\nbook {long}"));
        assert!(sequence.starts_with("\x1b]7501;id=leaf/reader:state=idle:app=leaf:title="));
        let title = sequence
            .split("title=")
            .nth(1)
            .and_then(|rest| rest.strip_suffix("\x1b\\"))
            .expect("title");
        assert!(title.len() <= 256, "{}", title.len());
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(title)
            .expect("base64");
        let decoded = String::from_utf8(decoded).expect("utf8");
        assert!(decoded.starts_with("Abook "));
        assert_eq!(
            withdrawal(Kind::Document),
            "\x1b]7501;id=leaf/reader:state=clear\x1b\\"
        );
        assert!(announcement(Kind::Diff, "x").contains("id=leaf/diff:"));
    }
}
