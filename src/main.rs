use std::{
    collections::HashMap,
    env,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use tagtime::{Action, ApiError, AuthRequest, Dashboard, Session, http_client, parse_origin};
use tokio::sync::RwLock;
use uuid::Uuid;

const SESSION_COOKIE: &str = "tagtime_session";
const SESSION_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Clone)]
struct App {
    client: Client,
    allowed_origin: Option<Url>,
    sessions: Arc<RwLock<HashMap<Uuid, Arc<WebSession>>>>,
}

struct WebSession {
    session: Session,
    expires: Instant,
}

impl App {
    async fn session(&self, headers: &HeaderMap) -> Result<Arc<WebSession>, ApiError> {
        let id = session_id(headers).ok_or_else(ApiError::unauthorized)?;
        self.sessions
            .read()
            .await
            .get(&id)
            .filter(|session| session.expires > Instant::now())
            .cloned()
            .ok_or_else(ApiError::unauthorized)
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = env::var("TAGTIME_BIND").unwrap_or_else(|_| "127.0.0.1:3000".to_owned());
    let allowed_origin = env::var("TAGTIME_SUPABASE_ORIGIN")
        .ok()
        .map(|raw| parse_origin(&raw))
        .transpose()
        .map_err(|error| std::io::Error::other(error.message))?;
    let state = App {
        client: http_client()?,
        allowed_origin,
        sessions: Arc::default(),
    };
    let app = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/tagtime.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../assets/tagtime.png").as_slice(),
                )
            }),
        )
        .route(
            "/app.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../web/app.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route("/api/auth", post(authenticate))
        .route("/api/logout", post(logout))
        .route("/api/dashboard", get(dashboard))
        .route("/api/action", post(action))
        .with_state(state)
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn(response_headers));
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("Tagtime · http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn response_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    headers.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        "default-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
            .parse()
            .unwrap(),
    );
    response
}

async fn authenticate(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<AuthRequest>,
) -> Result<Response, ApiError> {
    let Some(session) =
        Session::authenticate(&app.client, app.allowed_origin.as_ref(), input).await?
    else {
        return Ok(Json(json!({ "confirmation_required": true })).into_response());
    };
    let email = session.email.clone();

    let id = Uuid::new_v4();
    let mut sessions = app.sessions.write().await;
    sessions.retain(|_, session| session.expires > Instant::now());
    if let Some(old_id) = session_id(&headers) {
        sessions.remove(&old_id);
    }
    sessions.insert(
        id,
        Arc::new(WebSession {
            session,
            expires: Instant::now() + SESSION_LIFETIME,
        }),
    );
    Ok((
        cookie(&headers, &id.to_string(), SESSION_LIFETIME.as_secs()),
        Json(json!({ "email": email })),
    )
        .into_response())
}

async fn logout(
    State(app): State<App>,
    headers: HeaderMap,
    Json(_): Json<Value>,
) -> impl IntoResponse {
    if let Some(id) = session_id(&headers) {
        let session = app.sessions.write().await.remove(&id);
        if let Some(session) = session {
            session.session.logout().await;
        }
    }
    (cookie(&headers, "", 0), StatusCode::NO_CONTENT)
}

fn session_id(headers: &HeaderMap) -> Option<Uuid> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(name, value)| {
            (name == SESSION_COOKIE)
                .then(|| Uuid::parse_str(value).ok())
                .flatten()
        })
}

fn cookie(headers: &HeaderMap, value: &str, max_age: u64) -> [(header::HeaderName, String); 1] {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let local = host
        .parse::<axum::http::uri::Authority>()
        .is_ok_and(|host| matches!(host.host(), "localhost" | "127.0.0.1" | "[::1]"));
    let secure = if local { "" } else { "; Secure" };
    [(
        header::SET_COOKIE,
        format!(
            "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}"
        ),
    )]
}

#[derive(Deserialize)]
struct HistoryPage {
    #[serde(default)]
    page: usize,
}

async fn dashboard(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<HistoryPage>,
) -> Result<Json<Dashboard>, ApiError> {
    let session = app.session(&headers).await?;
    Ok(Json(session.session.dashboard(query.page).await?))
}

async fn action(
    State(app): State<App>,
    headers: HeaderMap,
    Json(action): Json<Action>,
) -> Result<StatusCode, ApiError> {
    let session = app.session(&headers).await?;
    session.session.apply(action).await?;
    Ok(StatusCode::NO_CONTENT)
}
