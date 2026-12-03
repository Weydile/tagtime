#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod worker;

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use tagtime::{Action, ApiError, AuthMode, AuthRequest, Dashboard, Entry};
use uuid::Uuid;
use worker::{Home, Reply, Request, Worker};

const INK: Color32 = Color32::from_rgb(34, 34, 25);
const PAPER: Color32 = Color32::from_rgb(255, 254, 249);
const SAND: Color32 = Color32::from_rgb(245, 243, 235);
const MOSS: Color32 = Color32::from_rgb(33, 42, 32);
const LIME: Color32 = Color32::from_rgb(225, 241, 145);
const MUTED: Color32 = Color32::from_rgb(98, 95, 83);
const ERROR: Color32 = Color32::from_rgb(143, 53, 36);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("Tagtime")
            .with_inner_size([950.0, 690.0])
            .with_min_inner_size([790.0, 520.0]),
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
    password: String,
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
        let mut style = egui::Style::default();
        style.spacing.item_spacing = egui::vec2(10.0, 9.0);
        style.spacing.button_padding = egui::vec2(11.0, 7.0);
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = SAND;
        style.visuals.window_fill = PAPER;
        style.visuals.override_text_color = Some(INK);
        style.visuals.selection.bg_fill = LIME;
        style.visuals.selection.stroke.color = MOSS;
        context.egui_ctx.set_style(style);

        let saved_connection: Connection = context
            .storage
            .and_then(|storage| eframe::get_value(storage, "connection"))
            .unwrap_or_default();
        Ok(Self {
            worker: Worker::start(context.egui_ctx.clone())?,
            connection: saved_connection.clone(),
            saved_connection,
            password: String::new(),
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

    fn show_notice(&self, ui: &mut egui::Ui) {
        if let Some(notice) = &self.notice {
            ui.colored_label(if notice.error { ERROR } else { MOSS }, &notice.message);
        }
    }

    fn sign_in(&mut self, ui: &mut egui::Ui) {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.heading(RichText::new("Tagtime").size(35.0).strong());
            ui.label("Учёт времени по проектам и тегам");
            ui.add_space(18.0);
            egui::Frame::new()
                .fill(PAPER)
                .corner_radius(14)
                .inner_margin(23)
                .show(ui, |ui| {
                    ui.set_width(390.0);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.heading("Вход");
                        let mut mode = None;
                        ui.add_enabled_ui(!self.pending && !self.unavailable, |ui| {
                            field(
                                ui,
                                "URL проекта Supabase",
                                &mut self.connection.url,
                                "https://example.supabase.co",
                                false,
                            );
                            field(
                                ui,
                                "Публичный ключ",
                                &mut self.connection.key,
                                "sb_publishable_…",
                                false,
                            );
                            field(ui, "Email", &mut self.connection.email, "", false);
                            let password = field(ui, "Пароль", &mut self.password, "", true);
                            let submit = password.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter));
                            ui.horizontal(|ui| {
                                if ui.add(primary("Войти")).clicked() || submit {
                                    mode = Some(AuthMode::Login);
                                }
                                if ui.button("Зарегистрироваться").clicked() {
                                    mode = Some(AuthMode::Signup);
                                }
                                if self.pending {
                                    ui.spinner();
                                }
                            });
                        });
                        self.show_notice(ui);
                        if let Some(mode) = mode {
                            self.connection.url = self.connection.url.trim().to_owned();
                            self.connection.key = self.connection.key.trim().to_owned();
                            self.connection.email = self.connection.email.trim().to_owned();
                            let password = std::mem::take(&mut self.password);
                            self.send(Request::SignIn(AuthRequest {
                                url: self.connection.url.clone(),
                                key: self.connection.key.clone(),
                                email: self.connection.email.clone(),
                                password,
                                mode,
                            }));
                        }
                    });
                });
        });
    }

    fn projects(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Проекты");
            if ui
                .add_enabled(self.home.is_some(), egui::Button::new("+ Проект"))
                .clicked()
            {
                self.open_editor(Editor::rename(EditKind::Project, String::new(), None));
            }
        });

        let Some(home) = &self.home else { return };
        if home.dashboard.projects.is_empty() {
            ui.label(RichText::new("Добавьте первый проект, чтобы запустить таймер.").color(MUTED));
            return;
        }

        let mut next_project = self.project;
        let mut next_tag = self.tag;
        let mut editor = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for project in &home.dashboard.projects {
                let selected = next_project == Some(project.id);
                ui.horizontal(|ui| {
                    if ui.selectable_label(selected, &project.name).clicked() && !selected {
                        next_project = Some(project.id);
                        next_tag = None;
                    }
                    if selected {
                        if ui
                            .small_button("Правка")
                            .on_hover_text("Переименовать проект")
                            .clicked()
                        {
                            editor = Some(Editor::rename(
                                EditKind::Project,
                                project.name.clone(),
                                Some(project.id),
                            ));
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text("Удалить проект")
                            .clicked()
                        {
                            editor = Some(Editor::delete(
                                "Удалить проект?",
                                project.name.clone(),
                                Action::DeleteProject { id: project.id },
                            ));
                        }
                    }
                });
                if !selected {
                    continue;
                }
                ui.indent(project.id, |ui| {
                    for tag in home
                        .dashboard
                        .tags
                        .iter()
                        .filter(|tag| tag.project_id == project.id)
                    {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(next_tag == Some(tag.id), &tag.name)
                                .clicked()
                            {
                                next_tag = if next_tag == Some(tag.id) {
                                    None
                                } else {
                                    Some(tag.id)
                                };
                            }
                            if ui
                                .small_button("Правка")
                                .on_hover_text("Переименовать тег")
                                .clicked()
                            {
                                editor = Some(Editor::rename(
                                    EditKind::Tag(project.id),
                                    tag.name.clone(),
                                    Some(tag.id),
                                ));
                            }
                            if ui.small_button("×").on_hover_text("Удалить тег").clicked()
                            {
                                editor = Some(Editor::delete(
                                    "Удалить тег?",
                                    tag.name.clone(),
                                    Action::DeleteTag { id: tag.id },
                                ));
                            }
                        });
                    }
                    if ui.small_button("+ Тег").clicked() {
                        editor = Some(Editor::rename(
                            EditKind::Tag(project.id),
                            String::new(),
                            None,
                        ));
                    }
                });
                ui.separator();
            }
        });
        self.project = next_project;
        self.tag = next_tag;
        if let Some(editor) = editor {
            self.open_editor(editor);
        }
    }

    fn timer(&mut self, ui: &mut egui::Ui) {
        let active = self
            .home
            .as_ref()
            .and_then(|home| home.dashboard.active.as_ref());
        let mut action = None;
        egui::Frame::new()
            .fill(MOSS)
            .corner_radius(14)
            .inner_margin(19)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Таймер").size(18.0).strong().color(PAPER));
                    ui.label(
                        RichText::new(if active.is_some() {
                            "Идёт отсчёт"
                        } else {
                            "Остановлен"
                        })
                        .color(LIME),
                    );
                });
                let seconds = active
                    .and_then(|entry| {
                        let now = self.home.as_ref()?.dashboard.now_ms;
                        let started = DateTime::parse_from_rfc3339(&entry.started_at)
                            .ok()?
                            .timestamp_millis();
                        let elapsed = (now as i64)
                            .saturating_sub(started)
                            .saturating_add(self.synced_at.elapsed().as_millis() as i64);
                        Some(elapsed.max(0) as u64 / 1000)
                    })
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format_duration(seconds))
                        .size(55.0)
                        .monospace()
                        .color(PAPER),
                );
                if let Some(entry) = active {
                    let data = &self
                        .home
                        .as_ref()
                        .expect("active timer came from dashboard")
                        .dashboard;
                    ui.label(RichText::new(entry_name(data, entry)).color(PAPER));
                    if ui.add(primary("Стоп")).clicked() {
                        action = Some(Action::Stop { id: entry.id });
                    }
                } else if let Some(home) = &self.home {
                    ui.scope(|ui| {
                        let data = &home.dashboard;
                        let selected = self.project;
                        ui.horizontal_wrapped(|ui| {
                            egui::ComboBox::from_id_salt("timer-project")
                                .selected_text(
                                    data.projects
                                        .iter()
                                        .find(|project| Some(project.id) == selected)
                                        .map_or("Выберите проект", |project| {
                                            project.name.as_str()
                                        }),
                                )
                                .width(185.0)
                                .show_ui(ui, |ui| {
                                    for project in &data.projects {
                                        ui.selectable_value(
                                            &mut self.project,
                                            Some(project.id),
                                            &project.name,
                                        );
                                    }
                                });
                            if selected != self.project {
                                self.tag = None;
                            }
                            let tags: Vec<_> = data
                                .tags
                                .iter()
                                .filter(|tag| Some(tag.project_id) == self.project)
                                .collect();
                            ui.add_enabled_ui(!tags.is_empty(), |ui| {
                                egui::ComboBox::from_id_salt("timer-tag")
                                    .selected_text(
                                        tags.iter()
                                            .find(|tag| Some(tag.id) == self.tag)
                                            .map_or("Без тега", |tag| tag.name.as_str()),
                                    )
                                    .width(160.0)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.tag, None, "Без тега");
                                        for tag in tags {
                                            ui.selectable_value(
                                                &mut self.tag,
                                                Some(tag.id),
                                                &tag.name,
                                            );
                                        }
                                    });
                            });
                            if ui
                                .add_enabled(self.project.is_some(), primary("Старт"))
                                .clicked()
                                && let Some(project_id) = self.project
                            {
                                action = Some(Action::Start {
                                    id: Uuid::new_v4(),
                                    project_id,
                                    tag_id: self.tag,
                                });
                            }
                        });
                    });
                }
            });
        if let Some(action) = action {
            self.send(Request::Change { action, page: 0 });
        }
    }

    fn history(&mut self, ui: &mut egui::Ui) {
        ui.heading("История");
        let Some(home) = &self.home else { return };
        if home.dashboard.history.is_empty() {
            ui.label(RichText::new("Здесь появятся завершённые записи.").color(MUTED));
            return;
        }
        let mut next_page = None;
        let mut editor = None;
        if home.page > 0 || home.dashboard.has_more {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(home.page > 0, egui::Button::new("← Назад"))
                    .clicked()
                {
                    next_page = Some(home.page.saturating_sub(1));
                }
                ui.label(format!("Страница {}", home.page + 1));
                if ui
                    .add_enabled(home.dashboard.has_more, egui::Button::new("Далее →"))
                    .clicked()
                {
                    next_page = Some(home.page + 1);
                }
            });
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in &home.dashboard.history {
                let name = entry_name(&home.dashboard, entry);
                let start = DateTime::parse_from_rfc3339(&entry.started_at).ok();
                let stopped = entry
                    .stopped_at
                    .as_ref()
                    .and_then(|time| DateTime::parse_from_rfc3339(time).ok());
                let seconds = start.zip(stopped).map_or(0, |(start, stop)| {
                    (stop - start).num_seconds().max(0) as u64
                });
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&name).strong());
                        if let Some(start) = start {
                            let local = start.with_timezone(&Local);
                            ui.label(
                                RichText::new(local.format("%d.%m.%Y %H:%M").to_string())
                                    .color(MUTED),
                            );
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text("Удалить запись")
                            .clicked()
                        {
                            editor = Some(Editor::delete(
                                "Удалить запись?",
                                name.clone(),
                                Action::DeleteEntry { id: entry.id },
                            ));
                        }
                        ui.monospace(format_duration(seconds));
                    });
                });
                ui.separator();
            }
        });
        if let Some(page) = next_page {
            self.send(Request::Load(page));
        }
        if let Some(editor) = editor {
            self.open_editor(editor);
        }
    }

    fn open_editor(&mut self, editor: Editor) {
        self.notice = None;
        self.editor = Some(editor);
    }

    fn show_editor(&mut self, ctx: &egui::Context) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let mut cancel = false;
        let mut submit = false;
        let notice = &self.notice;
        let response = egui::Modal::new(egui::Id::new("editor")).show(ctx, |ui| {
            ui.set_min_width(290.0);
            ui.heading(editor.title);
            ui.add_enabled_ui(!self.pending, |ui| {
                match &mut editor.input {
                    EditorInput::Name { name, .. } => {
                        let input = field(ui, "Название", name, "", false);
                        if editor.focus_name {
                            input.request_focus();
                            editor.focus_name = false;
                        }
                        submit = input.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    }
                    EditorInput::Delete { name, .. } => {
                        ui.label(name.as_str());
                    }
                }
                if let Some(notice) = notice {
                    ui.colored_label(ERROR, &notice.message);
                }
                ui.horizontal(|ui| {
                    cancel = ui.button("Отмена").clicked();
                    submit |= ui
                        .add(primary(match editor.input {
                            EditorInput::Name { .. } => "Сохранить",
                            EditorInput::Delete { .. } => "Удалить",
                        }))
                        .clicked();
                });
            });
            if self.pending {
                ui.spinner();
            }
        });
        if !self.pending && (cancel || response.should_close()) {
            self.editor = None;
            self.notice = None;
        } else if submit {
            let action = editor.action();
            let page = self.home.as_ref().map_or(0, |home| home.page);
            self.send(Request::Change { action, page });
        }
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

        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Tagtime");
                if let Some(email) = &self.email {
                    let sign_out = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let clicked = ui
                                .add_enabled(!self.pending, egui::Button::new("Выйти"))
                                .clicked();
                            ui.label(email);
                            clicked
                        })
                        .inner;
                    if sign_out {
                        self.send(Request::SignOut);
                    }
                }
            });
        });
        if self.email.is_some() {
            egui::SidePanel::right("projects")
                .default_width(282.0)
                .min_width(225.0)
                .show(ctx, |ui| {
                    ui.add_enabled_ui(!self.pending, |ui| self.projects(ui));
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.email.is_none() {
                egui::ScrollArea::vertical().show(ui, |ui| self.sign_in(ui));
                return;
            }
            ui.horizontal(|ui| {
                ui.heading(RichText::new("Учёт времени").size(26.0).strong());
                if self.pending {
                    ui.spinner();
                }
                if ui
                    .add_enabled(!self.pending, egui::Button::new("Обновить"))
                    .clicked()
                {
                    let page = self.home.as_ref().map_or(0, |home| home.page);
                    self.send(Request::Load(page));
                }
            });
            if self.editor.is_none() {
                self.show_notice(ui);
            }
            ui.add_enabled_ui(!self.pending, |ui| {
                self.timer(ui);
                ui.add_space(9.0);
                self.history(ui);
            });
        });
        self.show_editor(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "connection", &self.saved_connection);
    }
}

fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(INK).strong()).fill(LIME)
}

fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    placeholder: &str,
    password: bool,
) -> egui::Response {
    let label = ui.label(RichText::new(label).strong());
    ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .password(password)
            .hint_text(placeholder),
    )
    .labelled_by(label.id)
}

fn entry_name(data: &Dashboard, entry: &Entry) -> String {
    let project = data
        .projects
        .iter()
        .find(|project| project.id == entry.project_id)
        .map_or("Проект", |project| project.name.as_str());
    let tag = data.tags.iter().find(|tag| Some(tag.id) == entry.tag_id);
    tag.map_or_else(
        || project.to_owned(),
        |tag| format!("{project} / {}", tag.name),
    )
}

fn format_duration(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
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
