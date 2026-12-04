//! `POST /api/client-errors`: a **Client error report** from a player's
//! browser, logged under the **Report limit** (plan observability D5, D6).
//! The body mirrors `client/src/net/errorReport.ts` by hand.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, FromRequest, Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Extension, Router,
};

use crate::{metrics::ReportOutcome, AppState};

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/client-errors", post(report))
        .layer(DefaultBodyLimit::max(32 * 1024))
}

/// Bodies over this are refused as invalid (D6: JSON escaping of a full
/// report with non-ASCII text can pass 8 KiB, so 16).
const MAX_BODY: usize = 16 * 1024;
/// Field limits, in characters (D5, D6).
const MESSAGE_MAX: usize = 500;
const STACK_MAX: usize = 4000;
const STACK_LINES: usize = 20;
const SHORT_MAX: usize = 100;

/// The report body; mirrored by hand in `client/src/net/errorReport.ts`.
#[derive(serde::Deserialize)]
struct Report {
    kind: Kind,
    message: String,
    stack: String,
    build: String,
    path: String,
}

#[derive(serde::Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Error,
    Rejection,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Error => "error",
            Kind::Rejection => "rejection",
        }
    }
}

/// `text` without control characters (newlines kept when `lines`), cut to
/// `max` characters.
fn clean(text: &str, max: usize, lines: bool) -> String {
    text.chars()
        .filter(|c| !c.is_control() || (lines && *c == '\n'))
        .take(max)
        .collect()
}

/// Limit, then size, then shape (D6): every request spends budget.
async fn report(
    State(state): State<Arc<AppState>>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    req: Request,
) -> Response {
    // `main` serves with connect info, so a missing peer only happens in
    // tests: they share one bucket.
    let peer = peer.map_or(
        std::net::IpAddr::from([0, 0, 0, 0]),
        |Extension(ConnectInfo(a))| a.ip(),
    );
    let ip = crate::services::throttle::client_ip(peer, &state.trusted_proxies, &headers);
    if let Err(left) = state.report_limit.check(ip, std::time::Instant::now()) {
        state.metrics.client_error(ReportOutcome::Limited);
        let secs = left.as_secs_f64().ceil().max(1.0) as u64;
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, secs.to_string())],
        )
            .into_response();
    }
    let body = match axum::body::Bytes::from_request(req, &state).await {
        Ok(b) => b,
        // Over the route's limit: axum's own answer (413), not counted.
        Err(rejection) => return rejection.into_response(),
    };
    let report = (body.len() <= MAX_BODY)
        .then(|| serde_json::from_slice::<Report>(&body).ok())
        .flatten();
    let Some(r) = report else {
        state.metrics.client_error(ReportOutcome::Invalid);
        return StatusCode::BAD_REQUEST.into_response();
    };
    let stack: String = r
        .stack
        .lines()
        .take(STACK_LINES)
        .collect::<Vec<_>>()
        .join("\n");
    tracing::warn!(
        target: "client_error",
        kind = r.kind.as_str(),
        build = clean(&r.build, SHORT_MAX, false),
        path = clean(&r.path, SHORT_MAX, false),
        message = clean(&r.message, MESSAGE_MAX, false),
        stack = clean(&stack, STACK_MAX, true),
        "client error"
    );
    state.metrics.client_error(ReportOutcome::Logged);
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        metrics::{Metrics, ReportOutcome},
        services::matchmaking::Matchmaker,
        storage::Storage,
    };
    use axum::body::Body;
    use std::sync::Mutex;
    use tower::ServiceExt;

    fn state(trusted: &[&str]) -> Arc<AppState> {
        Arc::new(AppState {
            socket_limits: Default::default(),
            shutdown: Default::default(),
            metrics: Metrics::default(),
            trusted_proxies: trusted.iter().map(|t| t.parse().unwrap()).collect(),
            report_limit: Default::default(),
            throttle: None,
            matchmaker: Matchmaker::new(Storage::none()),
            storage: Storage::none(),
            accounts: None,
            sessions: None,
            history: None,
        })
    }

    fn valid() -> serde_json::Value {
        serde_json::json!({
            "kind": "error",
            "message": "boom",
            "stack": "at a\nat b",
            "build": "abc",
            "path": "/",
        })
    }

    /// Post `body` from `peer` (with an optional `X-Forwarded-For`).
    async fn post_from(
        state: &Arc<AppState>,
        peer: &str,
        xff: Option<&str>,
        body: Vec<u8>,
    ) -> Response {
        let mut req = Request::post("/api/client-errors")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        if let Some(x) = xff {
            req.headers_mut()
                .insert("x-forwarded-for", x.parse().unwrap());
        }
        let addr: SocketAddr = format!("{peer}:5000").parse().unwrap();
        req.extensions_mut().insert(ConnectInfo(addr));
        routes()
            .with_state(state.clone())
            .oneshot(req)
            .await
            .unwrap()
    }

    async fn post_json(state: &Arc<AppState>, peer: &str, v: &serde_json::Value) -> StatusCode {
        post_from(state, peer, None, serde_json::to_vec(v).unwrap())
            .await
            .status()
    }

    /// A `tracing` subscriber writing to a buffer, as this thread's default.
    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
        type Writer = Captured;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    impl Captured {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    fn capture() -> (Captured, tracing::subscriber::DefaultGuard) {
        let out = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(out.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        (out, guard)
    }

    // E1
    #[tokio::test]
    async fn a_valid_report_is_logged() {
        let (out, _guard) = capture();
        let s = state(&[]);
        assert_eq!(
            post_json(&s, "10.0.0.1", &valid()).await,
            StatusCode::NO_CONTENT
        );
        assert_eq!(s.metrics.client_errors(ReportOutcome::Logged), 1);
        let log = out.text();
        for part in [
            "client_error",
            "boom",
            "abc",
            "kind=\"error\"",
            "path=\"/\"",
        ] {
            assert!(log.contains(part), "{part} missing in {log}");
        }
    }

    // E2
    #[tokio::test]
    async fn fields_are_trimmed_and_cleaned_on_the_server() {
        let (out, _guard) = capture();
        let s = state(&[]);
        let mut v = valid();
        v["message"] =
            serde_json::Value::String(format!("{}\u{7}{}", "x".repeat(600), "y".repeat(400)));
        assert_eq!(post_json(&s, "10.0.0.1", &v).await, StatusCode::NO_CONTENT);
        let log = out.text();
        assert!(log.contains(&"x".repeat(500)), "{log}");
        assert!(!log.contains(&"x".repeat(501)));
        assert!(!log.contains('\u{7}'));
    }

    // E2: a long stack logs its first 20 lines.
    #[tokio::test]
    async fn a_long_stack_logs_twenty_lines() {
        let (out, _guard) = capture();
        let s = state(&[]);
        let mut v = valid();
        let stack: Vec<String> = (0..30).map(|i| format!("frame{i:02}")).collect();
        v["stack"] = stack.join("\r\n").into();
        assert_eq!(post_json(&s, "10.0.0.9", &v).await, StatusCode::NO_CONTENT);
        let log = out.text();
        assert!(log.contains("frame19"), "{log}");
        assert!(!log.contains("frame20"), "{log}");
    }

    // E3, E9
    #[tokio::test]
    async fn bad_reports_are_refused_and_counted() {
        let s = state(&[]);
        let mut unknown = valid();
        unknown["kind"] = "crash".into();
        let mut missing = valid();
        missing.as_object_mut().unwrap().remove("stack");
        for v in [unknown, missing] {
            assert_eq!(post_json(&s, "10.0.0.2", &v).await, StatusCode::BAD_REQUEST);
        }
        let junk = post_from(&s, "10.0.0.3", None, b"{not json".to_vec()).await;
        assert_eq!(junk.status(), StatusCode::BAD_REQUEST);
        let big = post_from(&s, "10.0.0.4", None, vec![b' '; 17 * 1024]).await;
        assert_eq!(big.status(), StatusCode::BAD_REQUEST);
        assert_eq!(s.metrics.client_errors(ReportOutcome::Invalid), 4);
        let huge = post_from(&s, "10.0.0.5", None, vec![b' '; 40 * 1024]).await;
        assert_eq!(huge.status(), StatusCode::PAYLOAD_TOO_LARGE);
        // Exactly 16 KiB is read: a valid report padded to that size.
        let mut padded = serde_json::to_vec(&valid()).unwrap();
        padded.resize(16 * 1024, b' ');
        assert_eq!(
            post_from(&s, "10.0.0.6", None, padded.clone())
                .await
                .status(),
            StatusCode::NO_CONTENT
        );
        padded.push(b' ');
        assert_eq!(
            post_from(&s, "10.0.0.6", None, padded).await.status(),
            StatusCode::BAD_REQUEST
        );
    }

    // E4 (route), E7: invalid ones spend the budget too; the 11th is refused.
    #[tokio::test]
    async fn the_report_limit_applies_to_every_post() {
        let (out, _guard) = capture();
        let s = state(&[]);
        for _ in 0..10 {
            post_from(&s, "10.0.0.7", None, b"nope".to_vec()).await;
        }
        let refused = post_from(&s, "10.0.0.7", None, serde_json::to_vec(&valid()).unwrap()).await;
        assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);
        let wait: u64 = refused.headers()[header::RETRY_AFTER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=60).contains(&wait), "{wait}");
        assert_eq!(s.metrics.client_errors(ReportOutcome::Limited), 1);
        assert!(
            !out.text().contains("client_error"),
            "a limited report was logged"
        );
    }

    // E6
    #[tokio::test]
    async fn behind_a_trusted_proxy_clients_are_limited_apart() {
        let s = state(&["10.1.0.0/16"]);
        let body = || serde_json::to_vec(&valid()).unwrap();
        for _ in 0..10 {
            post_from(&s, "10.1.0.1", Some("203.0.113.1"), body()).await;
        }
        let other = post_from(&s, "10.1.0.1", Some("203.0.113.2"), body()).await;
        assert_eq!(other.status(), StatusCode::NO_CONTENT);
        // From an untrusted peer the header is ignored: one bucket for the peer.
        let u = state(&[]);
        for i in 0..10 {
            post_from(&u, "10.2.0.1", Some(&format!("203.0.113.{i}")), body()).await;
        }
        let same = post_from(&u, "10.2.0.1", Some("203.0.113.99"), body()).await;
        assert_eq!(same.status(), StatusCode::TOO_MANY_REQUESTS);
    }
}
