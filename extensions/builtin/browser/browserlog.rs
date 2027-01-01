use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const VARIABLE: &str = "LEAF_BROWSER_LOG";

#[derive(Clone, Default)]
pub struct BrowserLog {
    inner: Option<Arc<Inner>>,
}

struct Inner {
    path: PathBuf,
    file: Mutex<File>,
    started: Instant,
}

impl BrowserLog {
    pub fn from_env() -> Self {
        Self::from_variable(VARIABLE)
    }

    pub fn from_variable(variable: &str) -> Self {
        let Some(path) = std::env::var_os(variable).filter(|path| !path.is_empty()) else {
            return Self::default();
        };
        let path = PathBuf::from(path);
        match Self::open(path.clone()) {
            Ok(log) => log,
            Err(error) => {
                eprintln!(
                    "leaf: couldn't open the pane log {} ({error}). Set {variable} to a file you can write.",
                    path.display()
                );
                Self::default()
            }
        }
    }

    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let log = Self {
            inner: Some(Arc::new(Inner {
                path,
                file: Mutex::new(file),
                started: Instant::now(),
            })),
        };
        log.line(&format!(
            "leaf {} browser log started, pid {}",
            env!("CARGO_PKG_VERSION"),
            std::process::id()
        ));
        Ok(log)
    }

    pub fn line(&self, text: &str) {
        let Some(inner) = &self.inner else {
            return;
        };
        let seconds = inner.started.elapsed().as_secs_f64();
        if let Ok(mut file) = inner.file.lock() {
            let _ = writeln!(file, "[leaf {seconds:8.3}] {text}");
        }
    }

    pub fn helper_stderr(&self) -> Option<File> {
        let inner = self.inner.as_ref()?;
        OpenOptions::new().append(true).open(&inner.path).ok()
    }
}

pub fn worth_logging(n: u64) -> bool {
    n <= 3 || n.is_multiple_of(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_few_events_and_every_hundredth_are_logged() {
        let logged: Vec<u64> = (1..=300).filter(|n| worth_logging(*n)).collect();
        assert_eq!(logged, vec![1, 2, 3, 100, 200, 300]);
    }

    #[test]
    fn an_off_log_writes_nothing_and_gives_the_helper_no_file() {
        let log = BrowserLog::default();
        log.line("ignored");
        assert!(log.inner.is_none());
        assert!(log.helper_stderr().is_none());
    }

    #[test]
    fn lines_are_appended_after_earlier_runs_and_the_helper_writes_to_the_same_file() {
        let path = std::env::temp_dir().join(format!("leaf-browserlog-{}.log", std::process::id()));
        std::fs::write(&path, "earlier run\n").unwrap();
        let log = BrowserLog::open(path.clone()).unwrap();
        log.line("kitty graphics: yes");
        let mut helper = log.helper_stderr().unwrap();
        writeln!(helper, "[helper] resize 800x600").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "earlier run");
        assert!(lines[1].contains("browser log started"), "{text}");
        assert!(lines[2].ends_with("] kitty graphics: yes"), "{text}");
        assert_eq!(lines[3], "[helper] resize 800x600");
    }
}
