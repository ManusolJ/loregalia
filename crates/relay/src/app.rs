use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use loregalia_core::log;
use loregalia_core::providers::relay::SearchResponse;
use loregalia_core::providers::{Candidate, igdb};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use crate::cache::Cache;
use crate::coalesce::Coalescer;
use crate::config::Config;
use crate::error::RelayError;
use crate::health::{Notices, SourceHealth};
use crate::igdb::{IgdbClient, IgdbUpstream};
use crate::rate_limit::RateLimiter;
use crate::throttle::Throttle;
use crate::tmdb::{TmdbClient, TmdbUpstream, UpstreamResult};

const CLIENT_LIMIT: u32 = 30;
const CLIENT_WINDOW_SECONDS: i64 = 60;
const DAY_SECONDS: i64 = 24 * 60 * 60;
const SEARCH_TTL_SECONDS: i64 = 7 * DAY_SECONDS;
const DETAILS_TTL_SECONDS: i64 = 30 * DAY_SECONDS;
const UNRELEASED_TTL_SECONDS: i64 = 3 * DAY_SECONDS;
const DETAILS_VERSION: &str = "v2";
const SEARCH_VERSION: &str = "v3";
const MAX_CACHE_ENTRIES: usize = 20_000;
const MAX_QUERY_CHARS: usize = 100;
const MAX_ID_DIGITS: usize = 20;
const QUEUE_WAIT: Duration = Duration::from_secs(8);
const ANSWER_WITHIN: Duration = Duration::from_secs(8);
const TMDB_OPEN_REQUESTS: usize = 20;
const TMDB_SPACING: Duration = Duration::from_millis(50);
const IGDB_OPEN_REQUESTS: usize = 8;
const IGDB_SPACING: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub cache: Arc<Cache>,
    pub limiter: Arc<RateLimiter>,
    pub tmdb: Option<Arc<dyn TmdbUpstream>>,
    pub igdb: Option<Arc<dyn IgdbUpstream>>,
    in_flight: Arc<Coalescer>,
    tmdb_source: Arc<Source>,
    igdb_source: Arc<Source>,
    notices: Arc<Notices>,
}

struct Source {
    throttle: Throttle,
    health: SourceHealth,
    notices: Arc<Notices>,
}

impl Source {
    async fn ask<T>(&self, work: UpstreamResult<T>) -> Result<T, RelayError> {
        let outcome = self.throttle.run(work).await?;

        self.health
            .note(outcome, &self.notices, crate::cache::now())
    }
}

impl AppState {
    pub fn new(config: Config, cache: Cache) -> Self {
        let tmdb = config
            .tmdb_token
            .clone()
            .map(|token| Arc::new(TmdbClient::new(token)) as Arc<dyn TmdbUpstream>);
        let igdb = config
            .igdb_client_id
            .clone()
            .zip(config.igdb_client_secret.clone())
            .map(|(client_id, client_secret)| {
                Arc::new(IgdbClient::new(client_id, client_secret)) as Arc<dyn IgdbUpstream>
            });

        Self::with_upstreams(config, cache, tmdb, igdb)
    }

    pub fn with_tmdb(config: Config, cache: Cache, tmdb: Option<Arc<dyn TmdbUpstream>>) -> Self {
        Self::with_upstreams(config, cache, tmdb, None)
    }

    pub fn with_upstreams(
        config: Config,
        cache: Cache,
        tmdb: Option<Arc<dyn TmdbUpstream>>,
        igdb: Option<Arc<dyn IgdbUpstream>>,
    ) -> Self {
        let notices = Arc::new(Notices::default());
        let source = |name, open_requests, spacing| {
            Arc::new(Source {
                throttle: Throttle::new(open_requests, spacing, QUEUE_WAIT),
                health: SourceHealth::new(name),
                notices: notices.clone(),
            })
        };

        Self {
            config: Arc::new(config),
            cache: Arc::new(cache),
            limiter: Arc::new(RateLimiter::new(CLIENT_LIMIT, CLIENT_WINDOW_SECONDS)),
            tmdb,
            igdb,
            in_flight: Arc::new(Coalescer::default()),
            tmdb_source: source("tmdb", TMDB_OPEN_REQUESTS, TMDB_SPACING),
            igdb_source: source("igdb", IGDB_OPEN_REQUESTS, IGDB_SPACING),
            notices,
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(health))
        .route("/v1/movies/search", get(search_movies))
        .route("/v1/movies/{id}", get(movie_details))
        .route("/v1/games/search", get(search_games))
        .route("/v1/games/{id}", get(game_details))
        .with_state(state)
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    tmdb: bool,
    igdb: bool,
    rejected: Vec<&'static str>,
}

async fn health(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    let rejected: Vec<&'static str> = [&state.tmdb_source, &state.igdb_source]
        .into_iter()
        .filter_map(|source| source.health.rejected())
        .collect();
    let (code, status) = if rejected.is_empty() {
        (StatusCode::OK, "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "credentials_rejected")
    };

    let answer = HealthResponse {
        status,
        version: env!("CARGO_PKG_VERSION"),
        tmdb: state.config.tmdb_configured(),
        igdb: state.config.igdb_configured(),
        rejected,
    };
    (code, Json(answer))
}

#[derive(Debug, Deserialize)]
struct SearchParams {
    q: String,
}

fn normalized_query(raw: &str) -> Option<String> {
    let query = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    (!query.is_empty() && query.chars().count() <= MAX_QUERY_CHARS).then_some(query)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_ID_DIGITS && id.chars().all(|c| c.is_ascii_digit())
}

async fn search_movies(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, RelayError> {
    let query = normalized_query(&params.q).ok_or(RelayError::BadRequest)?;
    let now = admit(&state, peer, &headers)?;
    let upstream = state.tmdb.clone();
    let source = state.tmdb_source.clone();

    cached(
        &state,
        format!("tmdb:search:{query}"),
        now,
        |_| SEARCH_TTL_SECONDS,
        async move {
            let upstream = upstream.ok_or(RelayError::NotConfigured)?;
            let results = source.ask(upstream.search(query)).await?;
            Ok(SearchResponse { results })
        },
    )
    .await
    .map(Json)
}

async fn movie_details(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Candidate>, RelayError> {
    if !valid_id(&id) {
        return Err(RelayError::BadRequest);
    }
    let now = admit(&state, peer, &headers)?;
    let today = date_of(now);
    let upstream = state.tmdb.clone();
    let source = state.tmdb_source.clone();

    cached(
        &state,
        format!("tmdb:movie:{DETAILS_VERSION}:{id}"),
        now,
        move |candidate| details_ttl(candidate, &today),
        async move {
            let upstream = upstream.ok_or(RelayError::NotConfigured)?;
            source.ask(upstream.details(id)).await
        },
    )
    .await
    .map(Json)
}

async fn search_games(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchResponse>, RelayError> {
    let query = normalized_query(&params.q).ok_or(RelayError::BadRequest)?;
    let now = admit(&state, peer, &headers)?;
    let upstream = state.igdb.clone();
    let source = state.igdb_source.clone();

    cached(
        &state,
        format!("igdb:search:{SEARCH_VERSION}:{query}"),
        now,
        |_| SEARCH_TTL_SECONDS,
        async move {
            let upstream = upstream.ok_or(RelayError::NotConfigured)?;
            let results = source.ask(upstream.search(query)).await?;
            Ok(SearchResponse { results })
        },
    )
    .await
    .map(Json)
}

async fn game_details(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Candidate>, RelayError> {
    if !valid_id(&id) {
        return Err(RelayError::BadRequest);
    }
    let now = admit(&state, peer, &headers)?;
    let today = date_of(now);
    let upstream = state.igdb.clone();
    let source = state.igdb_source.clone();

    cached(
        &state,
        format!("igdb:game:{DETAILS_VERSION}:{id}"),
        now,
        move |candidate| details_ttl(candidate, &today),
        async move {
            let upstream = upstream.ok_or(RelayError::NotConfigured)?;
            let game = source.ask(upstream.details(id.clone())).await?;
            let minutes = source.ask(upstream.time_to_beat(id)).await?;
            Ok(igdb::with_time(game, minutes))
        },
    )
    .await
    .map(Json)
}

fn date_of(now: i64) -> String {
    let seconds = u64::try_from(now).unwrap_or_default();

    log::date(UNIX_EPOCH + Duration::from_secs(seconds))
}

fn details_ttl(candidate: &Candidate, today: &str) -> i64 {
    let released = candidate
        .details
        .as_ref()
        .and_then(|details| details.release_date.as_deref());
    let unreleased = match released {
        Some(date) => date > today,
        None => candidate
            .release_year
            .is_none_or(|year| format!("{year:04}").as_str() > today.get(..4).unwrap_or(today)),
    };

    if unreleased {
        UNRELEASED_TTL_SECONDS
    } else {
        DETAILS_TTL_SECONDS
    }
}

async fn cached<T>(
    state: &AppState,
    key: String,
    now: i64,
    ttl_seconds: impl Fn(&T) -> i64 + Send + 'static,
    fetch: impl Future<Output = Result<T, RelayError>> + Send + 'static,
) -> Result<T, RelayError>
where
    T: Serialize + DeserializeOwned + Send + 'static,
{
    if let Some(body) = cache_get(state, &key, now).await
        && let Ok(value) = serde_json::from_str::<T>(&body)
    {
        return Ok(value);
    }

    let (cache, notices) = (state.cache.clone(), state.notices.clone());
    let stored_key = key.clone();
    let answer = state.in_flight.run(&key, async move {
        let value = fetch.await?;
        let body = serde_json::to_string(&value).map_err(|_| RelayError::Internal)?;
        let expires_at = now + ttl_seconds(&value);
        let stored = body.clone();
        let written = tokio::task::spawn_blocking(move || {
            cache.put(&stored_key, &stored, expires_at, now, MAX_CACHE_ENTRIES)
        });
        if let Ok(Err(error)) = written.await {
            notices.write(format!("cache write failed: {error}"), now);
        }
        Ok(body)
    });
    let body = tokio::time::timeout(ANSWER_WITHIN, answer)
        .await
        .map_err(|_| RelayError::UpstreamBusy)??;

    serde_json::from_str(&body).map_err(|_| RelayError::Internal)
}

async fn cache_get(state: &AppState, key: &str, now: i64) -> Option<String> {
    let cache = state.cache.clone();
    let key = key.to_owned();
    match tokio::task::spawn_blocking(move || cache.get(&key, now)).await {
        Ok(Ok(body)) => body,
        Ok(Err(error)) => {
            state
                .notices
                .write(format!("cache read failed: {error}"), now);
            None
        }
        Err(_) => None,
    }
}

fn admit(state: &AppState, peer: SocketAddr, headers: &HeaderMap) -> Result<i64, RelayError> {
    let now = crate::cache::now();
    if state
        .limiter
        .check(client_ip(peer, headers, state.config.trust_proxy), now)
    {
        Ok(now)
    } else {
        Err(RelayError::RateLimited)
    }
}

fn client_ip(peer: SocketAddr, headers: &HeaderMap, trust_proxy: bool) -> IpAddr {
    if trust_proxy
        && peer.ip().is_loopback()
        && let Some(value) = headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
        && let Some(client) = value
            .rsplit(',')
            .next()
            .and_then(|value| value.trim().parse::<IpAddr>().ok())
    {
        return client;
    }

    peer.ip()
}

#[cfg(test)]
mod tests {
    use super::{
        AppState, HealthResponse, MAX_QUERY_CHARS, SearchParams, client_ip, game_details, health,
        movie_details, normalized_query, search_games, search_movies,
    };
    use crate::cache::Cache;
    use crate::config::Config;
    use crate::error::RelayError;
    use crate::igdb::IgdbUpstream;
    use crate::tmdb::{TmdbUpstream, UpstreamResult};
    use axum::Json;
    use axum::extract::{ConnectInfo, Path, Query, State};
    use axum::http::HeaderMap;
    use loregalia_core::Error;
    use loregalia_core::providers::relay::SearchResponse;
    use loregalia_core::providers::{Candidate, Source};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::sync::{Arc, Mutex};

    fn config(values: &[(&str, &str)]) -> Config {
        let values: std::collections::HashMap<String, String> = values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Config::from_lookup(|name| values.get(name).cloned()).unwrap()
    }

    fn candidate() -> Candidate {
        Candidate {
            source: Source::Tmdb,
            external_id: "438631".to_owned(),
            title: "Dune".to_owned(),
            release_year: Some(2021),
            cover_url: Some("https://image.example/dune.jpg".to_owned()),
            details: None,
            edition: None,
        }
    }

    #[derive(Clone, Copy)]
    enum FakeError {
        Unauthorized,
    }

    struct FakeTmdb {
        searches: Mutex<usize>,
        details: Mutex<usize>,
        search_error: Option<FakeError>,
        detail_error: Option<FakeError>,
    }

    impl FakeTmdb {
        fn ok() -> Self {
            Self {
                searches: Mutex::new(0),
                details: Mutex::new(0),
                search_error: None,
                detail_error: None,
            }
        }

        fn with_search_error(error: FakeError) -> Self {
            Self {
                search_error: Some(error),
                ..Self::ok()
            }
        }
    }

    impl TmdbUpstream for FakeTmdb {
        fn search(&self, _query: String) -> UpstreamResult<Vec<Candidate>> {
            let mut calls = self.searches.lock().unwrap();
            *calls += 1;
            let error = self.search_error;
            Box::pin(async move {
                match error {
                    Some(FakeError::Unauthorized) => Err(Error::Unauthorized),
                    None => Ok(vec![candidate()]),
                }
            })
        }

        fn details(&self, _id: String) -> UpstreamResult<Candidate> {
            let mut calls = self.details.lock().unwrap();
            *calls += 1;
            let error = self.detail_error;
            Box::pin(async move {
                match error {
                    Some(FakeError::Unauthorized) => Err(Error::Unauthorized),
                    None => Ok(candidate()),
                }
            })
        }
    }

    fn state_with(tmdb: Option<Arc<dyn TmdbUpstream>>) -> AppState {
        AppState::with_tmdb(
            config(&[("TMDB_TOKEN", "token")]),
            Cache::open_in_memory().unwrap(),
            tmdb,
        )
    }

    fn peer() -> ConnectInfo<SocketAddr> {
        ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1234)))
    }

    async fn search(state: AppState, query: &str) -> Result<SearchResponse, RelayError> {
        search_movies(
            State(state),
            peer(),
            HeaderMap::new(),
            Query(SearchParams {
                q: query.to_owned(),
            }),
        )
        .await
        .map(|Json(response)| response)
    }

    async fn details(state: AppState, id: &str) -> Result<Candidate, RelayError> {
        movie_details(State(state), peer(), HeaderMap::new(), Path(id.to_owned()))
            .await
            .map(|Json(candidate)| candidate)
    }

    #[tokio::test]
    async fn health_reports_missing_sources() {
        let config = config(&[]);
        let state = AppState::new(config, Cache::open_in_memory().unwrap());
        let HealthResponse {
            status,
            version,
            tmdb,
            igdb,
            ..
        } = health(State(state)).await.1.0;

        assert_eq!(status, "ok");
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
        assert!(!tmdb);
        assert!(!igdb);
    }

    #[tokio::test]
    async fn health_reports_configured_sources() {
        let config = config(&[
            ("TMDB_TOKEN", "tmdb-secret"),
            ("IGDB_CLIENT_ID", "igdb-id"),
            ("IGDB_CLIENT_SECRET", "igdb-secret"),
        ]);
        let state = AppState::new(config, Cache::open_in_memory().unwrap());
        let HealthResponse { tmdb, igdb, .. } = health(State(state)).await.1.0;

        assert!(tmdb);
        assert!(igdb);
    }

    #[tokio::test]
    async fn search_returns_a_cached_result_and_calls_upstream_once() {
        let fake = Arc::new(FakeTmdb::ok());
        let state = state_with(Some(fake.clone()));

        assert_eq!(
            search(state.clone(), "dune").await.unwrap().results,
            vec![candidate()]
        );
        assert_eq!(
            search(state, "dune").await.unwrap().results,
            vec![candidate()]
        );
        assert_eq!(*fake.searches.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn details_returns_a_cached_candidate_and_calls_upstream_once() {
        let fake = Arc::new(FakeTmdb::ok());
        let state = state_with(Some(fake.clone()));

        assert_eq!(details(state.clone(), "438631").await.unwrap(), candidate());
        assert_eq!(details(state, "438631").await.unwrap(), candidate());
        assert_eq!(*fake.details.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn an_empty_query_is_rejected() {
        let state = state_with(Some(Arc::new(FakeTmdb::ok())));

        assert!(matches!(
            search(state, "   ").await,
            Err(RelayError::BadRequest)
        ));
    }

    #[tokio::test]
    async fn an_overlong_query_is_rejected() {
        let state = state_with(Some(Arc::new(FakeTmdb::ok())));
        let query = "a".repeat(MAX_QUERY_CHARS + 1);

        assert!(matches!(
            search(state, &query).await,
            Err(RelayError::BadRequest)
        ));
    }

    #[tokio::test]
    async fn an_unconfigured_relay_says_so() {
        let state = state_with(None);

        assert!(matches!(
            search(state, "dune").await,
            Err(RelayError::NotConfigured)
        ));
    }

    #[tokio::test]
    async fn an_invalid_movie_id_is_rejected() {
        let state = state_with(Some(Arc::new(FakeTmdb::ok())));

        assert!(matches!(
            details(state, "dune").await,
            Err(RelayError::BadRequest)
        ));
    }

    #[tokio::test]
    async fn an_upstream_failure_is_reported() {
        let state = state_with(Some(Arc::new(FakeTmdb::with_search_error(
            FakeError::Unauthorized,
        ))));

        assert!(matches!(
            search(state, "dune").await,
            Err(RelayError::UpstreamRejected)
        ));
    }

    #[tokio::test]
    async fn the_client_is_rate_limited() {
        let state = state_with(Some(Arc::new(FakeTmdb::ok())));
        for _ in 0..30 {
            let _ = search(state.clone(), "dune").await;
        }

        assert!(matches!(
            search(state, "dune").await,
            Err(RelayError::RateLimited)
        ));
    }

    #[test]
    fn a_proxy_header_is_used_only_when_trusted() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "203.0.113.7".parse().unwrap());
        let peer = SocketAddr::from(([127, 0, 0, 1], 1234));

        assert_eq!(
            client_ip(peer, &headers, true),
            IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7))
        );
        assert_eq!(client_ip(peer, &headers, false), peer.ip());
    }

    #[test]
    fn only_the_address_the_proxy_appended_is_trusted() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            "198.51.100.9, 203.0.113.7".parse().unwrap(),
        );
        let peer = SocketAddr::from(([127, 0, 0, 1], 1234));

        assert_eq!(
            client_ip(peer, &headers, true),
            IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7))
        );
    }

    #[test]
    fn a_malformed_proxy_header_falls_back_to_the_peer() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "not-an-address".parse().unwrap());
        let peer = SocketAddr::from(([127, 0, 0, 1], 1234));

        assert_eq!(client_ip(peer, &headers, true), peer.ip());
    }

    #[test]
    fn a_proxy_header_is_ignored_for_a_remote_peer() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "203.0.113.7".parse().unwrap());
        let peer = SocketAddr::from(([192, 0, 2, 1], 1234));

        assert_eq!(client_ip(peer, &headers, true), peer.ip());
    }

    fn game_candidate() -> Candidate {
        Candidate {
            source: Source::Igdb,
            external_id: "11737".to_owned(),
            title: "Outer Wilds".to_owned(),
            release_year: Some(2019),
            cover_url: Some(
                "https://images.igdb.com/igdb/image/upload/t_cover_big/co65ac.jpg".to_owned(),
            ),
            details: None,
            edition: None,
        }
    }

    struct FakeIgdb {
        searches: Mutex<usize>,
        details: Mutex<usize>,
        times: Mutex<usize>,
        times_fail: bool,
    }

    impl FakeIgdb {
        fn ok() -> Self {
            Self {
                searches: Mutex::new(0),
                details: Mutex::new(0),
                times: Mutex::new(0),
                times_fail: false,
            }
        }
    }

    impl IgdbUpstream for FakeIgdb {
        fn search(&self, _query: String) -> UpstreamResult<Vec<Candidate>> {
            let mut calls = self.searches.lock().unwrap();
            *calls += 1;
            Box::pin(async move { Ok(vec![game_candidate()]) })
        }

        fn details(&self, _id: String) -> UpstreamResult<Candidate> {
            let mut calls = self.details.lock().unwrap();
            *calls += 1;
            Box::pin(async move { Ok(game_candidate()) })
        }

        fn time_to_beat(&self, _id: String) -> UpstreamResult<Option<u32>> {
            let mut calls = self.times.lock().unwrap();
            *calls += 1;
            let failed = self.times_fail;
            Box::pin(async move {
                if failed {
                    Err(Error::RateLimited)
                } else {
                    Ok(Some(1_310))
                }
            })
        }
    }

    fn state_with_igdb(igdb: Option<Arc<dyn IgdbUpstream>>) -> AppState {
        AppState::with_upstreams(
            config(&[("IGDB_CLIENT_ID", "id"), ("IGDB_CLIENT_SECRET", "secret")]),
            Cache::open_in_memory().unwrap(),
            None,
            igdb,
        )
    }

    async fn game_search(state: AppState, query: &str) -> Result<SearchResponse, RelayError> {
        search_games(
            State(state),
            peer(),
            HeaderMap::new(),
            Query(SearchParams {
                q: query.to_owned(),
            }),
        )
        .await
        .map(|Json(response)| response)
    }

    async fn game_detail(state: AppState, id: &str) -> Result<Candidate, RelayError> {
        game_details(State(state), peer(), HeaderMap::new(), Path(id.to_owned()))
            .await
            .map(|Json(candidate)| candidate)
    }

    #[tokio::test]
    async fn a_game_search_returns_a_cached_result_and_calls_upstream_once() {
        let fake = Arc::new(FakeIgdb::ok());
        let state = state_with_igdb(Some(fake.clone()));

        assert_eq!(
            game_search(state.clone(), "outer wilds")
                .await
                .unwrap()
                .results,
            vec![game_candidate()]
        );
        assert_eq!(
            game_search(state, "outer wilds").await.unwrap().results,
            vec![game_candidate()]
        );
        assert_eq!(*fake.searches.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_game_details_returns_a_cached_candidate_and_calls_upstream_once() {
        let fake = Arc::new(FakeIgdb::ok());
        let state = state_with_igdb(Some(fake.clone()));

        assert_eq!(
            game_detail(state.clone(), "11737").await.unwrap(),
            timed_game()
        );
        assert_eq!(game_detail(state, "11737").await.unwrap(), timed_game());
        assert_eq!(*fake.details.lock().unwrap(), 1);
        assert_eq!(*fake.times.lock().unwrap(), 1);
    }

    fn timed_game() -> Candidate {
        loregalia_core::providers::igdb::with_time(game_candidate(), Some(1_310))
    }

    #[tokio::test]
    async fn game_details_cached_before_details_existed_are_fetched_again() {
        let fake = Arc::new(FakeIgdb::ok());
        let state = state_with_igdb(Some(fake.clone()));
        let old = serde_json::to_string(&game_candidate()).unwrap();
        let now = crate::cache::now();
        state
            .cache
            .put("igdb:game:11737", &old, now + 1_000, now, 100)
            .unwrap();

        assert_eq!(game_detail(state, "11737").await.unwrap(), timed_game());
        assert_eq!(*fake.details.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_game_without_its_play_time_is_not_cached() {
        let fake = Arc::new(FakeIgdb {
            times_fail: true,
            ..FakeIgdb::ok()
        });
        let state = state_with_igdb(Some(fake.clone()));

        assert!(game_detail(state.clone(), "11737").await.is_err());
        assert!(game_detail(state, "11737").await.is_err());
        assert_eq!(*fake.details.lock().unwrap(), 2);
    }

    #[tokio::test]
    async fn an_unconfigured_game_relay_says_so() {
        let state = state_with_igdb(None);

        assert!(matches!(
            game_search(state, "outer wilds").await,
            Err(RelayError::NotConfigured)
        ));
    }

    #[tokio::test]
    async fn an_invalid_game_id_is_rejected() {
        let state = state_with_igdb(Some(Arc::new(FakeIgdb::ok())));

        assert!(matches!(
            game_detail(state, "outer wilds").await,
            Err(RelayError::BadRequest)
        ));
    }

    struct SlowTmdb {
        searches: Mutex<usize>,
        results: Vec<Candidate>,
    }

    impl TmdbUpstream for SlowTmdb {
        fn search(&self, _query: String) -> UpstreamResult<Vec<Candidate>> {
            *self.searches.lock().unwrap() += 1;
            let results = self.results.clone();
            Box::pin(async move {
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                Ok(results)
            })
        }

        fn details(&self, _id: String) -> UpstreamResult<Candidate> {
            Box::pin(async move { Ok(candidate()) })
        }
    }

    #[tokio::test]
    async fn spellings_of_one_search_share_a_cache_entry() {
        let fake = Arc::new(FakeTmdb::ok());
        let state = state_with(Some(fake.clone()));

        search(state.clone(), "Dune  Part Two").await.unwrap();
        search(state.clone(), "  dune part two ").await.unwrap();
        search(state, "DUNE PART TWO").await.unwrap();

        assert_eq!(*fake.searches.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn simultaneous_identical_searches_call_upstream_once() {
        let fake = Arc::new(SlowTmdb {
            searches: Mutex::new(0),
            results: vec![candidate()],
        });
        let state = state_with(Some(fake.clone()));

        let tasks: Vec<_> = (0..5)
            .map(|_| {
                let state = state.clone();
                tokio::spawn(async move { search(state, "dune").await })
            })
            .collect();
        for task in tasks {
            assert_eq!(task.await.unwrap().unwrap().results, vec![candidate()]);
        }

        assert_eq!(*fake.searches.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_search_with_no_results_is_cached_too() {
        let fake = Arc::new(SlowTmdb {
            searches: Mutex::new(0),
            results: Vec::new(),
        });
        let state = state_with(Some(fake.clone()));

        assert!(
            search(state.clone(), "qwxyz")
                .await
                .unwrap()
                .results
                .is_empty()
        );
        assert!(search(state, "qwxyz").await.unwrap().results.is_empty());

        assert_eq!(*fake.searches.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_failed_search_is_not_cached() {
        let fake = Arc::new(FakeTmdb::with_search_error(FakeError::Unauthorized));
        let state = state_with(Some(fake.clone()));

        assert!(search(state.clone(), "dune").await.is_err());
        assert!(search(state, "dune").await.is_err());

        assert_eq!(*fake.searches.lock().unwrap(), 2);
    }

    #[test]
    fn queries_are_normalized_and_bounded() {
        assert_eq!(
            normalized_query("  Outer   Wilds "),
            Some("outer wilds".to_owned())
        );
        assert_eq!(normalized_query("   "), None);
        assert_eq!(normalized_query(&"a".repeat(MAX_QUERY_CHARS + 1)), None);
    }

    #[tokio::test]
    async fn game_searches_cached_before_ranking_existed_are_fetched_again() {
        let fake = Arc::new(FakeIgdb::ok());
        let state = state_with_igdb(Some(fake.clone()));
        let now = crate::cache::now();
        state
            .cache
            .put(
                "igdb:search:outer wilds",
                r#"{"results":[]}"#,
                now + 1_000,
                now,
                100,
            )
            .unwrap();

        let found = game_search(state, "outer wilds").await.unwrap();
        assert_eq!(found.results, vec![game_candidate()]);
        assert_eq!(*fake.searches.lock().unwrap(), 1);
    }

    #[test]
    fn unreleased_titles_are_kept_for_a_shorter_time() {
        let candidate = |date: Option<&str>, year| Candidate {
            release_year: year,
            details: Some(loregalia_core::details::Details {
                release_date: date.map(str::to_owned),
                ..Default::default()
            }),
            ..candidate()
        };
        let ttl = |date, year| super::details_ttl(&candidate(date, year), "2026-11-25");

        assert_eq!(ttl(Some("2027-07-09"), Some(2027)), 3 * 86_400);
        assert_eq!(ttl(None, None), 3 * 86_400);
        assert_eq!(ttl(None, Some(2027)), 3 * 86_400);
        assert_eq!(ttl(None, Some(2026)), 30 * 86_400);
        assert_eq!(ttl(Some("2021-09-15"), Some(2021)), 30 * 86_400);
        assert_eq!(ttl(None, Some(2021)), 30 * 86_400);
        assert_eq!(super::date_of(1_795_564_800), "2026-11-25");
    }

    #[tokio::test]
    async fn a_broken_cache_does_not_fail_the_request() {
        let cache = Cache::open_in_memory().unwrap();
        cache.drop_table_for_test();
        let state = AppState::with_tmdb(
            config(&[("TMDB_TOKEN", "token")]),
            cache,
            Some(Arc::new(FakeTmdb::ok())),
        );

        assert_eq!(
            search(state, "dune").await.unwrap().results,
            vec![candidate()]
        );
    }

    struct LingeringTmdb;

    impl TmdbUpstream for LingeringTmdb {
        fn search(&self, _query: String) -> UpstreamResult<Vec<Candidate>> {
            Box::pin(async {
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                Ok(vec![candidate()])
            })
        }

        fn details(&self, _id: String) -> UpstreamResult<Candidate> {
            Box::pin(async { Ok(candidate()) })
        }
    }

    #[tokio::test]
    async fn an_answer_is_cached_even_when_the_app_stopped_waiting() {
        let state = state_with(Some(Arc::new(LingeringTmdb)));
        let gave_up = tokio::time::timeout(
            std::time::Duration::from_millis(5),
            search(state.clone(), "dune"),
        )
        .await;
        assert!(gave_up.is_err());

        for _ in 0..100 {
            if state.cache.count().unwrap() == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        assert_eq!(state.cache.count().unwrap(), 1);
    }

    async fn serve(state: AppState) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = super::router(state).into_make_service_with_connect_info::<SocketAddr>();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        format!("http://{address}")
    }

    async fn call<T: Send + 'static>(
        base: &str,
        request: impl FnOnce(&str) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Error> {
        let base = base.to_owned();
        tokio::task::spawn_blocking(move || request(&base))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn the_apps_own_client_understands_every_route() {
        use loregalia_core::providers::relay;
        let base = serve(AppState::with_upstreams(
            config(&[]),
            Cache::open_in_memory().unwrap(),
            Some(Arc::new(FakeTmdb::ok())),
            Some(Arc::new(FakeIgdb::ok())),
        ))
        .await;

        let movies = call(&base, |base| relay::search_movies(base, "dune & co")).await;
        assert_eq!(movies.unwrap(), vec![candidate()]);
        let movie = call(&base, |base| relay::movie_details(base, "438631")).await;
        assert_eq!(movie.unwrap(), candidate());
        let games = call(&base, |base| relay::search_games(base, "outer wilds")).await;
        assert_eq!(games.unwrap(), vec![game_candidate()]);
        let game = call(&base, |base| relay::game_details(base, "11737")).await;
        assert_eq!(game.unwrap().title, "Outer Wilds");
    }

    struct EmptyTmdb;

    impl TmdbUpstream for EmptyTmdb {
        fn search(&self, _query: String) -> UpstreamResult<Vec<Candidate>> {
            Box::pin(async { Err(Error::Unauthorized) })
        }

        fn details(&self, _id: String) -> UpstreamResult<Candidate> {
            Box::pin(async { Err(Error::HttpStatus { code: 404 }) })
        }
    }

    #[tokio::test]
    async fn the_app_tells_a_missing_movie_from_a_missing_route_and_from_no_game_source() {
        use loregalia_core::providers::relay;
        let base = serve(state_with(Some(Arc::new(EmptyTmdb)))).await;

        let missing = call(&base, |base| relay::movie_details(base, "1")).await;
        assert!(matches!(missing, Err(Error::HttpStatus { code: 404 })));
        let nowhere = call(&base, |base| {
            relay::movie_details(&format!("{base}/old"), "1")
        })
        .await;
        assert!(matches!(nowhere, Err(Error::RelayUnavailable)));
        let games = call(&base, |base| relay::search_games(base, "zelda")).await;
        assert!(matches!(games, Err(Error::RelayUnavailable)));
    }

    #[tokio::test]
    async fn health_says_when_a_source_rejects_the_relays_key() {
        let state = state_with(Some(Arc::new(EmptyTmdb)));
        assert_eq!(
            health(State(state.clone())).await.0,
            axum::http::StatusCode::OK
        );

        assert!(search(state.clone(), "dune").await.is_err());

        let (code, Json(answer)) = health(State(state)).await;
        assert_eq!(code, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(answer.status, "credentials_rejected");
        assert_eq!(answer.rejected, ["tmdb"]);
    }
}
