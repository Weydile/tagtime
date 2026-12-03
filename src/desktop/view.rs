use chrono::{DateTime, Local, NaiveDate};
use eframe::egui::{self, Align, Layout, RichText, Stroke, vec2};
use tagtime::{Action, AuthMode, AuthRequest, Dashboard, Entry};
use uuid::Uuid;

use crate::{
    Desktop, EditKind, Editor, EditorInput, Request,
    style::{Icon, Palette, brand, icon_button, icon_button_revealed, semibold, timer_button},
};

impl Desktop {
    pub fn show(&mut self, ctx: &egui::Context) {
        let palette = Palette::for_theme(ctx.theme());
        if self.email.is_some() {
            egui::SidePanel::left("projects")
                .exact_width(194.0)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(palette.sidebar)
                        .inner_margin(egui::Margin::symmetric(10, 13)),
                )
                .show(ctx, |ui| self.sidebar(ui, &palette));
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.canvas)
                    .inner_margin(egui::Margin::symmetric(19, 17)),
            )
            .show(ctx, |ui| {
                if self.email.is_none() {
                    egui::ScrollArea::vertical().show(ui, |ui| self.sign_in(ui, &palette));
                    return;
                }
                if self.editor.is_none() {
                    self.show_notice(ui, &palette);
                }
                ui.add_enabled_ui(!self.pending, |ui| self.timer(ui, &palette));
                ui.add_space(9.0);
                self.history(ui, &palette);
            });
        self.show_editor(ctx, &palette);
    }

    fn show_notice(&self, ui: &mut egui::Ui, palette: &Palette) {
        if let Some(notice) = &self.notice {
            ui.colored_label(
                if notice.error {
                    palette.danger
                } else {
                    palette.muted
                },
                &notice.message,
            );
        }
    }

    fn sign_in(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let mut mode = None;
        let width = ui.available_width().min(343.0);
        ui.add_space(((ui.available_height() - 376.0) / 2.0).max(0.0));
        ui.vertical_centered(|ui| {
            ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                brand(ui, palette);
                ui.add_space(4.0);
                ui.label(semibold("Вход", 23.0));
                ui.add_space(5.0);
                ui.add_enabled_ui(!self.pending && !self.unavailable, |ui| {
                    egui::Frame::new()
                        .fill(palette.sidebar)
                        .stroke(Stroke::new(1.0_f32, palette.line))
                        .corner_radius(10)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(semibold("Supabase", 11.5).color(palette.muted));
                            field(
                                ui,
                                "URL проекта",
                                &mut self.connection.url,
                                "https://project.supabase.co",
                                false,
                            );
                            field(
                                ui,
                                "Публичный ключ",
                                &mut self.connection.key,
                                "sb_publishable_…",
                                false,
                            );
                        });
                    field(ui, "Email", &mut self.connection.email, "", false);
                    let password = field(ui, "Пароль", &mut self.password, "", true);
                    let submit = password.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    if ui
                        .add_sized([width, 34.0], palette.primary("Войти"))
                        .clicked()
                        || submit
                    {
                        mode = Some(AuthMode::Login);
                    }
                    ui.vertical_centered(|ui| {
                        if ui
                            .add(egui::Button::new("Зарегистрироваться").frame(false))
                            .clicked()
                        {
                            mode = Some(AuthMode::Signup);
                        }
                    });
                });
                if self.pending {
                    ui.spinner();
                }
                self.show_notice(ui, palette);
            });
        });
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
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        egui::TopBottomPanel::bottom("account")
            .show_separator_line(false)
            .exact_height(40.0)
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                ui.separator();
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 34.0).max(1.0);
                    let email = self.email.as_deref().unwrap_or_default();
                    line_label(
                        ui,
                        vec2(width, 25.0),
                        RichText::new(email).size(12.0).color(palette.muted),
                        egui::Sense::hover(),
                    )
                    .on_hover_text(email);
                    if icon_button(ui, palette, Icon::Leave, "Выйти", !self.pending).clicked()
                    {
                        self.send(Request::SignOut);
                    }
                });
            });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            brand(ui, palette);
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(semibold("ПРОЕКТЫ", 11.0).color(palette.muted));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    ui,
                    palette,
                    Icon::Add,
                    "Добавить проект",
                    self.home.is_some() && !self.pending,
                )
                .clicked()
                {
                    self.open_editor(Editor::rename(EditKind::Project, String::new(), None));
                }
            });
        });
        ui.add_enabled_ui(!self.pending, |ui| self.projects(ui, palette));
    }

    fn projects(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let Some(home) = &self.home else { return };
        if home.dashboard.projects.is_empty() {
            ui.weak("Добавьте первый проект.");
            return;
        }
        let mut project_id = self.project;
        let mut tag_id = self.tag;
        let mut editor = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                for project in &home.dashboard.projects {
                    let selected = project_id == Some(project.id);
                    egui::Frame::new()
                        .corner_radius(7)
                        .fill(if selected {
                            palette.tint
                        } else {
                            egui::Color32::TRANSPARENT
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                let fill = (ui.available_width()
                                    - if selected { 57.0 } else { 5.0 })
                                .max(1.0);
                                let label = if selected {
                                    semibold(&project.name, 13.0)
                                } else {
                                    RichText::new(&project.name)
                                };
                                if line_label(ui, vec2(fill, 29.0), label, egui::Sense::click())
                                    .on_hover_text(&project.name)
                                    .clicked()
                                    && !selected
                                {
                                    project_id = Some(project.id);
                                    tag_id = None;
                                }
                                if selected {
                                    if icon_button(
                                        ui,
                                        palette,
                                        Icon::Edit,
                                        "Переименовать проект",
                                        true,
                                    )
                                    .clicked()
                                    {
                                        editor = Some(Editor::rename(
                                            EditKind::Project,
                                            project.name.clone(),
                                            Some(project.id),
                                        ));
                                    }
                                    if icon_button(ui, palette, Icon::Trash, "Удалить проект", true)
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
                        });
                    if selected {
                        ui.indent(project.id, |ui| {
                            for tag in home
                                .dashboard
                                .tags
                                .iter()
                                .filter(|tag| tag.project_id == project.id)
                            {
                                let selected = tag_id == Some(tag.id);
                                let row = egui::Rect::from_min_size(
                                    ui.cursor().min,
                                    vec2(ui.available_width(), 28.0),
                                );
                                let actions = selected || ui.rect_contains_pointer(row);
                                egui::Frame::new()
                                    .corner_radius(6)
                                    .fill(if selected {
                                        palette.hover
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    })
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (slot, _) = ui.allocate_exact_size(
                                                vec2(18.0, 20.0),
                                                egui::Sense::hover(),
                                            );
                                            Icon::Tag.paint(
                                                ui.painter(),
                                                slot.center(),
                                                palette.dim,
                                            );
                                            let width = (ui.available_width()
                                                - if actions { 55.0 } else { 2.0 })
                                            .max(1.0);
                                            let label =
                                                RichText::new(&tag.name).color(if selected {
                                                    palette.text
                                                } else {
                                                    palette.muted
                                                });
                                            if line_label(
                                                ui,
                                                vec2(width, 25.0),
                                                label,
                                                egui::Sense::click(),
                                            )
                                            .on_hover_text(&tag.name)
                                            .clicked()
                                            {
                                                tag_id = if selected { None } else { Some(tag.id) };
                                            }
                                            if actions {
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    Icon::Edit,
                                                    "Переименовать тег",
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    editor = Some(Editor::rename(
                                                        EditKind::Tag(project.id),
                                                        tag.name.clone(),
                                                        Some(tag.id),
                                                    ));
                                                }
                                                if icon_button(
                                                    ui,
                                                    palette,
                                                    Icon::Trash,
                                                    "Удалить тег",
                                                    true,
                                                )
                                                .clicked()
                                                {
                                                    editor = Some(Editor::delete(
                                                        "Удалить тег?",
                                                        tag.name.clone(),
                                                        Action::DeleteTag { id: tag.id },
                                                    ));
                                                }
                                            }
                                        });
                                    });
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("+ Тег").color(palette.muted))
                                        .frame(false),
                                )
                                .clicked()
                            {
                                editor = Some(Editor::rename(
                                    EditKind::Tag(project.id),
                                    String::new(),
                                    None,
                                ));
                            }
                        });
                    }
                }
            });
        self.project = project_id;
        self.tag = tag_id;
        if let Some(editor) = editor {
            self.open_editor(editor);
        }
    }

    fn timer(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let mut action = None;
        palette.card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let data = self.home.as_ref().map(|home| &home.dashboard);
            if let Some((data, entry)) =
                data.and_then(|data| data.active.as_ref().map(|entry| (data, entry)))
            {
                let started = local_time(&entry.started_at);
                let elapsed = started.map_or(0, |start| {
                    let elapsed = (data.now_ms as i64)
                        .saturating_sub(start.timestamp_millis())
                        .saturating_add(self.synced_at.elapsed().as_millis() as i64);
                    elapsed.max(0) as u64 / 1000
                });
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 101.0).max(1.0);
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            ui.horizontal(|ui| {
                                let (dot, _) =
                                    ui.allocate_exact_size(vec2(7.0, 7.0), egui::Sense::hover());
                                ui.painter()
                                    .circle_filled(dot.center(), 3.5, palette.accent);
                                let mut caption = entry_name(data, entry);
                                if let Some(start) = started {
                                    caption.push_str(&format!("  ·  с {}", start.format("%H:%M")));
                                }
                                ui.add(
                                    egui::Label::new(RichText::new(&caption).size(12.5).weak())
                                        .truncate(),
                                )
                                .on_hover_text(caption);
                            });
                            ui.label(RichText::new(clock(elapsed, true)).monospace().size(47.0));
                        },
                    );
                    if timer_button(ui, palette, true, true).clicked() {
                        action = Some(Action::Stop { id: entry.id });
                    }
                });
                return;
            }

            ui.label(
                RichText::new("00:00:00")
                    .monospace()
                    .size(47.0)
                    .color(palette.dim),
            );
            ui.add_space(3.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 53.0),
                Layout::left_to_right(Align::BOTTOM),
                |ui| {
                    ui.spacing_mut().interact_size.y = 35.0;
                    let field_space = (ui.available_width() - 110.0).max(132.0);
                    let project_width = (field_space * 0.55).min(176.0);
                    let tag_width = (field_space - project_width).min(151.0);
                    let selected = self.project;
                    let projects = data.map_or(&[][..], |data| data.projects.as_slice());
                    ui.vertical(|ui| {
                        let label = ui.weak("Проект");
                        ui.add_enabled_ui(!projects.is_empty(), |ui| {
                            egui::ComboBox::from_id_salt("timer-project")
                                .selected_text(
                                    projects
                                        .iter()
                                        .find(|project| Some(project.id) == selected)
                                        .map_or("Выберите проект", |project| {
                                            project.name.as_str()
                                        }),
                                )
                                .width(project_width)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for project in projects {
                                        ui.selectable_value(
                                            &mut self.project,
                                            Some(project.id),
                                            &project.name,
                                        );
                                    }
                                })
                                .response
                                .labelled_by(label.id);
                        });
                    });
                    if selected != self.project {
                        self.tag = None;
                    }
                    let tags = data.map_or(&[][..], |data| data.tags.as_slice());
                    let belongs = |tag: &&tagtime::Tag| Some(tag.project_id) == self.project;
                    ui.vertical(|ui| {
                        let label = ui.weak("Тег");
                        let tag = tags
                            .iter()
                            .filter(belongs)
                            .find(|tag| Some(tag.id) == self.tag);
                        ui.add_enabled_ui(tags.iter().any(|tag| belongs(&tag)), |ui| {
                            egui::ComboBox::from_id_salt("timer-tag")
                                .selected_text(tag.map_or("Без тега", |tag| tag.name.as_str()))
                                .width(tag_width)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.tag, None, "Без тега");
                                    for tag in tags.iter().filter(belongs) {
                                        ui.selectable_value(&mut self.tag, Some(tag.id), &tag.name);
                                    }
                                })
                                .response
                                .labelled_by(label.id);
                        });
                    });
                    ui.add_space((ui.available_width() - 98.0).max(0.0));
                    if timer_button(ui, palette, false, self.project.is_some()).clicked()
                        && let Some(project_id) = self.project
                    {
                        action = Some(Action::Start {
                            id: Uuid::new_v4(),
                            project_id,
                            tag_id: self.tag,
                        });
                    }
                },
            );
        });
        if let Some(action) = action {
            self.send(Request::Change { action, page: 0 });
        }
    }

    fn history(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let page = self.home.as_ref().map_or(0, |home| home.page);
        let has_more = self
            .home
            .as_ref()
            .is_some_and(|home| home.dashboard.has_more);
        let mut next = None;
        let mut editor = None;
        ui.horizontal(|ui| {
            ui.add_space(9.0);
            ui.label(semibold("История", 15.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if icon_button(
                    ui,
                    palette,
                    Icon::Next,
                    "Следующая страница",
                    !self.pending && has_more,
                )
                .clicked()
                {
                    next = Some(page + 1);
                }
                ui.label(
                    RichText::new((page + 1).to_string())
                        .monospace()
                        .size(12.0)
                        .color(palette.muted),
                );
                if icon_button(
                    ui,
                    palette,
                    Icon::Previous,
                    "Предыдущая страница",
                    !self.pending && page > 0,
                )
                .clicked()
                {
                    next = Some(page - 1);
                }
                ui.separator();
                if self.pending {
                    ui.spinner();
                } else if icon_button(ui, palette, Icon::Refresh, "Обновить", true).clicked()
                {
                    next = Some(page);
                }
            });
        });
        if let Some(page) = next {
            self.send(Request::Load(page));
        }
        let Some(home) = &self.home else { return };
        if home.dashboard.history.is_empty() {
            ui.add_space(7.0);
            ui.horizontal(|ui| {
                ui.add_space(9.0);
                ui.weak("Здесь появятся завершённые записи.");
            });
            return;
        }
        ui.add_enabled_ui(!self.pending, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("history", page))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let rows: Vec<_> = home.dashboard.history.iter().map(HistoryRow::new).collect();
                    let today = Local::now().date_naive();
                    for group in rows.chunk_by(|a, b| a.date() == b.date()) {
                        ui.add_space(7.0);
                        ui.horizontal(|ui| {
                            ui.add_space(9.0);
                            ui.label(semibold(day_label(group[0].date(), today), 12.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(12.0);
                                let seconds = group.iter().map(|row| row.seconds).sum();
                                ui.label(
                                    RichText::new(short_duration(seconds))
                                        .monospace()
                                        .size(11.5)
                                        .weak(),
                                )
                                .on_hover_text("Сумма записей на этой странице");
                            });
                        });
                        for row in group {
                            if history_row(ui, palette, &home.dashboard, row) {
                                editor = Some(Editor::delete(
                                    "Удалить запись?",
                                    format!(
                                        "{} · {}",
                                        entry_name(&home.dashboard, row.entry),
                                        clock(row.seconds, false)
                                    ),
                                    Action::DeleteEntry { id: row.entry.id },
                                ));
                            }
                        }
                    }
                });
        });
        if let Some(editor) = editor {
            self.open_editor(editor);
        }
    }

    fn show_editor(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let mut cancel = false;
        let mut submit = false;
        let notice = &self.notice;
        let response = egui::Modal::new(egui::Id::new("editor"))
            .frame(palette.card())
            .show(ctx, |ui| {
                ui.set_width(296.0);
                ui.label(semibold(editor.title, 17.0));
                ui.add_space(5.0);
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
                            ui.weak(name.as_str());
                            ui.weak("Это действие нельзя отменить.");
                        }
                    }
                    if let Some(notice) = notice {
                        ui.colored_label(palette.danger, &notice.message);
                    }
                    ui.add_space(6.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let button = match editor.input {
                            EditorInput::Name { .. } => palette.primary("Сохранить"),
                            EditorInput::Delete { .. } => palette.danger_button("Удалить"),
                        };
                        submit |= ui.add(button).clicked();
                        cancel = ui.button("Отмена").clicked();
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

fn line_label(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    text: impl Into<egui::WidgetText>,
    sense: egui::Sense,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let text = text.into();
    if sense.senses_click() {
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::SelectableLabel,
                response.enabled(),
                text.text(),
            )
        });
    }
    if ui.is_rect_visible(rect) {
        let galley = text.into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            rect.width(),
            egui::TextStyle::Body,
        );
        let pos = rect.left_center() - vec2(0.0, galley.size().y / 2.0);
        ui.painter()
            .with_clip_rect(rect)
            .galley(pos, galley, ui.visuals().text_color());
    }
    response
}

fn field(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    placeholder: &str,
    password: bool,
) -> egui::Response {
    let label = ui.label(RichText::new(label).size(12.0).weak());
    ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(f32::INFINITY)
            .min_size(vec2(1.0, 30.0))
            .password(password)
            .hint_text(placeholder),
    )
    .labelled_by(label.id)
}

fn local_time(raw: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|time| time.with_timezone(&Local))
}

fn entry_names<'a>(data: &'a Dashboard, entry: &Entry) -> (&'a str, Option<&'a str>) {
    let project = data
        .projects
        .iter()
        .find(|project| project.id == entry.project_id)
        .map_or("Проект", |project| project.name.as_str());
    let tag = data
        .tags
        .iter()
        .find(|tag| Some(tag.id) == entry.tag_id)
        .map(|tag| tag.name.as_str());
    (project, tag)
}

fn entry_name(data: &Dashboard, entry: &Entry) -> String {
    let (project, tag) = entry_names(data, entry);
    tag.map_or_else(|| project.to_owned(), |tag| format!("{project} / {tag}"))
}

fn clock(seconds: u64, pad_hours: bool) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if pad_hours {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

fn short_duration(seconds: u64) -> String {
    if seconds < 60 {
        return format!("{seconds} с");
    }
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    match (hours, minutes) {
        (0, minutes) => format!("{minutes} мин"),
        (hours, 0) => format!("{hours} ч"),
        (hours, minutes) => format!("{hours} ч {minutes} мин"),
    }
}

fn day_label(day: Option<NaiveDate>, today: NaiveDate) -> String {
    match day {
        Some(day) if day == today => "Сегодня".to_owned(),
        Some(day) if today.pred_opt() == Some(day) => format!("Вчера, {}", day.format("%d.%m")),
        Some(day) => day.format("%d.%m.%Y").to_string(),
        None => "Дата неизвестна".to_owned(),
    }
}

struct HistoryRow<'a> {
    entry: &'a Entry,
    start: Option<DateTime<Local>>,
    end: Option<DateTime<Local>>,
    seconds: u64,
}

impl<'a> HistoryRow<'a> {
    fn new(entry: &'a Entry) -> Self {
        let start = local_time(&entry.started_at);
        let end = entry.stopped_at.as_deref().and_then(local_time);
        let seconds = start
            .zip(end)
            .map_or(0, |(start, end)| (end - start).num_seconds().max(0) as u64);
        Self {
            entry,
            start,
            end,
            seconds,
        }
    }

    fn date(&self) -> Option<NaiveDate> {
        self.start.map(|start| start.date_naive())
    }

    fn interval(&self) -> String {
        match (self.start, self.end) {
            (Some(start), Some(end)) => {
                let next_day = if end.date_naive() > start.date_naive() {
                    " +"
                } else {
                    ""
                };
                format!(
                    "{}–{}{next_day}",
                    start.format("%H:%M"),
                    end.format("%H:%M")
                )
            }
            _ => "—".to_owned(),
        }
    }
}

fn history_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    data: &Dashboard,
    row: &HistoryRow<'_>,
) -> bool {
    let rect = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 33.0));
    let hovered = ui.rect_contains_pointer(rect);
    let fill = if hovered {
        palette.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let text = RichText::new(row.interval()).monospace().size(11.5).weak();
                line_label(ui, vec2(89.0, 27.0), text, egui::Sense::hover());
                let width = (ui.available_width() - 90.0).max(1.0);
                let (project, tag) = entry_names(data, row.entry);
                let mut job = egui::text::LayoutJob::default();
                let font = egui::FontId::proportional(13.0);
                job.append(
                    project,
                    0.0,
                    egui::TextFormat::simple(font.clone(), palette.text),
                );
                if let Some(tag) = tag {
                    job.append(
                        " / ",
                        0.0,
                        egui::TextFormat::simple(font.clone(), palette.dim),
                    );
                    job.append(tag, 0.0, egui::TextFormat::simple(font, palette.muted));
                }
                line_label(ui, vec2(width, 27.0), job, egui::Sense::hover())
                    .on_hover_text(entry_name(data, row.entry));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let delete = icon_button_revealed(
                        ui,
                        palette,
                        Icon::Trash,
                        "Удалить запись",
                        true,
                        hovered,
                    )
                    .clicked();
                    ui.label(
                        RichText::new(clock(row.seconds, false))
                            .monospace()
                            .size(12.0),
                    );
                    delete
                })
                .inner
            })
            .inner
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_timer_leaves_room_for_history_in_the_small_window() {
        let ctx = egui::Context::default();
        crate::style::configure(&ctx);
        let (requests, _inbox) = tokio::sync::mpsc::unbounded_channel();
        let (_outbox, replies) = std::sync::mpsc::channel();
        let mut desktop = Desktop {
            worker: crate::Worker { requests, replies },
            connection: crate::Connection::default(),
            saved_connection: crate::Connection::default(),
            password: zeroize::Zeroizing::default(),
            email: Some("user@example.org".to_owned()),
            home: None,
            project: None,
            tag: None,
            synced_at: std::time::Instant::now(),
            pending: false,
            unavailable: false,
            notice: None,
            editor: None,
        };
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(620.0, 420.0),
                )),
                ..Default::default()
            },
            |ctx| desktop.show(ctx),
        );
        let history = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == "История" => Some(text.pos),
                _ => None,
            })
            .expect("history heading is visible");
        assert!(history.y < 260.0);
    }
}
