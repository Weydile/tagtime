mod supabase;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::{
    Json,
    response::{IntoResponse, Response},
};
use reqwest::{Client, Method, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use supabase::{Supabase, Tokens};
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

pub use supabase::parse_origin;

const HISTORY_SIZE: usize = 20;
/// How many recent project and tag pairs the quick-start list shows.
pub const RECENT_SIZE: usize = 5;
/// How many latest entries are scanned for the quick-start list.
const RECENT_SCAN: usize = 100;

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

/// Colours shared by projects and tags. The names match the database check constraint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Color {
    #[default]
    Blue,
    Green,
    Amber,
    Pink,
    Violet,
    Teal,
    Red,
    Gray,
}

impl Color {
    pub const ALL: [Self; 8] = [
        Self::Blue,
        Self::Green,
        Self::Amber,
        Self::Pink,
        Self::Violet,
        Self::Teal,
        Self::Red,
        Self::Gray,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blue => "Синий",
            Self::Green => "Зелёный",
            Self::Amber => "Янтарный",
            Self::Pink => "Розовый",
            Self::Violet => "Фиолетовый",
            Self::Teal => "Бирюзовый",
            Self::Red => "Красный",
            Self::Gray => "Серый",
        }
    }

    /// Picks the first colour no project uses yet, cycling once all are taken.
    pub fn suggest(projects: &[Project]) -> Self {
        let active = projects.iter().filter(|project| !project.archived);
        Self::ALL
            .into_iter()
            .find(|color| !active.clone().any(|project| project.color == *color))
            .unwrap_or(Self::ALL[active.count() % Self::ALL.len()])
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub color: Color,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    /// `None` means the tag uses its project's colour.
    #[serde(default)]
    pub color: Option<Color>,
}

impl Dashboard {
    pub fn project(&self, id: Uuid) -> Option<&Project> {
        self.projects.iter().find(|project| project.id == id)
    }

    pub fn tag(&self, id: Option<Uuid>) -> Option<&Tag> {
        let id = id?;
        self.tags.iter().find(|tag| tag.id == id)
    }

    /// The colour of a project and tag pair: the tag's own colour or else the project's.
    pub fn color_of(&self, project_id: Uuid, tag_id: Option<Uuid>) -> Color {
        self.tag(tag_id)
            .and_then(|tag| tag.color)
            .or_else(|| self.project(project_id).map(|project| project.color))
            .unwrap_or_default()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: Uuid,
    pub project_id: Uuid,
    pub tag_id: Option<Uuid>,
    pub started_at: String,
    pub stopped_at: Option<String>,
}

/// A project and tag pair from the latest entries, for starting it again in one click.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub project_id: Uuid,
    pub tag_id: Option<Uuid>,
}

#[derive(Clone, Serialize)]
pub struct Dashboard {
    pub email: String,
    pub projects: Vec<Project>,
    pub tags: Vec<Tag>,
    pub active: Option<Entry>,
    pub history: Vec<Entry>,
    /// The latest distinct project and tag pairs, newest first, without archived projects.
    pub recent: Vec<Recent>,
    pub has_more: bool,
    pub now_ms: u64,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    AddProject {
        name: String,
        #[serde(default)]
        color: Color,
    },
    UpdateProject {
        id: Uuid,
        name: String,
        color: Color,
    },
    ArchiveProject {
        id: Uuid,
        archived: bool,
    },
    DeleteProject {
        id: Uuid,
    },
    AddTag {
        project_id: Uuid,
        name: String,
        #[serde(default)]
        color: Option<Color>,
    },
    UpdateTag {
        id: Uuid,
        name: String,
        #[serde(default)]
        color: Option<Color>,
    },
    DeleteTag {
        id: Uuid,
    },
    /// Starts a timer. `replace` names a running entry to stop first, which lets
    /// a finished entry be continued while another timer runs.
    Start {
        id: Uuid,
        project_id: Uuid,
        tag_id: Option<Uuid>,
        #[serde(default)]
        replace: Option<Uuid>,
    },
    Stop {
        id: Uuid,
    },
    /// Moves the start of the running entry.
    SetActiveStart {
        id: Uuid,
        started_at: String,
    },
    UpdateEntry {
        id: Uuid,
        project_id: Uuid,
        tag_id: Option<Uuid>,
        started_at: String,
        stopped_at: String,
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
        let recent_limit = RECENT_SCAN.to_string();
        let recent_query = [
            ("select", "project_id,tag_id"),
            ("order", order),
            ("limit", &recent_limit),
        ];
        let (projects, tags, active, mut history, latest) = tokio::try_join!(
            read_all::<Project>(db, &token, "projects", "id,name,color,archived"),
            read_all::<Tag>(db, &token, "tags", "id,project_id,name,color"),
            db.select::<Vec<Entry>>(&token, "entries", &active_query),
            db.select::<Vec<Entry>>(&token, "entries", &history_query),
            db.select::<Vec<Recent>>(&token, "entries", &recent_query),
        )?;
        let recent = recent_pairs(&latest, &projects, &tags);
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
            recent,
            has_more,
            now_ms,
        })
    }

    pub async fn apply(&self, action: Action) -> Result<(), ApiError> {
        let token = self.access_token().await?;
        if let Action::Start {
            replace: Some(running),
            ..
        } = &action
        {
            self.send(&token, Action::Stop { id: *running }).await?;
        }
        self.send(&token, action).await
    }

    async fn send(&self, token: &str, action: Action) -> Result<(), ApiError> {
        let (method, resource, id, body) = match action {
            Action::AddProject { name, color } => (
                Method::POST,
                "projects",
                None,
                json!({ "name": name_field(&name)?, "color": color }),
            ),
            Action::UpdateProject { id, name, color } => (
                Method::PATCH,
                "projects",
                Some(id),
                json!({ "name": name_field(&name)?, "color": color }),
            ),
            Action::ArchiveProject { id, archived } => (
                Method::PATCH,
                "projects",
                Some(id),
                json!({ "archived": archived }),
            ),
            Action::DeleteProject { id } => (Method::DELETE, "projects", Some(id), Value::Null),
            Action::AddTag {
                project_id,
                name,
                color,
            } => (
                Method::POST,
                "tags",
                None,
                json!({ "project_id": project_id, "name": name_field(&name)?, "color": color }),
            ),
            Action::UpdateTag { id, name, color } => (
                Method::PATCH,
                "tags",
                Some(id),
                json!({ "name": name_field(&name)?, "color": color }),
            ),
            Action::DeleteTag { id } => (Method::DELETE, "tags", Some(id), Value::Null),
            Action::Start {
                id,
                project_id,
                tag_id,
                ..
            } => (
                Method::POST,
                "entries",
                None,
                json!({ "id": id, "project_id": project_id, "tag_id": tag_id }),
            ),
            Action::Stop { id } => (
                Method::POST,
                "rpc/stop_timer",
                None,
                json!({ "entry_id": id }),
            ),
            Action::SetActiveStart { id, started_at } => (
                Method::POST,
                "rpc/set_active_start",
                None,
                json!({
                    "entry_id": id,
                    "new_started_at": timestamp_field(&started_at)?,
                }),
            ),
            Action::UpdateEntry {
                id,
                project_id,
                tag_id,
                started_at,
                stopped_at,
            } => (
                Method::POST,
                "rpc/update_entry",
                None,
                json!({
                    "entry_id": id,
                    "new_project_id": project_id,
                    "new_tag_id": tag_id,
                    "new_started_at": timestamp_field(&started_at)?,
                    "new_stopped_at": timestamp_field(&stopped_at)?,
                }),
            ),
            Action::DeleteEntry { id } => (
                Method::POST,
                "rpc/delete_entry",
                None,
                json!({ "entry_id": id }),
            ),
        };
        let filter = id.map(|id| format!("eq.{id}"));
        let query = filter.as_deref().map(|filter| [("id", filter)]);
        self.db
            .mutate(
                method,
                token,
                resource,
                query.as_ref().map_or(&[], |query| &query[..]),
                (!body.is_null()).then_some(body),
            )
            .await
    }
}

/// Keeps the first occurrence of each project and tag pair whose project is active
/// and whose tag still exists, up to `RECENT_SIZE` pairs.
pub fn recent_pairs(latest: &[Recent], projects: &[Project], tags: &[Tag]) -> Vec<Recent> {
    let mut pairs: Vec<Recent> = Vec::with_capacity(RECENT_SIZE);
    for pair in latest {
        if pairs.len() == RECENT_SIZE {
            break;
        }
        let project_ok = projects
            .iter()
            .any(|project| project.id == pair.project_id && !project.archived);
        let tag_ok = pair
            .tag_id
            .is_none_or(|id| tags.iter().any(|tag| tag.id == id));
        if project_ok && tag_ok && !pairs.contains(pair) {
            pairs.push(*pair);
        }
    }
    pairs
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

/// Accepts an RFC 3339 timestamp such as `2026-12-03T11:05:00+04:00`.
/// PostgreSQL parses the value; this check keeps arbitrary text out of the request.
fn timestamp_field(value: &str) -> Result<&str, ApiError> {
    let value = value.trim();
    let valid = (20..=40).contains(&value.len())
        && value.as_bytes()[4] == b'-'
        && value.as_bytes()[10] == b'T'
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'.' | b'+' | b'T' | b'Z'));
    if !valid {
        return Err(ApiError::bad("Проверьте дату и время записи."));
    }
    Ok(value)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn project(color: Color, archived: bool) -> Project {
        Project {
            id: Uuid::new_v4(),
            name: "Проект".to_owned(),
            color,
            archived,
        }
    }

    #[test]
    fn colors_use_database_names() {
        let names: Vec<_> = Color::ALL
            .iter()
            .map(|color| serde_json::to_value(color).unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "blue", "green", "amber", "pink", "violet", "teal", "red", "gray"
            ]
        );
    }

    #[test]
    fn suggests_a_colour_no_active_project_uses() {
        assert_eq!(Color::suggest(&[]), Color::Blue);
        let projects = [project(Color::Blue, false), project(Color::Green, true)];
        assert_eq!(Color::suggest(&projects), Color::Green);
        let all: Vec<_> = Color::ALL.map(|color| project(color, false)).into();
        assert_eq!(Color::suggest(&all), Color::Blue);
    }

    #[test]
    fn tags_without_colour_inherit_the_project_colour() {
        let owner = project(Color::Violet, false);
        let tag = |color| Tag {
            id: Uuid::new_v4(),
            project_id: owner.id,
            name: "тег".to_owned(),
            color,
        };
        let (plain, red) = (tag(None), tag(Some(Color::Red)));
        let data = Dashboard {
            email: String::new(),
            projects: vec![owner.clone()],
            tags: vec![plain.clone(), red.clone()],
            active: None,
            history: Vec::new(),
            recent: Vec::new(),
            has_more: false,
            now_ms: 0,
        };
        assert_eq!(data.color_of(owner.id, None), Color::Violet);
        assert_eq!(data.color_of(owner.id, Some(plain.id)), Color::Violet);
        assert_eq!(data.color_of(owner.id, Some(red.id)), Color::Red);
    }

    #[test]
    fn older_clients_and_rows_still_deserialize() {
        let project: Project =
            serde_json::from_str(r#"{"id":"00000000-0000-0000-0000-000000000001","name":"A"}"#)
                .unwrap();
        assert_eq!((project.color, project.archived), (Color::Blue, false));
        let action: Action = serde_json::from_str(
            r#"{"type":"start","id":"00000000-0000-0000-0000-000000000001",
                "project_id":"00000000-0000-0000-0000-000000000002","tag_id":null}"#,
        )
        .unwrap();
        assert!(matches!(action, Action::Start { replace: None, .. }));
    }

    #[test]
    fn recent_pairs_are_distinct_newest_first_and_skip_archived() {
        let (a, b, old) = (
            project(Color::Blue, false),
            project(Color::Green, false),
            project(Color::Red, true),
        );
        let tag = Tag {
            id: Uuid::new_v4(),
            project_id: a.id,
            name: "тег".to_owned(),
            color: None,
        };
        let pair = |project: &Project, tag_id| Recent {
            project_id: project.id,
            tag_id,
        };
        let latest = [
            pair(&a, Some(tag.id)),
            pair(&a, None),
            pair(&a, Some(tag.id)),
            pair(&old, None),
            pair(&b, None),
            pair(&a, Some(Uuid::new_v4())),
        ];
        let projects = [a.clone(), b.clone(), old];
        assert_eq!(
            recent_pairs(&latest, &projects, std::slice::from_ref(&tag)),
            [pair(&a, Some(tag.id)), pair(&a, None), pair(&b, None)]
        );
        let many: Vec<_> = (0..8).map(|_| project(Color::Teal, false)).collect();
        let latest: Vec<_> = many.iter().map(|project| pair(project, None)).collect();
        assert_eq!(recent_pairs(&latest, &many, &[]).len(), RECENT_SIZE);
    }

    #[test]
    fn accepts_only_rfc3339_timestamps() {
        assert!(timestamp_field("2026-12-03T11:05:00+04:00").is_ok());
        assert!(timestamp_field("2026-12-03T07:05:00.123Z").is_ok());
        for value in [
            "",
            "now()",
            "2026-12-03 11:05",
            "2026-12-03T11:05:00'; drop",
        ] {
            assert!(timestamp_field(value).is_err(), "{value}");
        }
    }
}
