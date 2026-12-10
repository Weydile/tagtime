"use strict";

const byId = (id) => document.getElementById(id);
const loading = byId("loading");
const auth = byId("auth");
const authForm = byId("auth-form");
const workspace = byId("workspace");
const editor = byId("editor");
const editorForm = byId("editor-form");
const projectSelect = byId("timer-project");
const tagSelect = byId("timer-tag");
const openProjects = new Set();
const COLORS = {
  blue: ["#2f6feb", "Синий"],
  green: ["#0e9f6e", "Зелёный"],
  amber: ["#d97706", "Янтарный"],
  pink: ["#db2777", "Розовый"],
  violet: ["#7c3aed", "Фиолетовый"],
  teal: ["#0891b2", "Бирюзовый"],
  red: ["#dc2626", "Красный"],
  gray: ["#6b7280", "Серый"],
};

let data = null;
let page = 0;
let syncedAt = 0;
let busy = false;
let edit = null;
let colorChoice = null;

class RequestError extends Error {
  constructor(message, status) {
    super(message);
    this.status = status;
  }
}

async function request(path, body) {
  const options = body === undefined ? {} : {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
  let response;
  try {
    response = await fetch(path, options);
  } catch {
    throw new RequestError("Нет связи с Tagtime. Повторите попытку.", 0);
  }
  if (response.status === 204) return null;
  const result = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw new RequestError(result.error || "Не удалось выполнить запрос.", response.status);
  }
  return result;
}

function notice(id, message = "", info = false) {
  const element = byId(id);
  element.textContent = message;
  element.hidden = !message;
  element.classList.toggle("info", info);
}

function showAuth(message) {
  if (editor.open) editor.close();
  data = null;
  page = 0;
  openProjects.clear();
  projectSelect.value = "";
  tagSelect.value = "";
  loading.hidden = true;
  workspace.hidden = true;
  byId("account").hidden = true;
  byId("account-email").textContent = "";
  auth.hidden = false;
  notice("auth-status", message);
}

function showWorkspace(email) {
  loading.hidden = true;
  auth.hidden = true;
  workspace.hidden = false;
  byId("account").hidden = false;
  byId("account-email").textContent = email;
}

function restoreConnection() {
  try {
    const connection = JSON.parse(localStorage.getItem("tagtime.connection"));
    for (const field of ["url", "key", "email"]) {
      if (typeof connection?.[field] === "string") {
        authForm.elements.namedItem(field).value = connection[field];
      }
    }
  } catch {
    // The connection can also be entered when local storage is unavailable.
  }
}

async function loadDashboard(targetPage = page) {
  let result = await request("/api/dashboard?page=" + targetPage);
  while (targetPage > 0 && result.history.length === 0) {
    targetPage--;
    result = await request("/api/dashboard?page=" + targetPage);
  }
  data = result;
  page = targetPage;
  syncedAt = performance.now();
  showWorkspace(result.email);
  render();
}

function node(tag, className, text) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text != null) element.textContent = text;
  return element;
}

function button(label, className, onClick, accessibleLabel) {
  const element = node("button", className, label);
  element.type = "button";
  if (accessibleLabel) {
    element.title = accessibleLabel;
    element.setAttribute("aria-label", accessibleLabel);
  }
  element.addEventListener("click", onClick);
  return element;
}

function option(value, title) {
  const element = node("option", "", title);
  element.value = value;
  return element;
}

function fillTags(selected = "") {
  const tags = data?.tags.filter((tag) => tag.project_id === projectSelect.value) || [];
  tagSelect.replaceChildren(option("", "Без тега"), ...tags.map((tag) => option(tag.id, tag.name)));
  tagSelect.value = tags.some((tag) => tag.id === selected) ? selected : "";
  tagSelect.disabled = tags.length === 0;
  byId("start").disabled = !projectSelect.value;
}

function projectById(id) {
  return data?.projects.find((project) => project.id === id);
}

function colorOf(projectId, tagId) {
  const tag = data?.tags.find((item) => item.id === tagId);
  return tag?.color || projectById(projectId)?.color || "blue";
}

function paint(element, color) {
  element.style.setProperty("--dot", (COLORS[color] || COLORS.blue)[0]);
  return element;
}

function dot(color) {
  const element = paint(node("span", "dot"), color);
  element.setAttribute("aria-hidden", "true");
  return element;
}

function suggestColor() {
  const active = data.projects.filter((project) => !project.archived);
  const names = Object.keys(COLORS);
  return names.find((name) => !active.some((project) => project.color === name))
    || names[active.length % names.length];
}

function namesFor(entry) {
  return {
    project: data.projects.find((project) => project.id === entry.project_id)?.name || "Проект",
    tag: data.tags.find((tag) => tag.id === entry.tag_id)?.name,
  };
}

function duration(milliseconds) {
  const seconds = Math.max(0, Math.floor(milliseconds / 1000));
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
    .map((part) => String(part).padStart(2, "0")).join(":");
}

function tick() {
  const active = data?.active;
  const elapsed = active ? data.now_ms + performance.now() - syncedAt - Date.parse(active.started_at) : 0;
  byId("timer-clock").textContent = duration(elapsed);
}

function renderTimer() {
  const active = data?.active;
  const projects = (data?.projects || []).filter((project) => !project.archived);
  const previousProject = projectSelect.value;
  const previousTag = tagSelect.value;
  const selectedProject = active?.project_id || previousProject;
  projectSelect.replaceChildren(option("", "Выберите проект"), ...projects.map((project) => option(project.id, project.name)));
  projectSelect.value = projects.some((project) => project.id === selectedProject) ? selectedProject : (projects[0]?.id || "");
  projectSelect.disabled = projects.length === 0;
  fillTags(active ? (active.tag_id || "") : previousTag);

  byId("timer-card").classList.toggle("running", Boolean(active));
  const status = byId("timer-status");
  status.replaceChildren(node("span"), document.createTextNode(active ? "Идёт отсчёт" : "Остановлен"));
  status.firstChild.setAttribute("aria-hidden", "true");
  const context = byId("timer-context");
  context.hidden = !active;
  if (active) {
    const { project, tag } = namesFor(active);
    const since = new Date(active.started_at).toLocaleTimeString("ru", { hour: "2-digit", minute: "2-digit" });
    context.replaceChildren(dot(colorOf(active.project_id, active.tag_id)),
      document.createTextNode((tag ? project + " / " + tag : project) + " · с " + since),
      button("✎", "icon-button", editStart, "Изменить начало"));
  } else {
    context.textContent = "";
  }
  byId("timer-form").hidden = Boolean(active);
  byId("stop").hidden = !active;
  renderQuickStart();
  tick();
}

function renderQuickStart() {
  const box = byId("quick-start");
  const active = data?.active;
  box.replaceChildren(...(data?.recent || []).map((pair) => {
    const { project, tag } = namesFor(pair);
    const name = tag ? project + " / " + tag : project;
    const current = active?.project_id === pair.project_id && (active?.tag_id || null) === (pair.tag_id || null);
    const chip = button("", "chip", () => mutate({
      type: "start",
      id: crypto.randomUUID(),
      project_id: pair.project_id,
      tag_id: pair.tag_id || null,
      replace: data.active?.id || null,
    }, { targetPage: 0 }), current ? name + ": уже идёт" : "Запустить: " + name);
    chip.append(dot(colorOf(pair.project_id, pair.tag_id)), node("span", "chip-name", name));
    chip.disabled = current;
    chip.classList.toggle("current", current);
    return chip;
  }));
  box.hidden = !box.children.length;
}

function startHint() {
  const start = Date.parse(byId("active-start").value);
  const length = Date.now() - start;
  byId("start-hint").textContent = Number.isNaN(start) ? "Укажите дату и время начала."
    : length < 0 ? "Начало в будущем." : "На таймере станет " + duration(length) + ".";
}

function editStart() {
  const active = data?.active;
  if (!active) return;
  const { project, tag } = namesFor(active);
  openEditor({ title: "Начало таймера", detail: tag ? project + " / " + tag : project, start: active });
}

function startAction() {
  const start = new Date(byId("active-start").value);
  if (Number.isNaN(start.getTime())) throw new Error("Укажите дату и время начала.");
  if (start.getTime() - Date.now() > 60_000) throw new Error("Начало таймера не может быть в будущем.");
  return { type: "set_active_start", id: edit.start.id, started_at: start.toISOString() };
}

const dateFormat = new Intl.DateTimeFormat("ru", {
  day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit",
});

function renderHistory() {
  const list = byId("history-list");
  list.replaceChildren();
  for (const entry of data?.history || []) {
    const { project, tag } = namesFor(entry);
    const row = node("li", "history-row");
    const labels = node("div");
    const timestamp = new Date(entry.started_at);
    const start = node("time", "entry-meta", dateFormat.format(timestamp));
    start.dateTime = entry.started_at;
    const label = node("span", "entry-label");
    label.append(dot(colorOf(entry.project_id, entry.tag_id)), document.createTextNode(tag ? project + " / " + tag : project));
    labels.append(label, start);
    const elapsed = duration(Date.parse(entry.stopped_at) - timestamp.getTime());
    const archived = projectById(entry.project_id)?.archived !== false;
    const play = button("▶", "icon-button play", () => mutate({
      type: "start",
      id: crypto.randomUUID(),
      project_id: entry.project_id,
      tag_id: entry.tag_id,
      replace: data.active?.id || null,
    }), archived ? "Проект в архиве: верните его, чтобы продолжить" : "Продолжить: запустить такую же запись");
    play.disabled = archived;
    row.append(labels, node("span", "duration", elapsed), play,
      button("✎", "icon-button", () => editEntry(entry), "Изменить запись"),
      button("×", "icon-button", () => removeItem("entry", entry.id, project, tag), "Удалить запись"));
    list.append(row);
  }
  list.hidden = !list.children.length;
  byId("history-empty").hidden = !list.hidden;
  byId("pagination").hidden = page === 0 && !data?.has_more;
  byId("prev-page").disabled = page === 0;
  byId("next-page").disabled = !data?.has_more;
  byId("page-number").textContent = "Страница " + (page + 1);
}

function chooseProject(id) {
  projectSelect.value = id;
  fillTags();
  projectSelect.focus();
}

function projectSettings(project) {
  openEditor({
    title: "Проект",
    name: project.name,
    colors: { value: project.color },
    archive: { id: project.id, archived: project.archived },
    onDelete: () => removeItem("project", project.id, project.name),
    action: { type: "update_project", id: project.id },
  });
}

function tagSettings(project, tag) {
  openEditor({
    title: tag ? "Тег" : "Новый тег",
    detail: project.name,
    name: tag?.name || "",
    colors: { value: tag?.color || null, inherit: project.color },
    onDelete: tag && (() => removeItem("tag", tag.id, tag.name)),
    action: tag ? { type: "update_tag", id: tag.id } : { type: "add_tag", project_id: project.id },
    onSaved: (name) => {
      if (tag || data.active || project.archived) return;
      chooseProject(project.id);
      tagSelect.value = data.tags.find((item) => item.project_id === project.id && item.name === name)?.id || "";
    },
  });
}

function renderProjects() {
  const list = byId("projects-list");
  list.replaceChildren();
  const tagsByProject = new Map();
  for (const tag of data?.tags || []) {
    if (!tagsByProject.has(tag.project_id)) tagsByProject.set(tag.project_id, []);
    tagsByProject.get(tag.project_id).push(tag);
  }

  for (const project of (data?.projects || []).filter((item) => !item.archived)) {
    const row = node("li", "project-row");
    const details = node("details");
    details.open = openProjects.has(project.id);
    details.addEventListener("toggle", () => {
      if (details.open) openProjects.add(project.id);
      else openProjects.delete(project.id);
    });
    const top = node("div", "project-tools");
    const pick = button("В таймер", "button light small", () => chooseProject(project.id));
    pick.hidden = Boolean(data.active);
    top.append(pick, button("✎", "icon-button", () => projectSettings(project), "Настроить проект"));
    const tagList = node("ul", "tag-list");
    for (const tag of tagsByProject.get(project.id) || []) {
      const tagRow = node("li", "tag-row");
      const hash = node("span", "tag-hash", "#");
      if (tag.color) paint(hash, tag.color).classList.add("colored");
      hash.setAttribute("aria-hidden", "true");
      tagRow.append(hash, node("span", "tag-name", tag.name),
        button("✎", "icon-button", () => tagSettings(project, tag), "Настроить тег"),
        button("×", "icon-button", () => removeItem("tag", tag.id, tag.name), "Удалить тег"));
      tagList.append(tagRow);
    }
    const content = node("div", "tag-content");
    content.append(top, tagList, button("+ Тег", "button light small", () => tagSettings(project)));
    const summary = node("summary", "project-summary");
    summary.append(dot(project.color), document.createTextNode(project.name));
    details.append(summary, content);
    row.append(details);
    list.append(row);
  }
  list.hidden = !list.children.length;
  byId("projects-empty").hidden = !list.hidden;
  byId("new-project").disabled = !data;

  const archived = (data?.projects || []).filter((project) => project.archived);
  const archiveList = byId("archive-list");
  archiveList.replaceChildren(...archived.map((project) => {
    const row = node("li", "archive-row");
    row.append(dot(project.color), node("span", "tag-name", project.name),
      button("Вернуть", "button light small", () => mutate({ type: "archive_project", id: project.id, archived: false })),
      button("✎", "icon-button", () => projectSettings(project), "Настроить проект"));
    return row;
  }));
  byId("archive").hidden = !archived.length;
  byId("archive-summary").textContent = "Архив · " + archived.length;
}

function render() {
  renderTimer();
  renderHistory();
  renderProjects();
}

function setBusy(value) {
  busy = value;
  workspace.inert = value;
  byId("logout").disabled = value;
  byId("save-editor").disabled = value;
  byId("cancel-editor").disabled = value;
  byId("editor-name").disabled = value;
  editorForm.inert = value;
}

function handleError(error, noticeId) {
  if (error.status === 401) showAuth("Сессия истекла. Войдите снова.");
  else notice(noticeId, error.message);
}

async function refresh(targetPage = page) {
  if (busy) return;
  setBusy(true);
  notice("workspace-status");
  try {
    await loadDashboard(targetPage);
  } catch (error) {
    handleError(error, "workspace-status");
  } finally {
    setBusy(false);
  }
}

async function mutate(action, { onSaved, targetPage = page } = {}) {
  if (busy) return;
  setBusy(true);
  notice("workspace-status");
  notice("editor-error");
  try {
    await request("/api/action", action);
    if (editor.open) editor.close();
    try {
      await loadDashboard(targetPage);
      onSaved?.();
    } catch (error) {
      handleError(error, "workspace-status");
    }
  } catch (error) {
    if (!editor.open && (error.status === 409 || error.status === 502 || error.status === 0)) {
      await loadDashboard(page).catch(() => {});
    }
    handleError(error, editor.open ? "editor-error" : "workspace-status");
  } finally {
    setBusy(false);
  }
}

function renderColors(selected, inherit) {
  const box = byId("color-options");
  const choices = inherit ? [[null, inherit, "Цвет проекта"]] : [];
  for (const [name, [, label]] of Object.entries(COLORS)) choices.push([name, name, label]);
  box.replaceChildren(...choices.map(([value, color, label]) => {
    const choice = button("", value === null ? "swatch inherit" : "swatch", () => {
      colorChoice = value;
      renderColors(value, inherit);
      box.querySelector("[aria-pressed=true]")?.focus();
    }, label);
    choice.setAttribute("aria-pressed", String(value === selected));
    return paint(choice, color);
  }));
  byId("color-hint").textContent = inherit
    ? "Первый вариант — цвет проекта."
    : "Теги без своего цвета берут цвет проекта.";
}

function openEditor(options) {
  if (busy) return;
  edit = options;
  notice("editor-error");
  byId("editor-title").textContent = options.title;
  const detail = byId("editor-detail");
  detail.textContent = options.detail || "";
  detail.hidden = !options.detail;
  const named = !options.remove && !options.entry && !options.start;
  byId("editor-field").hidden = !named;
  const input = byId("editor-name");
  input.required = named;
  input.value = options.name || "";
  byId("editor-colors").hidden = !options.colors;
  colorChoice = options.colors?.value ?? null;
  if (options.colors) renderColors(colorChoice, options.colors.inherit);
  byId("entry-fields").hidden = !options.entry;
  if (options.entry) fillEntry(options.entry);
  byId("start-fields").hidden = !options.start;
  if (options.start) {
    byId("active-start").value = localValue(new Date(options.start.started_at));
    startHint();
  }
  const archive = byId("archive-editor");
  archive.hidden = !options.archive;
  archive.textContent = options.archive?.archived ? "Из архива" : "В архив";
  byId("delete-editor").hidden = !options.onDelete;
  const save = byId("save-editor");
  save.textContent = options.remove ? "Удалить" : "Сохранить";
  save.className = options.remove ? "button danger" : "button primary";
  if (!editor.open) editor.showModal();
  if (options.remove) byId("cancel-editor").focus();
  else if (named) {
    input.focus();
    input.select();
  } else byId(options.start ? "active-start" : "entry-start").focus();
}

function removeItem(kind, id, name, tag) {
  const title = { project: "Удалить проект?", tag: "Удалить тег?", entry: "Удалить запись?" };
  openEditor({
    title: title[kind],
    detail: tag ? name + " / " + tag : name,
    remove: true,
    action: { type: "delete_" + kind, id },
  });
}

const pad = (part) => String(part).padStart(2, "0");

function localValue(date) {
  return date.getFullYear() + "-" + pad(date.getMonth() + 1) + "-" + pad(date.getDate())
    + "T" + pad(date.getHours()) + ":" + pad(date.getMinutes()) + ":" + pad(date.getSeconds());
}

function parseDuration(text) {
  const match = /^\s*(\d{1,4}):([0-5]\d)(?::([0-5]\d))?\s*$/.exec(text);
  return match ? ((+match[1] * 60 + +match[2]) * 60 + +(match[3] || 0)) * 1000 : null;
}

function fillEntryTags(selected) {
  const project = byId("entry-project").value;
  const tags = data.tags.filter((tag) => tag.project_id === project);
  const select = byId("entry-tag");
  select.replaceChildren(option("", "Без тега"), ...tags.map((tag) => option(tag.id, tag.name)));
  select.value = tags.some((tag) => tag.id === selected) ? selected : "";
  select.disabled = tags.length === 0;
}

function fillEntry(entry) {
  const projects = data.projects.filter((project) => !project.archived || project.id === entry.project_id);
  const select = byId("entry-project");
  select.replaceChildren(...projects.map((project) => option(project.id, project.name)));
  select.value = entry.project_id;
  fillEntryTags(entry.tag_id || "");
  byId("entry-start").value = localValue(new Date(entry.started_at));
  byId("entry-end").value = localValue(new Date(entry.stopped_at));
  syncDuration();
}

function syncDuration() {
  const start = Date.parse(byId("entry-start").value);
  const end = Date.parse(byId("entry-end").value);
  if (end >= start) byId("entry-duration").value = duration(end - start);
}

function editEntry(entry) {
  const { project, tag } = namesFor(entry);
  openEditor({
    title: "Запись",
    detail: tag ? project + " / " + tag : project,
    entry,
    onDelete: () => removeItem("entry", entry.id, project, tag),
  });
}

function entryAction() {
  const start = new Date(byId("entry-start").value);
  const end = new Date(byId("entry-end").value);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) {
    throw new Error("Укажите начало и конец записи.");
  }
  if (end < start) throw new Error("Конец записи раньше начала.");
  if (end.getTime() - Date.now() > 60_000) throw new Error("Конец записи не может быть в будущем.");
  return {
    type: "update_entry",
    id: edit.entry.id,
    project_id: byId("entry-project").value,
    tag_id: byId("entry-tag").value || null,
    started_at: start.toISOString(),
    stopped_at: end.toISOString(),
  };
}

authForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  if (!window.isSecureContext) {
    notice("auth-status", "Для входа откройте Tagtime по HTTPS.");
    return;
  }
  const input = Object.fromEntries(new FormData(authForm));
  input.url = input.url.trim();
  input.key = input.key.trim();
  input.email = input.email.trim();
  input.mode = event.submitter?.value || "login";
  const buttons = [...authForm.querySelectorAll("button")];
  buttons.forEach((button) => { button.disabled = true; });
  notice("auth-status");
  try {
    const result = await request("/api/auth", input);
    try {
      localStorage.setItem("tagtime.connection", JSON.stringify({
        url: input.url, key: input.key, email: input.email,
      }));
    } catch {
      // Saving connection fields is optional.
    }
    authForm.elements.password.value = "";
    if (result.confirmation_required) {
      notice("auth-status", "Проверьте почту, подтвердите email и войдите в Tagtime.", true);
      return;
    }
    showWorkspace(result.email);
    render();
    await refresh(0);
  } catch (error) {
    notice("auth-status", error.message);
  } finally {
    buttons.forEach((button) => { button.disabled = false; });
  }
});

byId("logout").addEventListener("click", async () => {
  if (busy) return;
  setBusy(true);
  try {
    await request("/api/logout", {});
    showAuth();
  } catch (error) {
    handleError(error, "workspace-status");
  } finally {
    setBusy(false);
  }
});

projectSelect.addEventListener("change", () => fillTags());
byId("timer-form").addEventListener("submit", (event) => {
  event.preventDefault();
  if (!projectSelect.value) return;
  mutate({ type: "start", id: crypto.randomUUID(), project_id: projectSelect.value, tag_id: tagSelect.value || null });
});
byId("stop").addEventListener("click", () => {
  if (data?.active) mutate({ type: "stop", id: data.active.id }, { targetPage: 0 });
});
byId("refresh").addEventListener("click", () => refresh());
byId("prev-page").addEventListener("click", () => refresh(Math.max(0, page - 1)));
byId("next-page").addEventListener("click", () => refresh(page + 1));
byId("new-project").addEventListener("click", () => openEditor({
  title: "Новый проект",
  colors: { value: suggestColor() },
  action: { type: "add_project" },
  onSaved: (name) => {
    if (data.active) return;
    const project = data.projects.find((project) => project.name === name);
    if (project) chooseProject(project.id);
  },
}));

byId("cancel-editor").addEventListener("click", () => editor.close());
byId("delete-editor").addEventListener("click", () => edit?.onDelete?.());
byId("archive-editor").addEventListener("click", () => {
  if (edit?.archive) {
    mutate({ type: "archive_project", id: edit.archive.id, archived: !edit.archive.archived });
  }
});
byId("entry-project").addEventListener("change", () => fillEntryTags());
byId("entry-start").addEventListener("input", syncDuration);
byId("entry-end").addEventListener("input", syncDuration);
byId("active-start").addEventListener("input", startHint);
byId("entry-duration").addEventListener("input", () => {
  const length = parseDuration(byId("entry-duration").value);
  const start = Date.parse(byId("entry-start").value);
  if (length !== null && !Number.isNaN(start)) byId("entry-end").value = localValue(new Date(start + length));
});
editor.addEventListener("cancel", (event) => { if (busy) event.preventDefault(); });
editorForm.addEventListener("submit", (event) => {
  event.preventDefault();
  if (busy || !edit) return;
  const { action, remove, onSaved, entry, start } = edit;
  if (entry || start) {
    try {
      mutate(start ? startAction() : entryAction());
    } catch (error) {
      notice("editor-error", error.message);
    }
    return;
  }
  const name = byId("editor-name").value.trim();
  if (!remove && !name) {
    notice("editor-error", "Введите название.");
    return;
  }
  const change = remove ? action : { ...action, name };
  if (!remove && edit.colors) change.color = colorChoice;
  mutate(change, { onSaved: () => onSaved?.(name) });
});

restoreConnection();
setInterval(tick, 250);
loadDashboard(0).catch((error) => showAuth(error.status === 401 ? "" : error.message));
