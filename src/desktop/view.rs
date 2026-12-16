use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime};
use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, vec2};
use tagtime::{Action, AuthMode, AuthRequest, Color, Dashboard, Entry, Project, Recent, Tag};
use uuid::Uuid;

use crate::{
    Desktop, Editor, Request,
    entry::{EntryForm, Field, StartForm, length_text},
    style::{
        Icon, Palette, brand, dot, icon_button, icon_button_colored, icon_button_revealed,
        semibold, timer_button,
    },
};

/// The most archived projects listed before the archive scrolls.
const ARCHIVE_ROWS: usize = 5;
const ARCHIVE_ROW_HEIGHT: f32 = 31.0;
const HISTORY_ROW_HEIGHT: f32 = 31.0;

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
                ui.add_enabled_ui(!self.pending, |ui| self.quick_start(ui, &palette));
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
                            ui.label(semibold("SUPABASE", 11.0).color(palette.muted));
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
                    ui.add_space(4.0);
                    ui.vertical_centered(|ui| {
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            "Нет аккаунта?",
                            0.0,
                            egui::TextFormat::simple(
                                egui::FontId::proportional(13.0),
                                palette.muted,
                            ),
                        );
                        job.append(
                            "Зарегистрироваться",
                            5.0,
                            egui::TextFormat::simple(
                                egui::FontId::new(13.0, crate::style::semibold_family()),
                                palette.text,
                            ),
                        );
                        if ui
                            .add(egui::Button::new(job).frame(false))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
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
        let archived = self.home.as_ref().map_or(0, |home| {
            home.dashboard
                .projects
                .iter()
                .filter(|project| project.archived)
                .count()
        });
        if archived > 0 {
            let rows = if self.archive_open {
                archived.min(ARCHIVE_ROWS) as f32 * ARCHIVE_ROW_HEIGHT + 4.0
            } else {
                0.0
            };
            egui::TopBottomPanel::bottom("archive")
                .show_separator_line(false)
                .exact_height(38.0 + rows)
                .frame(egui::Frame::NONE)
                .show_inside(ui, |ui| {
                    ui.add_enabled_ui(!self.pending, |ui| self.archive(ui, palette))
                });
        }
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
                    let color = self
                        .home
                        .as_ref()
                        .map_or(Color::Blue, |home| Color::suggest(&home.dashboard.projects));
                    self.open_editor(Editor::project(None, color));
                }
            });
        });
        ui.add_enabled_ui(!self.pending, |ui| self.projects(ui, palette));
    }

    fn archive(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let Some(home) = &self.home else { return };
        let projects: Vec<&Project> = home
            .dashboard
            .projects
            .iter()
            .filter(|project| project.archived)
            .collect();
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(6.0);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::click());
        let open = self.archive_open;
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                response.enabled(),
                open,
                "Архив",
            )
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            if response.hovered() || response.has_focus() {
                painter.rect_filled(rect, 7, palette.hover);
            }
            Icon::Archive.paint(painter, rect.left_center() + vec2(14.0, 0.0), palette.muted);
            painter.text(
                rect.left_center() + vec2(29.0, 0.0),
                egui::Align2::LEFT_CENTER,
                "Архив",
                egui::FontId::proportional(12.5),
                palette.muted,
            );
            painter.text(
                rect.right_center() - vec2(27.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                projects.len().to_string(),
                egui::FontId::monospace(11.5),
                palette.dim,
            );
            let chevron = if open { Icon::ChevronDown } else { Icon::Next };
            chevron.paint(painter, rect.right_center() - vec2(13.0, 0.0), palette.dim);
        }
        let toggle = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        let mut action = None;
        let mut editor = None;
        if open {
            ui.add_space(2.0);
            egui::ScrollArea::vertical()
                .id_salt("archive-list")
                .max_height(ARCHIVE_ROWS as f32 * ARCHIVE_ROW_HEIGHT)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 1.0);
                    for project in projects {
                        ui.horizontal(|ui| {
                            ui.add_space(6.0);
                            let (slot, _) =
                                ui.allocate_exact_size(vec2(8.0, 30.0), egui::Sense::hover());
                            dot(ui, slot.center(), palette.dim);
                            ui.add_space(3.0);
                            let width = (ui.available_width() - 30.0).max(1.0);
                            if line_label(
                                ui,
                                vec2(width, 30.0),
                                RichText::new(&project.name).color(palette.dim),
                                egui::Sense::click(),
                            )
                            .on_hover_text(&project.name)
                            .clicked()
                            {
                                editor = Some(Editor::project(Some(project), project.color));
                            }
                            if icon_button(ui, palette, Icon::Restore, "Вернуть из архива", true)
                                .clicked()
                            {
                                action = Some(Action::ArchiveProject {
                                    id: project.id,
                                    archived: false,
                                });
                            }
                        });
                    }
                });
        }
        if toggle {
            self.archive_open = !open;
        }
        if let Some(editor) = editor {
            self.open_editor(editor);
        }
        if let Some(action) = action {
            let page = self.home.as_ref().map_or(0, |home| home.page);
            self.send(Request::Change { action, page });
        }
    }

    fn projects(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let Some(home) = &self.home else { return };
        let data = &home.dashboard;
        if !data.projects.iter().any(|project| !project.archived) {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.weak("Добавьте первый проект.");
            });
            return;
        }
        let mut project_id = self.project;
        let mut tag_id = self.tag;
        let mut editor = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                for project in data.projects.iter().filter(|project| !project.archived) {
                    let selected = project_id == Some(project.id);
                    egui::Frame::new()
                        .corner_radius(7)
                        .fill(if selected {
                            palette.hover
                        } else {
                            Color32::TRANSPARENT
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                let (slot, _) =
                                    ui.allocate_exact_size(vec2(8.0, 29.0), egui::Sense::hover());
                                dot(ui, slot.center(), palette.swatch(project.color));
                                ui.add_space(3.0);
                                let fill = (ui.available_width()
                                    - if selected { 30.0 } else { 5.0 })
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
                                if selected
                                    && icon_button(
                                        ui,
                                        palette,
                                        Icon::Edit,
                                        "Настроить проект",
                                        true,
                                    )
                                    .clicked()
                                {
                                    editor = Some(Editor::project(Some(project), project.color));
                                }
                            });
                        });
                    if selected {
                        tag_list(ui, palette, |ui| {
                            for tag in data.tags.iter().filter(|tag| tag.project_id == project.id) {
                                if let Some(change) = tag_row(ui, palette, tag, &mut tag_id) {
                                    editor = Some(change);
                                }
                            }
                            if add_tag_button(ui, palette).clicked() {
                                editor = Some(Editor::tag(project.id, None));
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
        let mut edit_start = None;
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
                                let (slot, _) =
                                    ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::hover());
                                let color = data.color_of(entry.project_id, entry.tag_id);
                                dot(ui, slot.center(), palette.swatch(color));
                                let (project, tag) = entry_names(data, entry);
                                let mut job = name_job(palette, project, tag, 12.5);
                                if let Some(start) = started {
                                    job.append(
                                        &format!("· с {}", start.format("%H:%M")),
                                        6.0,
                                        egui::TextFormat::simple(
                                            egui::FontId::proportional(12.5),
                                            palette.dim,
                                        ),
                                    );
                                }
                                job.wrap.max_rows = 1;
                                job.wrap.break_anywhere = true;
                                let name_width = (ui.available_width() - 30.0).max(1.0);
                                ui.allocate_ui(vec2(name_width, 20.0), |ui| {
                                    ui.add(egui::Label::new(job).truncate())
                                        .on_hover_text(entry_name(data, entry));
                                });
                                if icon_button(ui, palette, Icon::Edit, "Изменить начало", true)
                                    .clicked()
                                {
                                    edit_start = StartForm::new(entry);
                                }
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
                    let projects: Vec<&Project> = data.map_or_else(Vec::new, |data| {
                        data.projects
                            .iter()
                            .filter(|project| !project.archived)
                            .collect()
                    });
                    ui.vertical(|ui| {
                        let label = ui.weak("Проект");
                        ui.add_enabled_ui(!projects.is_empty(), |ui| {
                            project_combo(
                                ui,
                                palette,
                                "timer-project",
                                project_width,
                                &projects,
                                &mut self.project,
                            )
                            .labelled_by(label.id);
                        });
                    });
                    if selected != self.project {
                        self.tag = None;
                    }
                    let tags: Vec<&Tag> = data.map_or_else(Vec::new, |data| {
                        data.tags
                            .iter()
                            .filter(|tag| Some(tag.project_id) == self.project)
                            .collect()
                    });
                    ui.vertical(|ui| {
                        let label = ui.weak("Тег");
                        ui.add_enabled_ui(!tags.is_empty(), |ui| {
                            tag_combo(ui, palette, "timer-tag", tag_width, &tags, &mut self.tag)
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
                            replace: None,
                        });
                    }
                },
            );
        });
        if let Some(action) = action {
            self.send(Request::Change { action, page: 0 });
        }
        if let Some(form) = edit_start {
            self.open_editor(Editor::Start(form));
        }
    }

    /// Chips for the latest project and tag pairs. A click starts the pair,
    /// stopping the running timer first.
    fn quick_start(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let Some(home) = &self.home else { return };
        let data = &home.dashboard;
        if data.recent.is_empty() {
            return;
        }
        let running = data.active.as_ref().map(|entry| Recent {
            project_id: entry.project_id,
            tag_id: entry.tag_id,
        });
        let mut picked = None;
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 5.0);
            ui.spacing_mut().button_padding = vec2(9.0, 5.0);
            for pair in &data.recent {
                let current = running == Some(*pair);
                let project = data
                    .project(pair.project_id)
                    .map_or("Проект", |project| project.name.as_str());
                let tag = data.tag(pair.tag_id).map(|tag| tag.name.as_str());
                let font = egui::FontId::proportional(12.5);
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    "●",
                    0.0,
                    egui::TextFormat::simple(
                        egui::FontId::proportional(10.0),
                        palette.swatch(data.color_of(pair.project_id, pair.tag_id)),
                    ),
                );
                job.append(
                    project,
                    6.0,
                    egui::TextFormat::simple(font.clone(), palette.text),
                );
                if let Some(tag) = tag {
                    job.append(
                        "/",
                        5.0,
                        egui::TextFormat::simple(font.clone(), palette.dim),
                    );
                    job.append(tag, 5.0, egui::TextFormat::simple(font, palette.muted));
                }
                job.wrap.max_rows = 1;
                job.wrap.max_width = 170.0;
                job.wrap.break_anywhere = true;
                let name =
                    tag.map_or_else(|| project.to_owned(), |tag| format!("{project} / {tag}"));
                let button = egui::Button::new(job)
                    .fill(if current {
                        palette.hover
                    } else {
                        palette.panel
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if current {
                            palette.accent
                        } else {
                            palette.line
                        },
                    ))
                    .corner_radius(14);
                let response = ui
                    .add_enabled(!current, button)
                    .on_hover_text(format!("Запустить: {name}"))
                    .on_disabled_hover_text("Уже идёт")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    picked = Some(*pair);
                }
            }
        });
        let Some(pair) = picked else { return };
        let replace = data.active.as_ref().map(|entry| entry.id);
        let page = home.page;
        self.project = Some(pair.project_id);
        self.tag = pair.tag_id;
        self.send(Request::Change {
            action: Action::Start {
                id: Uuid::new_v4(),
                project_id: pair.project_id,
                tag_id: pair.tag_id,
                replace,
            },
            page,
        });
    }

    fn history(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        let page = self.home.as_ref().map_or(0, |home| home.page);
        let has_more = self
            .home
            .as_ref()
            .is_some_and(|home| home.dashboard.has_more);
        let mut next = None;
        let mut picked = None;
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
        let data = &home.dashboard;
        if data.history.is_empty() {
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
                    let rows: Vec<_> = data.history.iter().map(HistoryRow::new).collect();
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
                            if let Some(choice) = history_row(ui, palette, data, row) {
                                picked = Some((choice, row.entry.clone()));
                            }
                        }
                    }
                });
        });
        let Some((choice, entry)) = picked else {
            return;
        };
        match choice {
            RowAction::Continue => {
                let replace = data.active.as_ref().map(|active| active.id);
                self.project = Some(entry.project_id);
                self.tag = entry.tag_id;
                self.send(Request::Change {
                    action: Action::Start {
                        id: Uuid::new_v4(),
                        project_id: entry.project_id,
                        tag_id: entry.tag_id,
                        replace,
                    },
                    page,
                });
            }
            RowAction::Edit => {
                if let Some(form) = EntryForm::new(&entry) {
                    self.open_editor(Editor::Entry(form));
                }
            }
            RowAction::Delete => {
                let name = format!(
                    "{} · {}",
                    entry_name(data, &entry),
                    clock(HistoryRow::new(&entry).seconds, false)
                );
                self.open_editor(Editor::delete(
                    "Удалить запись?",
                    name,
                    Action::DeleteEntry { id: entry.id },
                ));
            }
        }
    }

    fn show_editor(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let pending = self.pending;
        let notice = self.notice.as_ref();
        let data = self.home.as_ref().map(|home| &home.dashboard);
        let mut outcome = None;
        let width = match editor {
            Editor::Entry(_) => 396.0,
            Editor::Start(_) => 320.0,
            Editor::Project { .. } | Editor::Tag { .. } => 352.0,
            Editor::Delete { .. } => 296.0,
        };
        let response = egui::Modal::new(egui::Id::new("editor"))
            .frame(palette.card().inner_margin(egui::Margin::symmetric(22, 19)))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.label(semibold(editor.title(), 15.0));
                    if matches!(editor, Editor::Entry(_) | Editor::Start(_)) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, palette, Icon::Close, "Закрыть", !pending).clicked()
                            {
                                outcome = Some(Outcome::Cancel);
                            }
                        });
                    }
                });
                ui.add_space(6.0);
                ui.add_enabled_ui(!pending, |ui| {
                    let submit = match editor {
                        Editor::Project {
                            name, color, focus, ..
                        } => {
                            let submit = name_field(ui, name, focus);
                            ui.add_space(6.0);
                            ui.label(RichText::new("Цвет").size(12.0).weak());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for choice in Color::ALL {
                                    let swatch = palette.swatch(choice);
                                    if color_swatch(
                                        ui,
                                        palette,
                                        swatch,
                                        choice.label(),
                                        *color == choice,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        *color = choice;
                                    }
                                }
                            });
                            ui.label(
                                RichText::new("Теги без своего цвета берут цвет проекта.")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                            submit
                        }
                        Editor::Tag {
                            project_id,
                            name,
                            color,
                            focus,
                            ..
                        } => {
                            let submit = name_field(ui, name, focus);
                            ui.add_space(6.0);
                            ui.label(RichText::new("Цвет").size(12.0).weak());
                            let inherited = data
                                .and_then(|data| data.project(*project_id))
                                .map_or(Color::Blue, |project| project.color);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if color_swatch(
                                    ui,
                                    palette,
                                    palette.swatch(inherited),
                                    "Цвет проекта",
                                    color.is_none(),
                                    false,
                                )
                                .clicked()
                                {
                                    *color = None;
                                }
                                ui.add_space(6.0);
                                for choice in Color::ALL {
                                    let swatch = palette.swatch(choice);
                                    if color_swatch(
                                        ui,
                                        palette,
                                        swatch,
                                        choice.label(),
                                        *color == Some(choice),
                                        true,
                                    )
                                    .clicked()
                                    {
                                        *color = Some(choice);
                                    }
                                }
                            });
                            ui.label(
                                RichText::new("Первый вариант — цвет проекта.")
                                    .size(11.5)
                                    .color(palette.dim),
                            );
                            submit
                        }
                        Editor::Entry(form) => entry_form(ui, palette, data, form),
                        Editor::Start(form) => start_form(ui, palette, form),
                        Editor::Delete { name, .. } => {
                            ui.label(
                                RichText::new(format!("{name}. Это действие нельзя отменить."))
                                    .color(palette.muted),
                            );
                            false
                        }
                    };
                    if submit {
                        outcome = Some(Outcome::Submit);
                    }
                    if let Some(notice) = notice {
                        ui.add_space(2.0);
                        ui.colored_label(palette.danger, &notice.message);
                    }
                    ui.add_space(8.0);
                    if !matches!(editor, Editor::Delete { .. }) {
                        ui.separator();
                        ui.add_space(4.0);
                    }
                    if let Some(chosen) = editor_buttons(ui, palette, editor) {
                        outcome = Some(chosen);
                    }
                });
                if pending {
                    ui.spinner();
                }
            });
        if pending {
            return;
        }
        if outcome.is_none() && response.should_close() {
            outcome = Some(Outcome::Cancel);
        }
        let page = self.home.as_ref().map_or(0, |home| home.page);
        match outcome {
            None => {}
            Some(Outcome::Cancel) => {
                self.editor = None;
                self.notice = None;
            }
            Some(Outcome::Submit) => match self.editor.as_ref().map(Editor::action) {
                Some(Ok(action)) => self.send(Request::Change { action, page }),
                Some(Err(message)) => self.report(message, true),
                None => {}
            },
            Some(Outcome::Send(action)) => self.send(Request::Change { action, page }),
            Some(Outcome::Open(editor)) => {
                self.notice = None;
                self.editor = Some(*editor);
            }
        }
    }
}

enum Outcome {
    Cancel,
    Submit,
    Send(Action),
    Open(Box<Editor>),
}

/// The footer of a dialog: destructive and archive actions on the left, cancel and save on the right.
fn editor_buttons(ui: &mut egui::Ui, palette: &Palette, editor: &Editor) -> Option<Outcome> {
    let mut outcome = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().button_padding = vec2(12.0, 7.0);
        ui.spacing_mut().item_spacing.x = 6.0;
        let height = vec2(0.0, 34.0);
        if let Editor::Project {
            id: Some(id),
            archived,
            ..
        } = editor
        {
            let (label, icon) = if *archived {
                ("Из архива", Icon::Restore)
            } else {
                ("В архив", Icon::Archive)
            };
            let button = icon_text_button(ui, palette, icon, label, height.y);
            if button.clicked() {
                outcome = Some(Outcome::Send(Action::ArchiveProject {
                    id: *id,
                    archived: !archived,
                }));
            }
        }
        if let Some(confirm) = deletion(editor)
            && ui
                .add(
                    palette
                        .text_button("Удалить", palette.danger)
                        .min_size(height),
                )
                .clicked()
        {
            outcome = Some(Outcome::Open(Box::new(confirm)));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = match editor {
                Editor::Delete { .. } => palette.danger_button("Удалить"),
                _ => palette.primary("Сохранить"),
            };
            if ui.add(button.min_size(height)).clicked() {
                outcome = Some(Outcome::Submit);
            }
            if ui
                .add(palette.secondary("Отмена").min_size(height))
                .clicked()
            {
                outcome = Some(Outcome::Cancel);
            }
        });
    });
    outcome
}

/// A frameless button with an icon before its text, such as "В архив".
fn icon_text_button(
    ui: &mut egui::Ui,
    palette: &Palette,
    icon: Icon,
    label: &str,
    height: f32,
) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, palette.muted);
    let size = vec2(galley.size().x + 40.0, height);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, 8, palette.hover);
        }
        icon.paint(painter, rect.left_center() + vec2(17.0, 0.0), palette.muted);
        let text = rect.left_center() + vec2(30.0, -galley.size().y / 2.0);
        painter.galley(text, galley, palette.muted);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The confirmation that deletes what a dialog edits, if it already exists.
fn deletion(editor: &Editor) -> Option<Editor> {
    let (title, name, action) = match editor {
        Editor::Project {
            id: Some(id), name, ..
        } => (
            "Удалить проект?",
            name.clone(),
            Action::DeleteProject { id: *id },
        ),
        Editor::Tag {
            id: Some(id), name, ..
        } => ("Удалить тег?", name.clone(), Action::DeleteTag { id: *id }),
        Editor::Entry(form) => (
            "Удалить запись?",
            format!("Запись {} {}", form.start_date, form.start_time),
            Action::DeleteEntry { id: form.id },
        ),
        _ => return None,
    };
    Some(Editor::delete(title, name, action))
}

/// The name input of the project and tag dialogs. Returns true when Enter submits it.
fn name_field(ui: &mut egui::Ui, name: &mut String, focus: &mut bool) -> bool {
    let input = field(ui, "Название", name, "", false);
    if std::mem::take(focus) {
        input.request_focus();
    }
    input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
}

/// The fields of an entry: project, tag, start, end, duration and the day timeline.
fn entry_form(
    ui: &mut egui::Ui,
    palette: &Palette,
    data: Option<&Dashboard>,
    form: &mut EntryForm,
) -> bool {
    let empty = Vec::new();
    let projects: Vec<&Project> = data.map_or(empty, |data| {
        data.projects
            .iter()
            .filter(|project| !project.archived || project.id == form.project)
            .collect()
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 35.0;
        let half = (ui.available_width() - 10.0) / 2.0;
        let before = form.project;
        ui.vertical(|ui| {
            ui.set_width(half);
            let label = ui.label(RichText::new("Проект").size(12.0).weak());
            let mut selected = Some(form.project);
            project_combo(ui, palette, "entry-project", half, &projects, &mut selected)
                .labelled_by(label.id);
            form.project = selected.unwrap_or(form.project);
        });
        if before != form.project {
            form.tag = None;
        }
        let tags: Vec<&Tag> = data.map_or_else(Vec::new, |data| {
            data.tags
                .iter()
                .filter(|tag| tag.project_id == form.project)
                .collect()
        });
        ui.vertical(|ui| {
            ui.set_width(half);
            let label = ui.label(RichText::new("Тег").size(12.0).weak());
            ui.add_enabled_ui(!tags.is_empty(), |ui| {
                tag_combo(ui, palette, "entry-tag", half, &tags, &mut form.tag)
                    .labelled_by(label.id);
            });
        });
    });
    ui.add_space(8.0);
    let mut submit = false;
    egui::Grid::new("entry-times")
        .num_columns(2)
        .spacing(vec2(12.0, 8.0))
        .min_col_width(84.0)
        .show(ui, |ui| {
            for (label, field) in [("Начало", Field::Start), ("Конец", Field::End)] {
                let label = ui.label(RichText::new(label).size(12.0).weak());
                ui.horizontal(|ui| {
                    let invalid = form.invalid(field);
                    let (date, time) = match field {
                        Field::Start => (&mut form.start_date, &mut form.start_time),
                        _ => (&mut form.end_date, &mut form.end_time),
                    };
                    let date = time_input(ui, palette, date, 116.0, invalid, "ДД.ММ.ГГГГ")
                        .labelled_by(label.id);
                    let time =
                        time_input(ui, palette, time, 76.0, invalid, "ЧЧ:ММ").labelled_by(label.id);
                    submit |= entered(ui, &date) || entered(ui, &time);
                    if date.changed() || time.changed() {
                        form.changed(field);
                    }
                });
                ui.end_row();
            }
            let label = ui.label(RichText::new("Длительность").size(12.0).weak());
            ui.horizontal(|ui| {
                let invalid = form.invalid(Field::Duration);
                let input = time_input(ui, palette, &mut form.duration, 100.0, invalid, "Ч:ММ:СС")
                    .labelled_by(label.id);
                submit |= entered(ui, &input);
                if input.changed() {
                    form.changed(Field::Duration);
                }
                ui.label(
                    RichText::new("сдвигает конец")
                        .size(12.0)
                        .color(palette.dim),
                );
            });
            ui.end_row();
        });
    if let Some(data) = data {
        ui.add_space(10.0);
        day_timeline(ui, palette, data, form);
    }
    submit
}

/// The start of the running timer: date and time, with the elapsed time it gives.
fn start_form(ui: &mut egui::Ui, palette: &Palette, form: &mut StartForm) -> bool {
    let mut submit = false;
    let label = ui.label(RichText::new("Начало").size(12.0).weak());
    ui.horizontal(|ui| {
        let invalid = form.invalid();
        let date = time_input(ui, palette, &mut form.date, 116.0, invalid, "ДД.ММ.ГГГГ")
            .labelled_by(label.id);
        let time =
            time_input(ui, palette, &mut form.time, 76.0, invalid, "ЧЧ:ММ").labelled_by(label.id);
        if std::mem::take(&mut form.focus) {
            time.request_focus();
        }
        submit |= entered(ui, &date) || entered(ui, &time);
        if date.changed() || time.changed() {
            form.changed();
        }
    });
    let hint = match form.elapsed(Local::now()) {
        Some(length) if length >= chrono::TimeDelta::zero() => {
            format!("На таймере станет {}", length_text(length))
        }
        Some(_) => "Начало в будущем".to_owned(),
        None => "Таймер продолжит идти от нового начала".to_owned(),
    };
    ui.label(RichText::new(hint).size(12.0).color(palette.dim));
    submit
}

fn entered(ui: &egui::Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
}

fn time_input(
    ui: &mut egui::Ui,
    palette: &Palette,
    value: &mut String,
    width: f32,
    invalid: bool,
    hint: &str,
) -> egui::Response {
    let response = ui.add(
        egui::TextEdit::singleline(value)
            .font(egui::FontId::monospace(13.0))
            .desired_width(width - 20.0)
            .min_size(vec2(width, 32.0))
            .margin(egui::Margin::symmetric(10, 4))
            .vertical_align(Align::Center)
            .char_limit(16)
            .hint_text(hint),
    );
    if invalid {
        ui.painter().rect_stroke(
            response.rect,
            7,
            Stroke::new(1.0_f32, palette.danger),
            egui::StrokeKind::Inside,
        );
    }
    response
}

/// A 24-hour bar for the entry's start day: the entry in its colour, other entries in grey.
fn day_timeline(ui: &mut egui::Ui, palette: &Palette, data: &Dashboard, form: &EntryForm) {
    let Some(start) = form.start() else { return };
    let midnight = start.date().and_time(chrono::NaiveTime::MIN);
    let width = ui.available_width();
    let (bar, _) = ui.allocate_exact_size(vec2(width, 8.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(bar, 4, palette.hover);
    let share =
        |time: NaiveDateTime| ((time - midnight).num_seconds() as f32 / 86_400.0).clamp(0.0, 1.0);
    let segment = |from: NaiveDateTime, to: NaiveDateTime, color: Color32| {
        let (a, b) = (share(from), share(to));
        if b <= 0.0 || a >= 1.0 || to < from {
            return;
        }
        let left = bar.left() + a * width;
        let right = (bar.left() + b * width).max(left + 3.0).min(bar.right());
        painter.rect_filled(
            egui::Rect::from_x_y_ranges(left..=right, bar.y_range()),
            4,
            color,
        );
    };
    let naive = |raw: &str| local_time(raw).map(|time| time.naive_local());
    for entry in data.history.iter().filter(|entry| entry.id != form.id) {
        if let (Some(from), Some(to)) = (
            naive(&entry.started_at),
            entry.stopped_at.as_deref().and_then(naive),
        ) && to > midnight
        {
            segment(from, to, palette.line);
        }
    }
    let color = palette.swatch(data.color_of(form.project, form.tag));
    segment(start, form.end().unwrap_or(start).max(start), color);
    ui.add_space(2.0);
    let (labels, _) = ui.allocate_exact_size(vec2(width, 14.0), egui::Sense::hover());
    for (index, text) in ["00:00", "06:00", "12:00", "18:00", "24:00"]
        .iter()
        .enumerate()
    {
        let (x, align) = match index {
            0 => (labels.left(), egui::Align2::LEFT_CENTER),
            4 => (labels.right(), egui::Align2::RIGHT_CENTER),
            _ => (
                labels.left() + width * index as f32 / 4.0,
                egui::Align2::CENTER_CENTER,
            ),
        };
        ui.painter().text(
            egui::pos2(x, labels.center().y),
            align,
            *text,
            egui::FontId::monospace(11.0),
            palette.dim,
        );
    }
}

/// A round colour choice. `filled` is false for the "use the project colour" option.
fn color_swatch(
    ui: &mut egui::Ui,
    palette: &Palette,
    color: Color32,
    label: &str,
    selected: bool,
    filled: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            response.enabled(),
            selected,
            label,
        )
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let center = rect.center();
        if filled {
            painter.circle_filled(center, 11.0, color);
        } else {
            painter.circle_stroke(center, 10.0, Stroke::new(2.0_f32, color));
            painter.line_segment(
                [center + vec2(-5.0, 5.0), center + vec2(5.0, -5.0)],
                Stroke::new(1.5_f32, color),
            );
        }
        if selected {
            painter.circle_stroke(center, 14.0, Stroke::new(2.0_f32, color));
        } else if response.hovered() || response.has_focus() {
            painter.circle_stroke(center, 14.0, Stroke::new(1.0_f32, palette.line));
        }
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What a combo box option shows before its text.
#[derive(Clone, Copy)]
enum Mark {
    None,
    Dot(Color32),
    Hash(Color32),
}

fn marked_text(text: &str, mark: Mark) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let indent = if matches!(mark, Mark::None) {
        0.0
    } else {
        17.0
    };
    job.append(
        text,
        indent,
        egui::TextFormat::simple(egui::FontId::proportional(13.0), Color32::PLACEHOLDER),
    );
    job
}

fn paint_mark(ui: &egui::Ui, rect: egui::Rect, mark: Mark) {
    let center = egui::pos2(
        rect.left() + ui.spacing().button_padding.x + 5.0,
        rect.center().y,
    );
    match mark {
        Mark::None => {}
        Mark::Dot(color) => dot(ui, center, color),
        Mark::Hash(color) => Icon::Hash.paint(ui.painter(), center, color),
    }
}

fn marked_combo(
    ui: &mut egui::Ui,
    palette: &Palette,
    salt: &str,
    width: f32,
    value: &mut Option<Uuid>,
    options: &[(Option<Uuid>, Mark, &str)],
    placeholder: &str,
) -> egui::Response {
    let (mark, text) = options
        .iter()
        .find(|(id, ..)| id == value)
        .map_or((Mark::None, placeholder), |(_, mark, text)| (*mark, *text));
    let response = egui::ComboBox::from_id_salt(salt)
        .selected_text(marked_text(text, mark))
        .width(width)
        .truncate()
        .icon(chevron(palette.muted))
        .show_ui(ui, |ui| {
            for (id, mark, text) in options {
                let option = ui.selectable_label(value == id, marked_text(text, *mark));
                paint_mark(ui, option.rect, *mark);
                if option.clicked() {
                    *value = *id;
                }
            }
        })
        .response;
    paint_mark(ui, response.rect, mark);
    response
}

fn project_combo(
    ui: &mut egui::Ui,
    palette: &Palette,
    salt: &str,
    width: f32,
    projects: &[&Project],
    value: &mut Option<Uuid>,
) -> egui::Response {
    let options: Vec<_> = projects
        .iter()
        .map(|project| {
            (
                Some(project.id),
                Mark::Dot(palette.swatch(project.color)),
                project.name.as_str(),
            )
        })
        .collect();
    marked_combo(ui, palette, salt, width, value, &options, "Выберите проект")
}

fn tag_combo(
    ui: &mut egui::Ui,
    palette: &Palette,
    salt: &str,
    width: f32,
    tags: &[&Tag],
    value: &mut Option<Uuid>,
) -> egui::Response {
    let options: Vec<_> = std::iter::once((None, Mark::None, "Без тега"))
        .chain(tags.iter().map(|tag| {
            (
                Some(tag.id),
                Mark::Hash(tag_color(palette, tag)),
                tag.name.as_str(),
            )
        }))
        .collect();
    marked_combo(ui, palette, salt, width, value, &options, "Без тега")
}

fn tag_color(palette: &Palette, tag: &Tag) -> Color32 {
    tag.color.map_or(palette.dim, |color| palette.swatch(color))
}

/// A tag in the sidebar tree. Returns a dialog to open when its actions are used.
fn tag_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    tag: &Tag,
    selection: &mut Option<Uuid>,
) -> Option<Editor> {
    let selected = *selection == Some(tag.id);
    let row = egui::Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 26.0));
    let hovered = ui.rect_contains_pointer(row);
    let mut editor = None;
    egui::Frame::new()
        .corner_radius(6)
        .fill(if selected || hovered {
            palette.hover
        } else {
            Color32::TRANSPARENT
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let (slot, _) = ui.allocate_exact_size(vec2(20.0, 24.0), egui::Sense::hover());
                Icon::Hash.paint(ui.painter(), slot.center(), tag_color(palette, tag));
                let width = (ui.available_width() - 52.0).max(1.0);
                let label = if selected {
                    semibold(&tag.name, 13.0).color(palette.text)
                } else {
                    RichText::new(&tag.name).color(palette.muted)
                };
                if line_label(ui, vec2(width, 24.0), label, egui::Sense::click())
                    .on_hover_text(&tag.name)
                    .clicked()
                {
                    *selection = if selected { None } else { Some(tag.id) };
                }
                if icon_button_revealed(ui, palette, Icon::Edit, "Настроить тег", true, hovered)
                    .clicked()
                {
                    editor = Some(Editor::tag(tag.project_id, Some(tag)));
                }
                if icon_button_revealed(ui, palette, Icon::Close, "Удалить тег", true, hovered)
                    .clicked()
                {
                    editor = Some(Editor::delete(
                        "Удалить тег?",
                        tag.name.clone(),
                        Action::DeleteTag { id: tag.id },
                    ));
                }
            });
        });
    editor
}

fn chevron(
    color: egui::Color32,
) -> impl FnOnce(&egui::Ui, egui::Rect, &egui::style::WidgetVisuals, bool) + 'static {
    move |ui, rect, _, _| Icon::ChevronDown.paint(ui.painter(), rect.center(), color)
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
            .min_size(vec2(1.0, 32.0))
            .margin(egui::Margin::symmetric(10, 4))
            .vertical_align(Align::Center)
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
    const MONTHS: [&str; 12] = [
        "января",
        "февраля",
        "марта",
        "апреля",
        "мая",
        "июня",
        "июля",
        "августа",
        "сентября",
        "октября",
        "ноября",
        "декабря",
    ];
    let Some(day) = day else {
        return "Дата неизвестна".to_owned();
    };
    let date = format!("{} {}", day.day(), MONTHS[day.month0() as usize]);
    if day == today {
        "Сегодня".to_owned()
    } else if today.pred_opt() == Some(day) {
        format!("Вчера, {date}")
    } else if day.year() == today.year() {
        date
    } else {
        format!("{date} {}", day.year())
    }
}

fn name_job(
    palette: &Palette,
    project: &str,
    tag: Option<&str>,
    size: f32,
) -> egui::text::LayoutJob {
    let font = egui::FontId::proportional(size);
    let mut job = egui::text::LayoutJob::default();
    job.append(
        project,
        0.0,
        egui::TextFormat::simple(font.clone(), palette.text),
    );
    if let Some(tag) = tag {
        job.append(
            "/",
            6.0,
            egui::TextFormat::simple(font.clone(), palette.dim),
        );
        job.append(tag, 6.0, egui::TextFormat::simple(font, palette.muted));
    }
    job
}

fn tag_list(ui: &mut egui::Ui, palette: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(9.0);
        let x = ui.cursor().min.x;
        ui.add_space(4.0);
        let list = ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            add(ui);
        });
        let rect = list.response.rect;
        ui.painter().vline(
            x,
            rect.top()..=rect.bottom(),
            Stroke::new(1.0_f32, palette.line),
        );
    });
    ui.add_space(3.0);
}

fn add_tag_button(ui: &mut egui::Ui, palette: &Palette) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), "Добавить тег")
    });
    if ui.is_rect_visible(rect) {
        let active = response.hovered() || response.has_focus();
        let color = if active { palette.muted } else { palette.dim };
        if active {
            ui.painter().rect_filled(rect, 6, palette.hover);
        }
        Icon::Add.paint(ui.painter(), rect.left_center() + vec2(10.0, 0.0), color);
        ui.painter().text(
            rect.left_center() + vec2(22.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "Тег",
            egui::FontId::proportional(13.0),
            color,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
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

#[derive(Clone, Copy)]
enum RowAction {
    Continue,
    Edit,
    Delete,
}

fn history_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    data: &Dashboard,
    row: &HistoryRow<'_>,
) -> Option<RowAction> {
    let rect = egui::Rect::from_min_size(
        ui.cursor().min,
        vec2(ui.available_width(), HISTORY_ROW_HEIGHT),
    );
    let hovered = ui.rect_contains_pointer(rect);
    // Registered before the buttons so that the buttons take their own clicks.
    let open = ui
        .interact(
            rect,
            ui.id().with(("entry", row.entry.id)),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked();
    let archived = data
        .project(row.entry.project_id)
        .is_none_or(|project| project.archived);
    let mut chosen = open.then_some(RowAction::Edit);
    egui::Frame::new()
        .fill(if hovered {
            palette.hover
        } else {
            Color32::TRANSPARENT
        })
        .corner_radius(7)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let text = RichText::new(row.interval()).monospace().size(11.5).weak();
                line_label(ui, vec2(89.0, 27.0), text, egui::Sense::hover());
                let (slot, _) = ui.allocate_exact_size(vec2(8.0, 27.0), egui::Sense::hover());
                let color = data.color_of(row.entry.project_id, row.entry.tag_id);
                dot(ui, slot.center(), palette.swatch(color));
                let width = (ui.available_width() - 150.0).max(1.0);
                let (project, tag) = entry_names(data, row.entry);
                let job = name_job(palette, project, tag, 13.0);
                line_label(ui, vec2(width, 27.0), job, egui::Sense::hover())
                    .on_hover_text(entry_name(data, row.entry));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if icon_button_revealed(
                        ui,
                        palette,
                        Icon::Close,
                        "Удалить запись",
                        true,
                        hovered,
                    )
                    .clicked()
                    {
                        chosen = Some(RowAction::Delete);
                    }
                    if icon_button_revealed(
                        ui,
                        palette,
                        Icon::Edit,
                        "Изменить запись",
                        true,
                        hovered,
                    )
                    .clicked()
                    {
                        chosen = Some(RowAction::Edit);
                    }
                    let label = if archived {
                        "Проект в архиве: верните его, чтобы продолжить"
                    } else {
                        "Продолжить: запустить такую же запись"
                    };
                    if icon_button_colored(
                        ui,
                        palette,
                        Icon::Play,
                        label,
                        !archived,
                        hovered,
                        palette.accent,
                    )
                    .clicked()
                    {
                        chosen = Some(RowAction::Continue);
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(clock(row.seconds, false))
                            .monospace()
                            .size(12.0),
                    );
                });
            });
        });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_labels_use_russian_month_names() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let day = |m, d| NaiveDate::from_ymd_opt(2026, m, d);
        assert_eq!(day_label(Some(today), today), "Сегодня");
        assert_eq!(day_label(day(12, 2), today), "Вчера, 2 декабря");
        assert_eq!(day_label(day(5, 9), today), "9 мая");
        assert_eq!(
            day_label(NaiveDate::from_ymd_opt(2025, 1, 31), today),
            "31 января 2025"
        );
    }

    #[test]
    fn idle_timer_leaves_room_for_history_in_the_small_window() {
        let ctx = egui::Context::default();
        crate::style::configure(&ctx);
        let (requests, _inbox) = tokio::sync::mpsc::unbounded_channel();
        let (_outbox, replies) = std::sync::mpsc::channel();
        let mut desktop = Desktop {
            #[cfg(windows)]
            tray: None,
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
            archive_open: false,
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
