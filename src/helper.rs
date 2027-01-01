use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Part<'a> {
    pub name: &'a str,
    pub gzip: &'a [u8],
    pub mode: u32,
}

fn unpacked_size(gzip: &[u8]) -> u64 {
    gzip.last_chunk()
        .map_or(0, |bytes| u32::from_le_bytes(*bytes) as u64)
}

pub fn write_gzip(path: &Path, gzip: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    if !gzip.is_empty() {
        std::io::copy(&mut flate2::read::GzDecoder::new(gzip), &mut file)?;
    }
    Ok(())
}

pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn unpack(prefix: &str, what: &str, parts: &[Part]) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| format!("HOME is unset, so there's nowhere to keep the {what} helper"))?;
    let combined = parts.iter().enumerate().fold(0u64, |hash, (index, part)| {
        hash ^ fingerprint(part.gzip).rotate_left(index as u32)
    });
    let dir = PathBuf::from(home)
        .join("Library/Caches/leaf")
        .join(format!("{prefix}-{combined:016x}"));
    let unpacked = |part: &Part| {
        fs::metadata(dir.join(part.name)).is_ok_and(|meta| meta.len() == unpacked_size(part.gzip))
    };
    if parts.iter().all(unpacked) {
        mark_used(&dir);
        return Ok(dir);
    }
    fs::create_dir_all(&dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    for part in parts {
        let target = dir.join(part.name);
        let partial = target.with_extension(format!("{}.part", std::process::id()));
        let placed = (|| {
            write_gzip(&partial, part.gzip)
                .map_err(|e| format!("couldn't write {}: {e}", partial.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&partial, fs::Permissions::from_mode(part.mode)).map_err(
                    |e| format!("couldn't set permissions on {}: {e}", partial.display()),
                )?;
            }
            fs::rename(&partial, &target)
                .map_err(|e| format!("couldn't place {}: {e}", target.display()))
        })();
        if placed.is_err() {
            let _ = fs::remove_file(&partial);
        }
        placed?;
    }
    mark_used(&dir);
    if let Some(cache) = dir.parent()
        && let Ok(entries) = fs::read_dir(cache)
    {
        let own = format!("{prefix}-");
        for entry in entries.flatten() {
            let path = entry.path();
            if path != dir
                && entry.file_name().to_string_lossy().starts_with(&own)
                && path.is_dir()
                && !recently_used(&path)
                && !in_use(&path)
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
    Ok(dir)
}

const USED: &str = ".used";

const LEASE: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn mark_used(dir: &std::path::Path) {
    let _ = fs::write(dir.join(USED), b"");
}

fn recently_used(folder: &std::path::Path) -> bool {
    fs::metadata(folder.join(USED))
        .or_else(|_| fs::metadata(folder))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.elapsed().ok())
        .is_none_or(|age| age < LEASE)
}

fn in_use(folder: &std::path::Path) -> bool {
    let pattern = format!("^{}/", regex::escape(&folder.to_string_lossy()));
    Command::new("/usr/bin/pgrep")
        .args(["-f", &pattern])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_or(true, |status| status.code() != Some(1))
}

pub fn macos_version() -> Option<(u32, u32)> {
    let output = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    parse_version(&String::from_utf8_lossy(&output.stdout))
}

pub fn parse_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |minor| minor.parse().ok())?;
    Some((major, minor))
}

#[cfg(test)]
mod tests {
    use super::{fingerprint, parse_version};

    #[test]
    fn packed_files_round_trip_and_missing_helpers_stay_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("script");
        let gzip = leaf_assets::REACT_GRAB;
        let original = include_bytes!("../vendor/react-grab/react-grab.js");
        assert_eq!(super::unpacked_size(gzip), original.len() as u64);
        super::write_gzip(&path, gzip).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), original.as_slice());
        assert!(super::write_gzip(&path, &gzip[..gzip.len() - 4]).is_err());
        super::write_gzip(&path, &[]).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            super::unpacked_size(&[])
        );
    }

    #[test]
    fn macos_versions_parse() {
        assert_eq!(parse_version("27.0\n"), Some((27, 0)));
        assert_eq!(parse_version("12.7.6"), Some((12, 7)));
        assert_eq!(parse_version("14"), Some((14, 0)));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("x.y"), None);
    }

    #[test]
    fn fingerprint_tells_builds_apart() {
        assert_eq!(fingerprint(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fingerprint(b"a"), fingerprint(b"b"));
    }
}
