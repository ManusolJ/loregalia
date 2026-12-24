use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::watch;

use crate::error::RelayError;

type Outcome = Result<String, RelayError>;
type InFlight = HashMap<String, watch::Receiver<Option<Outcome>>>;

#[derive(Default)]
pub struct Coalescer {
    in_flight: Arc<Mutex<InFlight>>,
}

struct Entry {
    in_flight: Arc<Mutex<InFlight>>,
    key: String,
}

impl Drop for Entry {
    fn drop(&mut self) {
        locked(&self.in_flight).remove(&self.key);
    }
}

fn locked(in_flight: &Mutex<InFlight>) -> MutexGuard<'_, InFlight> {
    in_flight
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Coalescer {
    pub async fn run(
        &self,
        key: &str,
        work: impl Future<Output = Outcome> + Send + 'static,
    ) -> Outcome {
        let mut answer = self.join_or_start(key, work);
        let answered = answer
            .wait_for(Option::is_some)
            .await
            .map_err(|_| RelayError::Internal)?;

        answered.clone().unwrap_or(Err(RelayError::Internal))
    }

    fn join_or_start(
        &self,
        key: &str,
        work: impl Future<Output = Outcome> + Send + 'static,
    ) -> watch::Receiver<Option<Outcome>> {
        let mut in_flight = locked(&self.in_flight);
        if let Some(answer) = in_flight.get(key) {
            return answer.clone();
        }

        let (sender, answer) = watch::channel(None);
        in_flight.insert(key.to_owned(), answer.clone());
        let entry = Entry {
            in_flight: self.in_flight.clone(),
            key: key.to_owned(),
        };
        tokio::spawn(async move {
            let outcome = work.await;
            drop(entry);
            let _ = sender.send(Some(outcome));
        });
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::Coalescer;
    use crate::error::RelayError;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn identical_requests_at_once_share_one_call() {
        let coalescer = Arc::new(Coalescer::default());
        let calls = Arc::new(AtomicUsize::new(0));

        let tasks: Vec<_> = (0..5)
            .map(|_| {
                let coalescer = coalescer.clone();
                let calls = calls.clone();
                tokio::spawn(async move {
                    coalescer
                        .run("zelda", async move {
                            calls.fetch_add(1, Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(30)).await;
                            Ok("body".to_owned())
                        })
                        .await
                })
            })
            .collect();
        for task in tasks {
            assert_eq!(task.await.unwrap().unwrap(), "body");
        }

        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn later_requests_start_a_new_call() {
        let coalescer = Coalescer::default();
        let calls = Arc::new(AtomicUsize::new(0));
        let work = || {
            let calls = calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok::<_, RelayError>("body".to_owned())
            }
        };

        coalescer.run("zelda", work()).await.unwrap();
        coalescer.run("zelda", work()).await.unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_shared_failure_reaches_every_caller() {
        let coalescer = Coalescer::default();

        assert_eq!(
            coalescer
                .run("zelda", async { Err(RelayError::UpstreamRejected) })
                .await,
            Err(RelayError::UpstreamRejected)
        );
    }

    #[tokio::test]
    async fn work_finishes_after_its_only_caller_leaves() {
        let coalescer = Coalescer::default();
        let finished = Arc::new(AtomicUsize::new(0));
        let done = finished.clone();
        let abandoned = coalescer.run("zelda", async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            done.fetch_add(1, Ordering::SeqCst);
            Ok("body".to_owned())
        });
        let left = tokio::time::timeout(Duration::from_millis(5), abandoned).await;
        assert!(left.is_err());
        assert_eq!(super::locked(&coalescer.in_flight).len(), 1);

        tokio::time::sleep(Duration::from_millis(80)).await;

        assert_eq!(finished.load(Ordering::SeqCst), 1);
        assert!(super::locked(&coalescer.in_flight).is_empty());
    }

    #[tokio::test]
    async fn work_that_panics_does_not_block_the_next_caller() {
        let coalescer = Coalescer::default();

        let failed = coalescer.run("zelda", async { panic!("boom") }).await;

        assert_eq!(failed, Err(RelayError::Internal));
        assert_eq!(
            coalescer
                .run("zelda", async { Ok("body".to_owned()) })
                .await,
            Ok("body".to_owned())
        );
    }
}
