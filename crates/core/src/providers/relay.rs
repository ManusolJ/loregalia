use super::Candidate;
use crate::http;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const NOT_FOUND: &str = "not_found";
pub const LOCAL_RELAY_URL: &str = "http://127.0.0.1:8080";

pub fn base_url() -> &'static str {
    option_env!("LOREGALIA_RELAY_URL").unwrap_or(LOCAL_RELAY_URL)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SearchResponse {
    pub results: Vec<Candidate>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

pub fn search_movies(base_url: &str, query: &str) -> Result<Vec<Candidate>> {
    search_movies_at(base_url, query, http::TIMEOUT)
}

pub fn movie_details(base_url: &str, id: &str) -> Result<Candidate> {
    movie_details_at(base_url, id, http::TIMEOUT)
}

fn search_movies_at(base_url: &str, query: &str, timeout: Duration) -> Result<Vec<Candidate>> {
    let body = get(
        &format!("{base_url}/v1/movies/search"),
        &[("q", query)],
        timeout,
    )?;
    let response: SearchResponse = serde_json::from_str(&body)?;

    Ok(response.results)
}

fn movie_details_at(base_url: &str, id: &str, timeout: Duration) -> Result<Candidate> {
    let body = get(&format!("{base_url}/v1/movies/{id}"), &[], timeout)?;

    serde_json::from_str(&body).map_err(Error::from)
}

pub fn search_games(base_url: &str, query: &str) -> Result<Vec<Candidate>> {
    search_games_at(base_url, query, http::TIMEOUT)
}

pub fn game_details(base_url: &str, id: &str) -> Result<Candidate> {
    game_details_at(base_url, id, http::TIMEOUT)
}

fn search_games_at(base_url: &str, query: &str, timeout: Duration) -> Result<Vec<Candidate>> {
    let body = get(
        &format!("{base_url}/v1/games/search"),
        &[("q", query)],
        timeout,
    )?;
    let response: SearchResponse = serde_json::from_str(&body)?;

    Ok(response.results)
}

fn game_details_at(base_url: &str, id: &str, timeout: Duration) -> Result<Candidate> {
    let body = get(&format!("{base_url}/v1/games/{id}"), &[], timeout)?;

    serde_json::from_str(&body).map_err(Error::from)
}

fn get(url: &str, query: &[(&str, &str)], timeout: Duration) -> Result<String> {
    let answer = http::get_answer(url, query, timeout)?;
    match answer.status {
        200..=299 => Ok(answer.body),
        404 if !says_not_found(&answer.body) => Err(Error::RelayUnavailable),
        502..=504 => Err(Error::RelayUnavailable),
        code => Err(http::status_error(code)),
    }
}

fn says_not_found(body: &str) -> bool {
    serde_json::from_str::<ErrorResponse>(body).is_ok_and(|answer| answer.error == NOT_FOUND)
}

#[cfg(test)]
mod tests {
    use super::{
        Error, LOCAL_RELAY_URL, SearchResponse, base_url, game_details_at, movie_details_at,
        search_games_at, search_movies_at,
    };
    use crate::http::test_server::{TEST_TIMEOUT, serve};
    use crate::providers::{Candidate, Source};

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

    #[test]
    fn the_relay_url_has_a_usable_default() {
        assert!(LOCAL_RELAY_URL.starts_with("http://"));
        assert!(base_url().starts_with("http"));
    }

    #[test]
    fn a_search_response_round_trips() {
        let response = SearchResponse {
            results: vec![candidate()],
        };

        let json = serde_json::to_string(&response).unwrap();
        assert_eq!(
            serde_json::from_str::<SearchResponse>(&json).unwrap(),
            response
        );
    }

    #[test]
    fn an_error_response_round_trips() {
        let response = super::ErrorResponse {
            error: "rate_limited".to_owned(),
        };

        let json = serde_json::to_string(&response).unwrap();
        assert_eq!(
            serde_json::from_str::<super::ErrorResponse>(&json).unwrap(),
            response
        );
    }

    #[test]
    fn search_reads_relay_results() {
        let body = serde_json::to_string(&SearchResponse {
            results: vec![candidate()],
        })
        .unwrap();
        let base = serve("200 OK", body.as_bytes());

        assert_eq!(
            search_movies_at(&base, "dune", TEST_TIMEOUT).unwrap(),
            vec![candidate()]
        );
    }

    #[test]
    fn details_reads_a_candidate() {
        let body = serde_json::to_string(&candidate()).unwrap();
        let base = serve("200 OK", body.as_bytes());

        assert_eq!(
            movie_details_at(&base, "438631", TEST_TIMEOUT).unwrap(),
            candidate()
        );
    }

    #[test]
    fn a_missing_relay_is_unavailable() {
        let base = serve("503 Service Unavailable", b"");

        let error = search_movies_at(&base, "dune", TEST_TIMEOUT).unwrap_err();

        assert!(matches!(error, Error::RelayUnavailable));
    }

    #[test]
    fn a_rate_limited_relay_is_rate_limited() {
        let base = serve("429 Too Many Requests", b"");

        let error = search_movies_at(&base, "dune", TEST_TIMEOUT).unwrap_err();

        assert!(matches!(error, Error::RateLimited));
    }

    #[test]
    fn a_missing_movie_keeps_its_status() {
        let base = serve("404 Not Found", br#"{"error":"not_found"}"#);

        let error = movie_details_at(&base, "1", TEST_TIMEOUT).unwrap_err();

        assert!(matches!(error, Error::HttpStatus { code: 404 }));
    }

    #[test]
    fn a_404_that_is_not_the_relays_own_means_it_is_unavailable() {
        for body in ["", "<html>404</html>", r#"{"error":"bad_request"}"#] {
            let base = serve("404 Not Found", body.as_bytes());

            let error = game_details_at(&base, "1", TEST_TIMEOUT).unwrap_err();

            assert!(matches!(error, Error::RelayUnavailable), "{body}");
        }
    }

    #[test]
    fn invalid_relay_json_is_an_error() {
        let base = serve("200 OK", b"{");

        assert!(matches!(
            movie_details_at(&base, "1", TEST_TIMEOUT),
            Err(Error::Json(_))
        ));
    }

    #[test]
    fn a_game_search_reads_relay_results() {
        let game = Candidate {
            source: Source::Igdb,
            external_id: "11737".to_owned(),
            title: "Outer Wilds".to_owned(),
            release_year: Some(2019),
            cover_url: None,
            details: None,
            edition: None,
        };
        let body = serde_json::to_string(&SearchResponse {
            results: vec![game.clone()],
        })
        .unwrap();
        let base = serve("200 OK", body.as_bytes());

        assert_eq!(
            search_games_at(&base, "outer wilds", TEST_TIMEOUT).unwrap(),
            vec![game]
        );
    }

    #[test]
    fn a_game_details_reads_a_candidate() {
        let game = Candidate {
            source: Source::Igdb,
            external_id: "11737".to_owned(),
            title: "Outer Wilds".to_owned(),
            release_year: Some(2019),
            cover_url: None,
            details: None,
            edition: None,
        };
        let body = serde_json::to_string(&game).unwrap();
        let base = serve("200 OK", body.as_bytes());

        assert_eq!(game_details_at(&base, "11737", TEST_TIMEOUT).unwrap(), game);
    }
}
