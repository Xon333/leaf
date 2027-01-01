use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use image::RgbaImage;

use crate::mono::Rgb;

const IMAGE_SCHEME: &str = "leaf-image:";
pub const WATCH_TICK: Duration = Duration::from_millis(250);
pub const LIVE_TICK: Duration = Duration::from_millis(30);
const RETRY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    modified: SystemTime,
    len: u64,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
    #[cfg(windows)]
    created: Option<SystemTime>,
}

impl Stamp {
    pub(crate) fn from_metadata(meta: &std::fs::Metadata) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        Some(Self {
            modified: meta.modified().ok()?,
            len: meta.len(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
            #[cfg(windows)]
            created: meta.created().ok(),
        })
    }
}

pub struct Watch {
    path: PathBuf,
    loaded: Option<Stamp>,
    seen: Option<Stamp>,
    checked: Instant,
    failed: Option<(Stamp, Instant)>,
    pending: Option<(Stamp, crate::pdf::Loading)>,
    tick: Duration,
    settle: bool,
    format: Option<crate::format::Format>,
}

pub(crate) fn stamp(path: &Path) -> Option<Stamp> {
    Stamp::from_metadata(&std::fs::metadata(path).ok()?)
}

impl Watch {
    pub fn new(path: PathBuf) -> Self {
        let loaded = stamp(&path);
        Self {
            path,
            loaded,
            seen: loaded,
            checked: Instant::now(),
            failed: None,
            pending: None,
            tick: WATCH_TICK,
            settle: true,
            format: None,
        }
    }

    pub fn live(path: PathBuf) -> Self {
        Self {
            tick: LIVE_TICK,
            settle: false,
            ..Self::new(path)
        }
    }

    fn changed(&mut self) -> Option<Stamp> {
        if self.checked.elapsed() < self.tick {
            return None;
        }
        self.checked = Instant::now();
        let now = stamp(&self.path);
        let settled = !self.settle || now == self.seen;
        self.seen = now;
        if !settled || now.is_none() || now == self.loaded {
            return None;
        }
        if self
            .failed
            .is_some_and(|(at, failed)| Some(at) == now && failed.elapsed() < RETRY)
        {
            return None;
        }
        now
    }

    pub fn saved(&mut self) {
        self.invalidate();
        self.failed = None;
    }

    pub fn invalidate(&mut self) {
        self.loaded = None;
    }

    pub fn read<T, E>(&mut self, load: impl FnOnce(&Path) -> Result<T, E>) -> Option<T> {
        let at = self.changed()?;
        let value = match load(&self.path) {
            Ok(value) => value,
            Err(_) => {
                self.failed = Some((at, Instant::now()));
                return None;
            }
        };
        if stamp(&self.path) != Some(at) {
            return None;
        }
        self.loaded = Some(at);
        self.failed = None;
        Some(value)
    }

    pub fn read_as(self, format: crate::format::Format) -> Self {
        Self {
            format: Some(format),
            ..self
        }
    }

    pub fn document(&mut self) -> Option<Doc> {
        if let Some(format) = self.format.clone() {
            return self.read(|path| format.open(path));
        }
        let load = crate::load_file;
        let paged = self
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("pdf") || extension.eq_ignore_ascii_case("epub")
            })
            || crate::office::Kind::of(&self.path).is_some();
        if !paged {
            return self.read(load);
        }
        if let Some((at, loading)) = &self.pending {
            let result = loading.poll()?;
            let at = *at;
            self.pending = None;
            if stamp(&self.path) != Some(at) {
                return None;
            }
            return match result {
                Ok(doc) => {
                    self.loaded = Some(at);
                    self.failed = None;
                    Some(doc)
                }
                Err(_) => {
                    self.failed = Some((at, Instant::now()));
                    None
                }
            };
        }
        let at = self.changed()?;
        self.pending = Some((at, crate::pdf::Loading::with(self.path.clone(), load)));
        None
    }
}

pub enum ImageRef<'a> {
    Embedded(&'a str),
    Remote(&'a str),
}

pub trait Source {
    fn page(&self, index: usize) -> Rc<str>;
    fn may_contain(&self, _index: usize, _query: &crate::find::Query) -> bool {
        true
    }
    fn stale(&self) -> bool {
        false
    }
    fn image_size(&self, id: &str) -> Option<(u32, u32)>;
    fn decode(&self, id: &str, width: u32) -> Option<RgbaImage>;
    fn is_themed_image(&self, _id: &str) -> bool {
        false
    }
    fn is_page(&self, _id: &str) -> bool {
        false
    }
    fn is_picture(&self) -> bool {
        false
    }
    fn draw(&self, _id: &str, _width: u32, _ink: Rgb, _paper: Rgb) -> Option<RgbaImage> {
        None
    }
    fn look(&self) -> Option<Look> {
        None
    }
    fn set_look(&self, _look: Look) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Original,
    Terminal,
}

impl Look {
    pub fn other(self) -> Look {
        match self {
            Look::Original => Look::Terminal,
            Look::Terminal => Look::Original,
        }
    }
}

pub struct Doc {
    pub title: String,
    pub page_count: Option<usize>,
    pub bookmarks: Vec<Bookmark>,
    pub source: Box<dyn Source>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub depth: usize,
    pub page: usize,
}

impl Doc {
    pub fn whole(title: impl Into<String>, markdown: impl Into<String>) -> Self {
        Doc {
            title: title.into(),
            page_count: None,
            bookmarks: Vec::new(),
            source: Box::new(Whole(markdown.into().into())),
        }
    }

    pub fn pages(&self) -> usize {
        self.page_count.unwrap_or(1)
    }

    pub fn image_href(id: &str) -> String {
        format!("{IMAGE_SCHEME}{id}")
    }

    pub fn image_ref(href: &str) -> ImageRef<'_> {
        match href.strip_prefix(IMAGE_SCHEME) {
            Some(id) => ImageRef::Embedded(id),
            None => ImageRef::Remote(href),
        }
    }
}

struct Whole(Rc<str>);

impl Source for Whole {
    fn page(&self, _index: usize) -> Rc<str> {
        self.0.clone()
    }
    fn image_size(&self, _id: &str) -> Option<(u32, u32)> {
        None
    }
    fn decode(&self, _id: &str, _width: u32) -> Option<RgbaImage> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalidating_a_stale_index_reloads_an_unchanged_stamp_but_respects_failed_reads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.log");
        std::fs::write(&path, "text").unwrap();
        let mut watch = Watch::live(path);
        watch.tick = Duration::ZERO;
        assert!(watch.read(|_| Ok::<_, ()>(())).is_none());
        watch.invalidate();
        assert!(watch.read(|_| Err::<(), _>("busy")).is_none());
        watch.invalidate();
        assert!(watch.read(|_| Ok::<_, ()>(())).is_none());
        watch.failed.as_mut().unwrap().1 -= RETRY;
        assert!(watch.read(|_| Ok::<_, ()>(())).is_some());
        assert!(watch.read(|_| Ok::<_, ()>(())).is_none());
    }

    #[test]
    fn watched_files_settle_and_failed_reads_retry() {
        let path = std::env::temp_dir().join(format!("leaf-watch-{}", std::process::id()));
        std::fs::write(&path, "old").unwrap();
        let mut watch = Watch::new(path.clone());
        std::fs::write(&path, "new text").unwrap();
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|_| Err::<String, _>("busy")).is_none());
        watch.failed.as_mut().unwrap().1 -= RETRY;
        watch.checked -= WATCH_TICK;
        assert_eq!(
            watch.read(|path| std::fs::read_to_string(path)).as_deref(),
            Some("new text")
        );
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        std::fs::remove_file(&path).unwrap();
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        std::fs::write(&path, "recreated").unwrap();
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        watch.checked -= WATCH_TICK;
        assert_eq!(
            watch.read(|path| std::fs::read_to_string(path)).as_deref(),
            Some("recreated")
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_opened_with_a_type_reloads_in_that_type() {
        let path = std::env::temp_dir().join(format!("leaf-watch-typed-{}", std::process::id()));
        std::fs::write(&path, "# Old\n").unwrap();
        let mut watch = Watch::new(path.clone()).read_as(crate::format::Format::Markdown);
        std::fs::write(&path, "# New title\n").unwrap();
        watch.checked -= WATCH_TICK;
        assert!(watch.document().is_none(), "waits for the write to settle");
        watch.checked -= WATCH_TICK;
        let page = watch.document().expect("reloads").source.page(0);
        assert!(page.contains("New title"), "{page}");
        assert!(!page.starts_with("```"), "still markdown, not code: {page}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_reloads_do_not_parse_every_tick() {
        let path = std::env::temp_dir().join(format!("leaf-watch-failure-{}", std::process::id()));
        std::fs::write(&path, "old").unwrap();
        let mut watch = Watch::new(path.clone());
        std::fs::write(&path, "broken file").unwrap();
        let mut attempts = 0;
        for _ in 0..4 {
            watch.checked -= WATCH_TICK;
            watch.read(|_| {
                attempts += 1;
                Err::<(), _>(())
            });
        }
        assert_eq!(attempts, 1);
        std::fs::remove_file(path).unwrap();
    }

    fn finish_document(watch: &mut Watch) -> Option<Doc> {
        let until = Instant::now() + Duration::from_secs(5);
        let mut result = None;
        while watch.pending.is_some() && Instant::now() < until {
            result = watch.document().or(result);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            watch.pending.is_none(),
            "the document loader did not finish"
        );
        result
    }

    #[test]
    fn paged_reloads_commit_only_successful_current_versions() {
        crate::pdf::register_backend(crate::pdf::Backend {
            open: |path| {
                let bytes = std::fs::read(path).map_err(|e| crate::pdf::PdfOpenFailed {
                    message: e.to_string(),
                })?;
                if !bytes.starts_with(b"PK") {
                    return Err(crate::pdf::PdfOpenFailed {
                        message: "invalid epub".into(),
                    });
                }
                Ok(Doc::whole("Test Book", "Chapter One"))
            },
            from_bytes: |_, _, title| Ok(Doc::whole(title, "")),
        });
        let path =
            std::env::temp_dir().join(format!("leaf-watch-paged-{}.epub", std::process::id()));
        let sample = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/sample.epub"
        ));
        std::fs::copy(sample, &path).unwrap();
        let mut watch = Watch::new(path.clone());
        let original = watch.loaded;
        std::fs::write(&path, "broken epub").unwrap();
        for _ in 0..2 {
            watch.checked -= WATCH_TICK;
            assert!(watch.document().is_none());
        }
        assert!(watch.pending.is_some());
        assert_eq!(watch.loaded, original);
        assert!(finish_document(&mut watch).is_none());
        assert_eq!(watch.loaded, original);
        assert!(watch.failed.is_some());
        watch.checked -= WATCH_TICK;
        assert!(watch.document().is_none());
        assert!(
            watch.pending.is_none(),
            "failed versions wait before retrying"
        );

        std::fs::copy(sample, &path).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(42))
            .unwrap();
        for _ in 0..2 {
            watch.checked -= WATCH_TICK;
            assert!(watch.document().is_none());
        }
        let doc = finish_document(&mut watch).expect("the replacement opens");
        assert_eq!(doc.title, "Test Book");
        assert!(doc.source.page(0).contains("Chapter One"));
        assert_eq!(watch.loaded, stamp(&path));
        assert!(watch.failed.is_none());
        drop(doc);

        let accepted = watch.loaded;
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(43))
            .unwrap();
        for _ in 0..2 {
            watch.checked -= WATCH_TICK;
            assert!(watch.document().is_none());
        }
        assert!(watch.pending.is_some());
        let newer = path.with_extension("new.epub");
        std::fs::write(&newer, "newer version").unwrap();
        std::fs::rename(&newer, &path).unwrap();
        assert!(
            finish_document(&mut watch).is_none(),
            "obsolete results stay hidden"
        );
        assert_eq!(watch.loaded, accepted);
        assert!(
            watch.failed.is_none(),
            "obsolete failures do not delay newer files"
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_file_changed_during_loading_is_not_acknowledged() {
        let path = std::env::temp_dir().join(format!("leaf-watch-race-{}", std::process::id()));
        std::fs::write(&path, "old").unwrap();
        let mut watch = Watch::new(path.clone());
        std::fs::write(&path, "first edit").unwrap();
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        watch.checked -= WATCH_TICK;
        assert!(
            watch
                .read(|path| {
                    std::fs::write(path, "another longer edit")?;
                    Ok::<_, std::io::Error>("first edit")
                })
                .is_none()
        );
        watch.checked -= WATCH_TICK;
        assert!(watch.read(|path| std::fs::read_to_string(path)).is_none());
        watch.checked -= WATCH_TICK;
        assert_eq!(
            watch.read(|path| std::fs::read_to_string(path)).as_deref(),
            Some("another longer edit")
        );
        std::fs::remove_file(path).unwrap();
    }
}
