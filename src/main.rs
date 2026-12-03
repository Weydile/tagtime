mod supabase;

use std::{
    collections::HashMap,
    env,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use supabase::{Supabase, Tokens};
use tokio::sync::{Mutex, RwLock};
use uuid::Uuid;

const SESSION_COOKIE: &str = "tagtime_session";
const SESSION_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const HISTORY_SIZE: usize = 20;

#[derive(Clone)]
struct App {
    client: Client,
    allowed_origin: Option<Url>,
    sessions: Arc<RwLock<HashMap<Uuid, Arc<Session>>>>,
}

struct Session {
    db: Supabase,
    email: String,
    expires: Instant,
    auth: Mutex<SessionAuth>,
}

struct SessionAuth {
    tokens: Tokens,
    refresh_at: Instant,
    revoked: bool,
}

impl SessionAuth {
    fn new(tokens: Tokens) -> Self {
        let refresh_at = Instant::now()
            + Duration::from_secs(tokens.expires_in.clamp(1, 86_400).saturating_sub(30));
        Self {
            tokens,
            refresh_at,
            revoked: false,
        }
    }
}

impl Session {
    async fn access_token(&self) -> Result<String, ApiError> {
        let mut auth = self.auth.lock().await;
        if auth.revoked {
            return Err(ApiError::unauthorized());
        }
        if auth.refresh_at <= Instant::now() {
            match self.db.refresh(&auth.tokens.refresh_token).await {
                Ok(tokens) => *auth = SessionAuth::new(tokens),
                Err(error)
                    if matches!(
                        error.status,
                        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                    ) =>
                {
                    auth.revoked = true;
                    return Err(ApiError::unauthorized());
                }
                Err(error) => return Err(error),
            }
        }
        Ok(auth.tokens.access_token.clone())
    }
}

impl App {
    async fn session(&self, headers: &HeaderMap) -> Result<Arc<Session>, ApiError> {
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
        .map(|raw| supabase::parse_origin(&raw))
        .transpose()
        .map_err(|error| std::io::Error::other(error.message))?;
    let state = App {
        client: Client::builder()
            .timeout(Duration::from_secs(12))
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        allowed_origin,
        sessions: Arc::default(),
    };
    let app = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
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

#[derive(Deserialize)]
struct AuthRequest {
    url: String,
    key: String,
    email: String,
    password: String,
    mode: AuthMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum AuthMode {
    Login,
    Signup,
}

async fn authenticate(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<AuthRequest>,
) -> Result<Response, ApiError> {
    let email = input.email.trim();
    if email.is_empty()
        || email.len() > 320
        || input.password.is_empty()
        || input.password.len() > 1024
    {
        return Err(ApiError::bad("Проверьте email и пароль."));
    }
    let db = Supabase::connect(
        app.client.clone(),
        &input.url,
        &input.key,
        app.allowed_origin.as_ref(),
    )?;
    let tokens = match input.mode {
        AuthMode::Login => db.login(email, &input.password).await?,
        AuthMode::Signup => {
            let Some(tokens) = db.signup(email, &input.password).await? else {
                return Ok(Json(json!({ "confirmation_required": true })).into_response());
            };
            tokens
        }
    };

    let id = Uuid::new_v4();
    let mut sessions = app.sessions.write().await;
    sessions.retain(|_, session| session.expires > Instant::now());
    if let Some(old_id) = session_id(&headers) {
        sessions.remove(&old_id);
    }
    sessions.insert(
        id,
        Arc::new(Session {
            db,
            email: email.to_owned(),
            expires: Instant::now() + SESSION_LIFETIME,
            auth: Mutex::new(SessionAuth::new(tokens)),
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
            let mut auth = session.auth.lock().await;
            auth.revoked = true;
            session.db.logout(&auth.tokens.access_token).await;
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

#[derive(Serialize, Deserialize)]
struct Project {
    id: Uuid,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Tag {
    id: Uuid,
    project_id: Uuid,
    name: String,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    id: Uuid,
    project_id: Uuid,
    tag_id: Option<Uuid>,
    started_at: String,
    stopped_at: Option<String>,
}

#[derive(Serialize)]
struct Dashboard {
    email: String,
    projects: Vec<Project>,
    tags: Vec<Tag>,
    active: Option<Entry>,
    history: Vec<Entry>,
    has_more: bool,
    now_ms: u64,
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
    let token = session.access_token().await?;
    let db = &session.db;
    let offset = query.page.saturating_mul(HISTORY_SIZE).to_string();
    let limit = (HISTORY_SIZE + 1).to_string();
    let order = "started_at.desc,id.desc";
    let entry_fields = "id,project_id,tag_id,started_at,stopped_at";
    let active_query = [
        ("select", entry_fields),
        ("stopped_at", "is.null"),
        ("limit", "1"),
    ];
    let history_query = [
        ("select", entry_fields),
        ("stopped_at", "not.is.null"),
        ("order", order),
        ("offset", &offset),
        ("limit", &limit),
    ];
    let (projects, tags, active, mut history) = tokio::try_join!(
        read_all::<Project>(db, &token, "projects", "id,name"),
        read_all::<Tag>(db, &token, "tags", "id,project_id,name"),
        db.select::<Vec<Entry>>(&token, "entries", &active_query),
        db.select::<Vec<Entry>>(&token, "entries", &history_query),
    )?;
    let has_more = history.len() > HISTORY_SIZE;
    history.truncate(HISTORY_SIZE);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    Ok(Json(Dashboard {
        email: session.email.clone(),
        projects,
        tags,
        active: active.into_iter().next(),
        history,
        has_more,
        now_ms,
    }))
}

async fn read_all<T: DeserializeOwned>(
    db: &Supabase,
    token: &str,
    resource: &str,
    columns: &str,
) -> Result<Vec<T>, ApiError> {
    let mut rows = Vec::new();
    loop {
        let offset = rows.len().to_string();
        let page = db
            .select::<Vec<T>>(
                token,
                resource,
                &[
                    ("select", columns),
                    ("order", "name.asc,id.asc"),
                    ("limit", "200"),
                    ("offset", &offset),
                ],
            )
            .await?;
        if page.is_empty() {
            return Ok(rows);
        }
        rows.extend(page);
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Action {
    AddProject {
        name: String,
    },
    RenameProject {
        id: Uuid,
        name: String,
    },
    DeleteProject {
        id: Uuid,
    },
    AddTag {
        project_id: Uuid,
        name: String,
    },
    RenameTag {
        id: Uuid,
        name: String,
    },
    DeleteTag {
        id: Uuid,
    },
    Start {
        id: Uuid,
        project_id: Uuid,
        tag_id: Option<Uuid>,
    },
    Stop {
        id: Uuid,
    },
    DeleteEntry {
        id: Uuid,
    },
}

async fn action(
    State(app): State<App>,
    headers: HeaderMap,
    Json(action): Json<Action>,
) -> Result<StatusCode, ApiError> {
    let session = app.session(&headers).await?;
    let token = session.access_token().await?;
    let (method, resource, id, body) = match action {
        Action::AddProject { name } => (
            Method::POST,
            "projects",
            None,
            Some(json!({ "name": name_field(&name)? })),
        ),
        Action::RenameProject { id, name } => (
            Method::PATCH,
            "projects",
            Some(id),
            Some(json!({ "name": name_field(&name)? })),
        ),
        Action::DeleteProject { id } => (Method::DELETE, "projects", Some(id), None),
        Action::AddTag { project_id, name } => (
            Method::POST,
            "tags",
            None,
            Some(json!({ "project_id": project_id, "name": name_field(&name)? })),
        ),
        Action::RenameTag { id, name } => (
            Method::PATCH,
            "tags",
            Some(id),
            Some(json!({ "name": name_field(&name)? })),
        ),
        Action::DeleteTag { id } => (Method::DELETE, "tags", Some(id), None),
        Action::Start {
            id,
            project_id,
            tag_id,
        } => (
            Method::POST,
            "entries",
            None,
            Some(json!({ "id": id, "project_id": project_id, "tag_id": tag_id })),
        ),
        Action::Stop { id } => (
            Method::POST,
            "rpc/stop_timer",
            None,
            Some(json!({ "entry_id": id })),
        ),
        Action::DeleteEntry { id } => (
            Method::POST,
            "rpc/delete_entry",
            None,
            Some(json!({ "entry_id": id })),
        ),
    };
    let filter = id.map(|id| format!("eq.{id}"));
    let query = filter.as_deref().map(|filter| [("id", filter)]);
    session
        .db
        .mutate(
            method,
            &token,
            resource,
            query.as_ref().map_or(&[], |query| &query[..]),
            body,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn name_field(name: &str) -> Result<&str, ApiError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err(ApiError::bad(
            "Введите название длиной от 1 до 120 символов.",
        ));
    }
    Ok(name)
}

struct ApiError {
    status: StatusCode,
    message: &'static str,
}

impl ApiError {
    fn new(status: StatusCode, message: &'static str) -> Self {
        Self { status, message }
    }

    fn bad(message: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "Войдите в аккаунт.")
    }

    fn network(_error: reqwest::Error) -> Self {
        Self::new(
            StatusCode::BAD_GATEWAY,
            "Supabase не ответил. Проверьте соединение и повторите попытку.",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}
