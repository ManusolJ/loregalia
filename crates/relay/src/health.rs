use loregalia_core::Error;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::RelayError;

const QUIET_SECONDS: i64 = 60;

#[derive(Default)]
pub struct Notices {
    written: Mutex<HashMap<String, Notice>>,
}

struct Notice {
    at: i64,
    skipped: u32,
}

impl Notices {
    pub fn write(&self, message: String, now: i64) {
        if let Some(line) = self.line(message, now) {
            eprintln!("{line}");
        }
    }

    fn line(&self, message: String, now: i64) -> Option<String> {
        let mut written = self
            .written
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let skipped = match written.get_mut(&message) {
            Some(notice) if (0..QUIET_SECONDS).contains(&(now - notice.at)) => {
                notice.skipped += 1;
                return None;
            }
            Some(notice) => notice.skipped,
            None => 0,
        };
        let line = if skipped > 0 {
            format!("{message} ({skipped} more since the last line)")
        } else {
            message.clone()
        };
        written.insert(
            message,
            Notice {
                at: now,
                skipped: 0,
            },
        );
        Some(line)
    }
}

pub struct SourceHealth {
    name: &'static str,
    rejected: AtomicBool,
}

impl SourceHealth {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            rejected: AtomicBool::new(false),
        }
    }

    pub fn rejected(&self) -> Option<&'static str> {
        self.rejected.load(Ordering::Relaxed).then_some(self.name)
    }

    pub fn note<T>(
        &self,
        outcome: Result<T, Error>,
        notices: &Notices,
        now: i64,
    ) -> Result<T, RelayError> {
        match &outcome {
            Err(Error::Unauthorized) => self.rejected.store(true, Ordering::Relaxed),
            Ok(_) | Err(Error::HttpStatus { code: 404 }) => {
                self.rejected.store(false, Ordering::Relaxed);
            }
            Err(_) => {}
        }

        outcome.map_err(|error| {
            if let Some(kind) = kind_of(&error) {
                notices.write(format!("{}: {kind}", self.name), now);
            }
            RelayError::upstream(error)
        })
    }
}

fn kind_of(error: &Error) -> Option<String> {
    match error {
        Error::HttpStatus { code: 404 } => None,
        Error::Unauthorized => Some("rejected the credentials".to_owned()),
        Error::RateLimited => Some("is rate limiting the relay".to_owned()),
        Error::HttpStatus { code } => Some(format!("answered HTTP {code}")),
        Error::ConnectionFailed => Some("could not be reached".to_owned()),
        Error::Json(_) => Some("sent a reply that could not be read".to_owned()),
        _ => Some("failed".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Notices, SourceHealth};
    use crate::error::RelayError;
    use loregalia_core::Error;

    #[test]
    fn the_same_problem_is_written_once_a_minute_with_a_count() {
        let notices = Notices::default();
        let line = |now| notices.line("tmdb: answered HTTP 500".to_owned(), now);

        assert_eq!(line(100).as_deref(), Some("tmdb: answered HTTP 500"));
        assert_eq!(line(110), None);
        assert_eq!(line(159), None);
        assert_eq!(
            line(160).as_deref(),
            Some("tmdb: answered HTTP 500 (2 more since the last line)")
        );
        assert!(notices.line("igdb: failed".to_owned(), 161).is_some());
    }

    #[test]
    fn a_source_is_unhealthy_only_while_it_rejects_the_credentials() {
        let source = SourceHealth::new("tmdb");
        let notices = Notices::default();

        let refused = source.note::<()>(Err(Error::Unauthorized), &notices, 1);
        assert_eq!(refused, Err(RelayError::UpstreamRejected));
        assert_eq!(source.rejected(), Some("tmdb"));

        for unrelated in [Error::ConnectionFailed, Error::HttpStatus { code: 502 }] {
            assert!(source.note::<()>(Err(unrelated), &notices, 2).is_err());
            assert_eq!(source.rejected(), Some("tmdb"));
        }

        source.note(Ok(()), &notices, 3).unwrap();
        assert_eq!(source.rejected(), None);
    }

    #[test]
    fn a_movie_that_does_not_exist_is_not_a_problem() {
        assert_eq!(super::kind_of(&Error::HttpStatus { code: 404 }), None);
    }
}
