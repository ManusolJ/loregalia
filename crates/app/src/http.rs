use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Poll, Waker};

use gpui_kit::BackgroundExecutor;
use gpui_kit::http_client::{
    AsyncBody, HttpClient, Method, Request, Response, StatusCode, Url, http::HeaderValue,
};
use loregalia_core::images::{self, CoverCache};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const DOWNLOADS_AT_ONCE: usize = 8;

#[derive(Default)]
struct Gate {
    state: Mutex<GateState>,
}

#[derive(Default)]
struct GateState {
    open: usize,
    waiting: VecDeque<Waker>,
}

struct Pass(Arc<Gate>);

impl Gate {
    fn state(&self) -> MutexGuard<'_, GateState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    async fn enter(self: Arc<Self>) -> Pass {
        poll_fn(|context| {
            let mut state = self.state();
            if state.open < DOWNLOADS_AT_ONCE {
                state.open += 1;
                Poll::Ready(())
            } else {
                state.waiting.push_back(context.waker().clone());
                Poll::Pending
            }
        })
        .await;

        Pass(self)
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        let waiting = {
            let mut state = self.0.state();
            state.open = state.open.saturating_sub(1);
            std::mem::take(&mut state.waiting)
        };
        for waker in waiting {
            waker.wake();
        }
    }
}

pub struct ImageHttpClient {
    gate: Arc<Gate>,
    executor: BackgroundExecutor,
    covers: Option<CoverCache>,
    download: Download,
}

pub type Download = Arc<dyn Fn(&str) -> loregalia_core::Result<Vec<u8>> + Send + Sync>;

pub const COVER_RETRIES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(20)];

impl ImageHttpClient {
    pub fn new(executor: BackgroundExecutor) -> Self {
        Self::with_download(executor, Arc::new(images::fetch))
    }

    pub fn with_download(executor: BackgroundExecutor, download: Download) -> Self {
        Self {
            gate: Arc::default(),
            executor,
            covers: None,
            download,
        }
    }

    pub fn with_cover_cache(executor: BackgroundExecutor, covers: CoverCache) -> Self {
        Self {
            gate: Arc::default(),
            executor,
            covers: Some(covers),
            download: Arc::new(images::fetch),
        }
    }
}

type ResponseFuture = Pin<
    Box<dyn Future<Output = gpui_kit::http_client::Result<Response<AsyncBody>>> + Send + 'static>,
>;

fn answer(bytes: Vec<u8>) -> gpui_kit::http_client::Result<Response<AsyncBody>> {
    Response::builder()
        .status(StatusCode::OK)
        .body(AsyncBody::from(bytes))
        .map_err(|error| gpui_kit::http_client::anyhow!("{error}"))
}

impl HttpClient for ImageHttpClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, request: Request<AsyncBody>) -> ResponseFuture {
        if request.method() != Method::GET {
            return Box::pin(async {
                Err(gpui_kit::http_client::anyhow!("only GET is supported"))
            });
        }

        let url = request.uri().to_string();
        let executor = self.executor.clone();
        let covers = self.covers.clone();
        let download = self.download.clone();
        let gate = self.gate.clone();

        Box::pin(async move {
            if let Some(covers) = covers.clone() {
                let known = url.clone();
                let cached = executor
                    .spawn(async move { covers.cached(&known, SystemTime::now()) })
                    .await;
                if let Some(bytes) = cached {
                    return answer(bytes);
                }
            }
            let mut waits = COVER_RETRIES.into_iter();
            let bytes = loop {
                let (url, covers, download) = (url.clone(), covers.clone(), download.clone());
                let pass = gate.clone().enter().await;
                let outcome = executor
                    .spawn(async move {
                        match covers {
                            Some(covers) => {
                                covers.fetch(&url, SystemTime::now(), download.as_ref())
                            }
                            None => download(&url),
                        }
                    })
                    .await;
                drop(pass);
                match (outcome, waits.next()) {
                    (Err(error), Some(wait)) if error.is_temporary() => {
                        executor.timer(wait).await;
                    }
                    (outcome, _) => break outcome?,
                }
            };
            answer(bytes)
        })
    }
}
