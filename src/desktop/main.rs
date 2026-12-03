#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod style;
mod view;
mod worker;

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use eframe::egui;
use serde::{Deserialize, Serialize};
use tagtime::{Action, ApiError};
use uuid::Uuid;
use worker::{Home, Reply, Request, Worker};
use zeroize::Zeroizing;

const WINDOW_SIZE: [f32; 2] = [740.0, 520.0];

fn portable_settings_path(executable: &Path) -> Option<PathBuf> {
    let folder = executable.parent()?;
    folder
        .join("Tagtime.portable")
        .is_file()
        .then(|| folder.join("Tagtime.settings.ron"))
}

fn main() -> eframe::Result {
    let persistence_path = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(portable_settings_path);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("Tagtime")
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size([620.0, 420.0]),
        window_builder: Some(Box::new(|viewport| {
            viewport.with_inner_size(WINDOW_SIZE).with_maximized(false)
        })),
        persist_window: false,
        persistence_path,
        ..Default::default()
    };
    eframe::run_native(
        "Tagtime",
        options,
        Box::new(|context| Ok(Box::new(Desktop::new(context)?))),
    )
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct Connection {
    url: String,
    key: String,
    email: String,
}

struct Desktop {
    worker: Worker,
    connection: Connection,
    saved_connection: Connection,
    password: Zeroizing<String>,
    email: Option<String>,
    home: Option<Home>,
    project: Option<Uuid>,
    tag: Option<Uuid>,
    synced_at: Instant,
    pending: bool,
    unavailable: bool,
    notice: Option<Notice>,
    editor: Option<Editor>,
}

struct Notice {
    message: String,
    error: bool,
}

impl Desktop {
    fn new(context: &eframe::CreationContext<'_>) -> std::io::Result<Self> {
        style::configure(&context.egui_ctx);

        let saved_connection: Connection = context
            .storage
            .and_then(|storage| eframe::get_value(storage, "connection"))
            .unwrap_or_default();
        Ok(Self {
            worker: Worker::start(context.egui_ctx.clone())?,
            connection: saved_connection.clone(),
            saved_connection,
            password: Zeroizing::default(),
            email: None,
            home: None,
            project: None,
            tag: None,
            synced_at: Instant::now(),
            pending: false,
            unavailable: false,
            notice: None,
            editor: None,
        })
    }

    fn send(&mut self, request: Request) {
        if self.pending || self.unavailable {
            return;
        }
        self.notice = None;
        match self.worker.requests.send(request) {
            Ok(()) => self.pending = true,
            Err(_) => self.report("Сетевой модуль остановлен. Перезапустите Tagtime.", true),
        }
    }

    fn read_replies(&mut self) {
        while let Ok(reply) = self.worker.replies.try_recv() {
            self.pending = false;
            match reply {
                Reply::SignedIn { email, home } => {
                    self.saved_connection = self.connection.clone();
                    self.email = Some(email);
                    self.accept_home(home);
                }
                Reply::ConfirmEmail => {
                    self.saved_connection = self.connection.clone();
                    self.report(
                        "Подтвердите email по ссылке из письма, затем войдите в Tagtime.",
                        false,
                    );
                }
                Reply::Loaded(home) => self.accept_home(Ok(home)),
                Reply::Saved(home) => {
                    self.editor = None;
                    self.accept_home(home);
                }
                Reply::SignedOut => self.reset_session(),
                Reply::Failed(error) => self.report_api_error(error),
                Reply::Unavailable(message) => {
                    self.unavailable = true;
                    self.report(message, true);
                }
            }
        }
    }

    fn report(&mut self, message: impl Into<String>, error: bool) {
        self.notice = Some(Notice {
            message: message.into(),
            error,
        });
    }

    fn report_api_error(&mut self, error: ApiError) {
        if error.status == reqwest::StatusCode::UNAUTHORIZED && self.email.is_some() {
            self.reset_session();
        }
        self.report(error.message, true);
    }

    fn reset_session(&mut self) {
        self.email = None;
        self.home = None;
        self.project = None;
        self.tag = None;
        self.editor = None;
    }

    fn accept_home(&mut self, home: Result<Home, ApiError>) {
        match home {
            Ok(home) => {
                let data = &home.dashboard;
                if !data
                    .projects
                    .iter()
                    .any(|project| Some(project.id) == self.project)
                {
                    self.project = data
                        .active
                        .as_ref()
                        .map(|entry| entry.project_id)
                        .or_else(|| data.projects.first().map(|project| project.id));
                }
                if !data
                    .tags
                    .iter()
                    .any(|tag| Some(tag.id) == self.tag && Some(tag.project_id) == self.project)
                {
                    self.tag = None;
                }
                self.synced_at = Instant::now();
                self.home = Some(home);
            }
            Err(error) => self.report_api_error(error),
        }
    }

    fn open_editor(&mut self, editor: Editor) {
        self.notice = None;
        self.editor = Some(editor);
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.read_replies();
        if self
            .home
            .as_ref()
            .is_some_and(|home| home.dashboard.active.is_some())
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        self.show(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "connection", &self.saved_connection);
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

enum EditKind {
    Project,
    Tag(Uuid),
}

enum EditorInput {
    Name {
        kind: EditKind,
        id: Option<Uuid>,
        name: String,
    },
    Delete {
        name: String,
        action: Action,
    },
}

struct Editor {
    title: &'static str,
    input: EditorInput,
    focus_name: bool,
}

impl Editor {
    fn rename(kind: EditKind, name: String, id: Option<Uuid>) -> Self {
        let title = match (&kind, id) {
            (EditKind::Project, None) => "Новый проект",
            (EditKind::Project, Some(_)) => "Переименовать проект",
            (EditKind::Tag(_), None) => "Новый тег",
            (EditKind::Tag(_), Some(_)) => "Переименовать тег",
        };
        Self {
            title,
            input: EditorInput::Name { kind, id, name },
            focus_name: true,
        }
    }

    fn delete(title: &'static str, name: String, action: Action) -> Self {
        Self {
            title,
            input: EditorInput::Delete { name, action },
            focus_name: false,
        }
    }

    fn action(&self) -> Action {
        match &self.input {
            EditorInput::Delete { action, .. } => action.clone(),
            EditorInput::Name { kind, id, name } => {
                let name = name.trim().to_owned();
                match (kind, id) {
                    (EditKind::Project, None) => Action::AddProject { name },
                    (EditKind::Project, Some(id)) => Action::RenameProject { id: *id, name },
                    (EditKind::Tag(project_id), None) => Action::AddTag {
                        project_id: *project_id,
                        name,
                    },
                    (EditKind::Tag(_), Some(id)) => Action::RenameTag { id: *id, name },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_settings_require_marker_beside_executable() {
        let folder = std::env::temp_dir().join(format!("tagtime-test-{}", Uuid::new_v4()));
        std::fs::create_dir(&folder).unwrap();
        let exe = folder.join("Tagtime.exe");
        let without_marker = portable_settings_path(&exe);
        std::fs::write(folder.join("Tagtime.portable"), []).unwrap();
        let with_marker = portable_settings_path(&exe);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(without_marker, None);
        assert_eq!(with_marker, Some(folder.join("Tagtime.settings.ron")));
    }

    #[test]
    fn persistent_connection_contains_no_authentication_secrets() {
        let connection = Connection {
            url: "https://project.supabase.co".into(),
            key: "sb_publishable_test".into(),
            email: "user@example.org".into(),
        };
        let saved = serde_json::to_value(connection).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({
                "url": "https://project.supabase.co",
                "key": "sb_publishable_test",
                "email": "user@example.org",
            })
        );
    }
}
