use crate::http;
use crate::{Error, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const DAY_SECONDS: u64 = 24 * 60 * 60;
const TMDB_IMAGE_HOST: &str = "image.tmdb.org";
const TMDB_REFRESH_AFTER: Duration = Duration::from_secs(150 * DAY_SECONDS);
const TMDB_KEEP_AT_MOST: Duration = Duration::from_secs(180 * DAY_SECONDS);
const FILE_EXTENSION: &str = "cover";

pub const COVER_FOLDER: &str = "covers";
pub const MAX_CACHE_BYTES: u64 = 200 * 1024 * 1024;

const COVER_HOSTS: [&str; 4] = [
    "static.tvmaze.com",
    TMDB_IMAGE_HOST,
    "covers.openlibrary.org",
    "images.igdb.com",
];

pub fn fetch(url: &str) -> Result<Vec<u8>> {
    if !is_cover_host(url) {
        return Err(Error::BlockedAddress);
    }
    http::get_secure_bytes(url, http::TIMEOUT, MAX_BYTES)
}

pub fn download(url: &str) -> Result<Vec<u8>> {
    http::get_bytes(url, http::TIMEOUT, MAX_BYTES)
}

pub fn is_cover_host(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .is_some_and(|host| {
            COVER_HOSTS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(host))
        })
}

#[derive(Clone, Debug)]
pub struct CoverCache {
    directory: PathBuf,
    max_bytes: u64,
    stored_bytes: Arc<Mutex<Option<u64>>>,
}

impl CoverCache {
    pub fn new(directory: PathBuf, max_bytes: u64) -> Self {
        Self {
            directory,
            max_bytes,
            stored_bytes: Arc::default(),
        }
    }

    pub fn in_data_folder(data_directory: &Path) -> Self {
        Self::new(data_directory.join(COVER_FOLDER), MAX_CACHE_BYTES)
    }

    pub fn cached(&self, url: &str, now: SystemTime) -> Option<Vec<u8>> {
        let path = self.path_for(url);
        let age = age_of(&path, now)?;

        (age < refresh_after(url))
            .then(|| std::fs::read(&path).ok())
            .flatten()
    }

    pub fn fetch(
        &self,
        url: &str,
        now: SystemTime,
        download: &dyn Fn(&str) -> Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        if let Some(bytes) = self.cached(url, now) {
            return Ok(bytes);
        }

        let path = self.path_for(url);
        match download(url) {
            Ok(bytes) => {
                self.store(&path, &bytes);
                Ok(bytes)
            }
            Err(error) => match age_of(&path, now) {
                Some(age) if age < keep_at_most(url) => std::fs::read(&path).map_err(|_| error),
                Some(_) => {
                    let _ = std::fs::remove_file(&path);
                    self.recount();
                    Err(error)
                }
                None => Err(error),
            },
        }
    }

    pub fn keep_only<'a>(
        &self,
        urls: impl IntoIterator<Item = &'a str>,
        now: SystemTime,
    ) -> Result<usize> {
        let keep: HashMap<PathBuf, Duration> = urls
            .into_iter()
            .map(|url| (self.path_for(url), keep_at_most(url)))
            .collect();
        let mut removed = 0;
        for cover in self.cached_files()? {
            let wanted = keep.get(&cover.path).is_some_and(|limit| {
                now.duration_since(cover.modified).unwrap_or_default() < *limit
            });
            if !wanted && std::fs::remove_file(&cover.path).is_ok() {
                removed += 1;
            }
        }
        self.recount();
        Ok(removed)
    }

    fn recount(&self) {
        *self.stored() = None;
    }

    fn stored(&self) -> MutexGuard<'_, Option<u64>> {
        self.stored_bytes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn store(&self, path: &Path, bytes: &[u8]) {
        if std::fs::create_dir_all(&self.directory).is_err() {
            return;
        }
        let replaced = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
        let partial = path.with_extension("partial");
        if std::fs::write(&partial, bytes).is_ok() && std::fs::rename(&partial, path).is_ok() {
            self.count(bytes.len() as u64, replaced);
        } else {
            let _ = std::fs::remove_file(&partial);
        }
    }

    fn count(&self, added: u64, replaced: u64) {
        let mut stored = self.stored();
        let total = stored.map(|total| (total + added).saturating_sub(replaced));
        *stored = match total {
            Some(total) if total <= self.max_bytes => Some(total),
            _ => self.trim().ok(),
        };
    }

    fn trim(&self) -> Result<u64> {
        let mut covers = self.cached_files()?;
        let mut total: u64 = covers.iter().map(|cover| cover.size).sum();
        if total <= self.max_bytes {
            return Ok(total);
        }

        covers.sort_by_key(|cover| cover.modified);
        for cover in covers {
            if total <= self.max_bytes {
                break;
            }
            if std::fs::remove_file(&cover.path).is_ok() {
                total = total.saturating_sub(cover.size);
            }
        }
        Ok(total)
    }

    fn cached_files(&self) -> Result<Vec<CachedCover>> {
        let entries = match std::fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        Ok(entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let metadata = entry.metadata().ok()?;
                (path.extension()? == FILE_EXTENSION).then_some(CachedCover {
                    path,
                    size: metadata.len(),
                    modified: metadata.modified().ok()?,
                })
            })
            .collect())
    }

    fn path_for(&self, url: &str) -> PathBuf {
        self.directory
            .join(format!("{:016x}.{FILE_EXTENSION}", fnv1a(url.as_bytes())))
    }
}

struct CachedCover {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
}

fn age_of(path: &Path, now: SystemTime) -> Option<Duration> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;

    Some(now.duration_since(modified).unwrap_or_default())
}

fn is_tmdb(url: &str) -> bool {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|host| host.eq_ignore_ascii_case(TMDB_IMAGE_HOST))
}

fn refresh_after(url: &str) -> Duration {
    if is_tmdb(url) {
        TMDB_REFRESH_AFTER
    } else {
        Duration::MAX
    }
}

fn keep_at_most(url: &str) -> Duration {
    if is_tmdb(url) {
        TMDB_KEEP_AT_MOST
    } else {
        Duration::MAX
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::{CoverCache, DAY_SECONDS, download, fnv1a};
    use crate::Error;
    use crate::http::test_server::{refuse, serve};
    use std::cell::Cell;
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    const DAY: Duration = Duration::from_secs(DAY_SECONDS);

    const TVMAZE: &str = "https://static.tvmaze.com/uploads/images/medium_portrait/1/1.jpg";
    const TMDB: &str = "https://image.tmdb.org/t/p/w342/dune.jpg";

    fn cache(temporary: &TempDir, max_bytes: u64) -> CoverCache {
        CoverCache::new(temporary.path().join("covers"), max_bytes)
    }

    #[test]
    fn fetch_returns_the_body_bytes() {
        let base = serve("200 OK", b"image-bytes");

        assert_eq!(download(&base).unwrap(), b"image-bytes");
    }

    #[test]
    fn http_404_reports_its_status_code() {
        let base = serve("404 Not Found", b"");

        assert!(matches!(
            download(&base),
            Err(Error::HttpStatus { code: 404 })
        ));
    }

    #[test]
    fn a_refused_connection_is_a_connection_failure() {
        assert!(matches!(download(&refuse()), Err(Error::ConnectionFailed)));
    }

    #[test]
    fn a_cover_is_downloaded_once_and_then_read_from_disk() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);
        let downloads = Cell::new(0);
        let download = |_: &str| {
            downloads.set(downloads.get() + 1);
            Ok(b"cover".to_vec())
        };

        assert_eq!(
            cache.fetch(TVMAZE, SystemTime::now(), &download).unwrap(),
            b"cover"
        );
        assert_eq!(
            cache.fetch(TVMAZE, SystemTime::now(), &download).unwrap(),
            b"cover"
        );
        assert_eq!(downloads.get(), 1);
    }

    #[test]
    fn a_cached_cover_still_shows_offline() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);
        cache
            .fetch(TVMAZE, SystemTime::now(), &|_| Ok(b"cover".to_vec()))
            .unwrap();

        let offline = |_: &str| Err(Error::ConnectionFailed);

        assert_eq!(
            cache.fetch(TVMAZE, SystemTime::now(), &offline).unwrap(),
            b"cover"
        );
    }

    #[test]
    fn a_tmdb_cover_is_refreshed_before_six_months() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);
        cache
            .fetch(TMDB, SystemTime::now(), &|_| Ok(b"old".to_vec()))
            .unwrap();
        let later = SystemTime::now() + DAY * 151;

        assert_eq!(
            cache.fetch(TMDB, later, &|_| Ok(b"new".to_vec())).unwrap(),
            b"new"
        );
    }

    #[test]
    fn an_old_tmdb_cover_is_shown_offline_only_within_six_months() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);
        cache
            .fetch(TMDB, SystemTime::now(), &|_| Ok(b"old".to_vec()))
            .unwrap();
        let offline = |_: &str| Err(Error::ConnectionFailed);

        assert_eq!(
            cache
                .fetch(TMDB, SystemTime::now() + DAY * 160, &offline)
                .unwrap(),
            b"old"
        );
        assert!(
            cache
                .fetch(TMDB, SystemTime::now() + DAY * 200, &offline)
                .is_err()
        );
        assert!(cache.cached_files().unwrap().is_empty());
    }

    #[test]
    fn a_failed_download_is_not_cached() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);

        assert!(
            cache
                .fetch(TVMAZE, SystemTime::now(), &|_| Err(Error::ConnectionFailed))
                .is_err()
        );
        assert_eq!(cache.keep_only([], SystemTime::now()).unwrap(), 0);
    }

    #[test]
    fn the_oldest_covers_go_first_when_the_cache_is_full() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 10);
        let urls = ["https://a.test/1", "https://a.test/2", "https://a.test/3"];
        for url in urls {
            cache
                .fetch(url, SystemTime::now(), &|_| Ok(vec![0; 4]))
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let offline = |_: &str| Err(Error::ConnectionFailed);

        assert!(cache.fetch(urls[0], SystemTime::now(), &offline).is_err());
        assert!(cache.fetch(urls[1], SystemTime::now(), &offline).is_ok());
        assert!(cache.fetch(urls[2], SystemTime::now(), &offline).is_ok());
    }

    #[test]
    fn covers_no_longer_in_the_library_are_removed() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);
        for url in [TVMAZE, TMDB] {
            cache
                .fetch(url, SystemTime::now(), &|_| Ok(b"cover".to_vec()))
                .unwrap();
        }

        assert_eq!(cache.keep_only([TVMAZE], SystemTime::now()).unwrap(), 1);
        let offline = |_: &str| Err(Error::ConnectionFailed);
        assert!(cache.fetch(TVMAZE, SystemTime::now(), &offline).is_ok());
        assert!(cache.fetch(TMDB, SystemTime::now(), &offline).is_err());
    }

    #[test]
    fn covers_past_their_sources_limit_are_removed_at_startup() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 1_000_000);
        for url in [TVMAZE, TMDB] {
            cache
                .fetch(url, SystemTime::now(), &|_| Ok(b"cover".to_vec()))
                .unwrap();
        }
        let later = SystemTime::now() + DAY * 181;

        assert_eq!(cache.keep_only([TVMAZE, TMDB], later).unwrap(), 1);
        assert!(cache.cached(TVMAZE, later).is_some());
    }

    #[test]
    fn the_folder_is_counted_once_and_then_kept_up_to_date() {
        let temporary = TempDir::new().unwrap();
        let cache = cache(&temporary, 100);
        for number in 0..5 {
            let url = format!("https://a.test/{number}");
            cache
                .fetch(&url, SystemTime::now(), &|_| Ok(vec![0; 10]))
                .unwrap();
        }
        assert_eq!(*cache.stored(), Some(50));

        cache
            .fetch(TMDB, SystemTime::now(), &|_| Ok(vec![0; 10]))
            .unwrap();
        cache
            .fetch(TMDB, SystemTime::now() + DAY * 151, &|_| Ok(vec![0; 30]))
            .unwrap();

        assert_eq!(*cache.stored(), Some(80));
    }

    #[test]
    fn file_names_are_stable_across_versions() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn covers_come_only_from_the_four_image_hosts_over_https() {
        for allowed in [
            TVMAZE,
            TMDB,
            "https://covers.openlibrary.org/b/id/1-M.jpg?default=false",
            "https://images.igdb.com/igdb/image/upload/t_cover_big/co65ac.jpg",
            "https://IMAGE.tmdb.org/t/p/w342/dune.jpg",
        ] {
            assert!(super::is_cover_host(allowed), "{allowed}");
        }
        for blocked in [
            "http://image.tmdb.org/t/p/w342/dune.jpg",
            "https://example.test/cover.jpg",
            "https://192.168.1.1/admin",
            "https://image.tmdb.org.evil.test/x.jpg",
            "https://image.tmdb.org@evil.test/x.jpg",
            "https://image.tmdb.org:8443/x.jpg",
            "file:///c:/secret.txt",
            "",
        ] {
            assert!(!super::is_cover_host(blocked), "{blocked}");
        }
        assert!(matches!(
            super::fetch("http://127.0.0.1:1/cover.jpg"),
            Err(crate::Error::BlockedAddress)
        ));
    }
}
