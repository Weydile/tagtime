#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod entry;
mod style;
#[cfg(windows)]
mod tray;
mod view;
mod worker;

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use eframe::egui;
use entry::{EntryForm, StartForm};
use serde::{Deserialize, Serialize};
use tagtime::{Action, ApiError, Color};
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
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../assets/tagtime.png"))
                    .expect("embedded Tagtime icon"),
            )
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
    #[cfg(windows)]
    tray: Option<tray::Tray>,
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
    archive_open: bool,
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
            #[cfg(windows)]
            tray: match tray::Tray::new(&context.egui_ctx) {
                Ok(tray) => Some(tray),
                Err(error) => {
                    eprintln!("Tagtime: {error}");
                    None
                }
            },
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
            archive_open: false,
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
                let usable = |id: Option<Uuid>| {
                    data.projects
                        .iter()
                        .any(|project| Some(project.id) == id && !project.archived)
                };
                if !usable(self.project) {
                    self.project = data
                        .active
                        .as_ref()
                        .map(|entry| entry.project_id)
                        .filter(|id| usable(Some(*id)))
                        .or_else(|| {
                            data.projects
                                .iter()
                                .find(|project| !project.archived)
                                .map(|project| project.id)
                        });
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
        #[cfg(windows)]
        if let Some(tray) = &mut self.tray
            && !tray.update(ctx)
        {
            return;
        }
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

enum Editor {
    Project {
        id: Option<Uuid>,
        name: String,
        color: Color,
        archived: bool,
        focus: bool,
    },
    Tag {
        project_id: Uuid,
        id: Option<Uuid>,
        name: String,
        color: Option<Color>,
        focus: bool,
    },
    Entry(EntryForm),
    Start(StartForm),
    Delete {
        title: &'static str,
        name: String,
        action: Action,
    },
}

impl Editor {
    fn project(project: Option<&tagtime::Project>, color: Color) -> Self {
        Self::Project {
            id: project.map(|project| project.id),
            name: project.map_or_else(String::new, |project| project.name.clone()),
            color: project.map_or(color, |project| project.color),
            archived: project.is_some_and(|project| project.archived),
            focus: true,
        }
    }

    fn tag(project_id: Uuid, tag: Option<&tagtime::Tag>) -> Self {
        Self::Tag {
            project_id,
            id: tag.map(|tag| tag.id),
            name: tag.map_or_else(String::new, |tag| tag.name.clone()),
            color: tag.and_then(|tag| tag.color),
            focus: true,
        }
    }

    fn delete(title: &'static str, name: String, action: Action) -> Self {
        Self::Delete {
            title,
            name,
            action,
        }
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Project { id: None, .. } => "Новый проект",
            Self::Project { .. } => "Проект",
            Self::Tag { id: None, .. } => "Новый тег",
            Self::Tag { .. } => "Тег",
            Self::Entry(_) => "Запись",
            Self::Start(_) => "Начало таймера",
            Self::Delete { title, .. } => title,
        }
    }

    fn action(&self) -> Result<Action, &'static str> {
        let name = |name: &str| {
            let name = name.trim();
            if name.is_empty() {
                Err("Введите название.")
            } else {
                Ok(name.to_owned())
            }
        };
        Ok(match self {
            Self::Delete { action, .. } => action.clone(),
            Self::Entry(form) => form.action(chrono::Local::now())?,
            Self::Start(form) => form.action(chrono::Local::now())?,
            Self::Project {
                id: None,
                name: text,
                color,
                ..
            } => Action::AddProject {
                name: name(text)?,
                color: *color,
            },
            Self::Project {
                id: Some(id),
                name: text,
                color,
                ..
            } => Action::UpdateProject {
                id: *id,
                name: name(text)?,
                color: *color,
            },
            Self::Tag {
                project_id,
                id: None,
                name: text,
                color,
                ..
            } => Action::AddTag {
                project_id: *project_id,
                name: name(text)?,
                color: *color,
            },
            Self::Tag {
                id: Some(id),
                name: text,
                color,
                ..
            } => Action::UpdateTag {
                id: *id,
                name: name(text)?,
                color: *color,
            },
        })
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
