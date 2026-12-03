mod supabase;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    response::{IntoResponse, Response},
};
use reqwest::{Client, Method, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use supabase::{Supabase, Tokens};
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

pub use supabase::parse_origin;

const HISTORY_SIZE: usize = 20;

pub fn http_client() -> Result<Client, reqwest::Error> {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

#[derive(Deserialize)]
pub struct AuthRequest {
    pub url: String,
    pub key: String,
    pub email: String,
    pub password: Zeroizing<String>,
    pub mode: AuthMode,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    Login,
    Signup,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    pub project_id: Uuid,
    pub tag_id: Option<Uuid>,
    pub started_at: String,
    pub stopped_at: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Dashboard {
    pub email: String,
    pub projects: Vec<Project>,
    pub tags: Vec<Tag>,
    pub active: Option<Entry>,
    pub history: Vec<Entry>,
    pub has_more: bool,
    pub now_ms: u64,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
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

pub struct Session {
    db: Supabase,
    pub email: String,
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
    pub async fn authenticate(
        client: &Client,
        allowed_origin: Option<&Url>,
        input: AuthRequest,
    ) -> Result<Option<Self>, ApiError> {
        let email = input.email.trim();
        if email.is_empty()
            || email.len() > 320
            || input.password.is_empty()
            || input.password.len() > 1024
        {
            return Err(ApiError::bad("Проверьте email и пароль."));
        }
        let db = Supabase::connect(client.clone(), &input.url, &input.key, allowed_origin)?;
        let tokens = match input.mode {
            AuthMode::Login => db.login(email, &input.password).await?,
            AuthMode::Signup => {
                let Some(tokens) = db.signup(email, &input.password).await? else {
                    return Ok(None);
                };
                tokens
            }
        };
        Ok(Some(Self {
            db,
            email: email.to_owned(),
            auth: Mutex::new(SessionAuth::new(tokens)),
        }))
    }

    pub async fn logout(&self) {
        let mut auth = self.auth.lock().await;
        auth.revoked = true;
        self.db.logout(&auth.tokens.access_token).await;
    }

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

    pub async fn dashboard(&self, page: usize) -> Result<Dashboard, ApiError> {
        let token = self.access_token().await?;
        let db = &self.db;
        let offset = page.saturating_mul(HISTORY_SIZE).to_string();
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
        Ok(Dashboard {
            email: self.email.clone(),
            projects,
            tags,
            active: active.into_iter().next(),
            history,
            has_more,
            now_ms,
        })
    }

    pub async fn apply(&self, action: Action) -> Result<(), ApiError> {
        let token = self.access_token().await?;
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
        self.db
            .mutate(
                method,
                &token,
                resource,
                query.as_ref().map_or(&[], |query| &query[..]),
                body,
            )
            .await?;
        Ok(())
    }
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

fn name_field(name: &str) -> Result<&str, ApiError> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err(ApiError::bad(
            "Введите название длиной от 1 до 120 символов.",
        ));
    }
    Ok(name)
}

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: &'static str,
}

impl ApiError {
    fn new(status: StatusCode, message: &'static str) -> Self {
        Self { status, message }
    }

    fn bad(message: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "Войдите в аккаунт.")
    }

    fn network(_error: reqwest::Error) -> Self {
        Self::new(
            StatusCode::BAD_GATEWAY,
            "Supabase не ответил. Проверьте соединение и повторите попытку.",
        )
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for ApiError {}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}
