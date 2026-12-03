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

let data = null;
let page = 0;
let syncedAt = 0;
let busy = false;
let edit = null;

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
  const projects = data?.projects || [];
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
    context.textContent = tag ? project + " / " + tag : project;
  } else {
    context.textContent = "";
  }
  byId("timer-form").hidden = Boolean(active);
  byId("stop").hidden = !active;
  tick();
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
    labels.append(node("span", "entry-label", tag ? project + " / " + tag : project), start);
    const elapsed = duration(Date.parse(entry.stopped_at) - timestamp.getTime());
    row.append(labels, node("span", "duration", elapsed),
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

function renderProjects() {
  const list = byId("projects-list");
  list.replaceChildren();
  const tagsByProject = new Map();
  for (const tag of data?.tags || []) {
    if (!tagsByProject.has(tag.project_id)) tagsByProject.set(tag.project_id, []);
    tagsByProject.get(tag.project_id).push(tag);
  }

  for (const project of data?.projects || []) {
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
    top.append(pick,
      button("✎", "icon-button", () => rename("project", project), "Переименовать проект"),
      button("×", "icon-button", () => removeItem("project", project.id, project.name), "Удалить проект"));
    const tagList = node("ul", "tag-list");
    for (const tag of tagsByProject.get(project.id) || []) {
      const tagRow = node("li", "tag-row");
      tagRow.append(node("span", "tag-name", tag.name),
        button("✎", "icon-button", () => rename("tag", tag), "Переименовать тег"),
        button("×", "icon-button", () => removeItem("tag", tag.id, tag.name), "Удалить тег"));
      tagList.append(tagRow);
    }
    const content = node("div", "tag-content");
    content.append(top, tagList, button("+ Тег", "button light small", () => openEditor({
      title: "Новый тег",
      detail: project.name,
      action: { type: "add_tag", project_id: project.id },
      onSaved: (name) => {
        if (data.active) return;
        chooseProject(project.id);
        tagSelect.value = data.tags.find((tag) => tag.project_id === project.id && tag.name === name)?.id || "";
      },
    })));
    details.append(node("summary", "project-summary", project.name), content);
    row.append(details);
    list.append(row);
  }
  list.hidden = !list.children.length;
  byId("projects-empty").hidden = !list.hidden;
  byId("new-project").disabled = !data;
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

function openEditor(options) {
  if (busy) return;
  edit = options;
  notice("editor-error");
  byId("editor-title").textContent = options.title;
  const detail = byId("editor-detail");
  detail.textContent = options.detail || "";
  detail.hidden = !options.detail;
  byId("editor-field").hidden = Boolean(options.remove);
  const input = byId("editor-name");
  input.required = !options.remove;
  input.value = options.name || "";
  const save = byId("save-editor");
  save.textContent = options.remove ? "Удалить" : "Сохранить";
  save.className = options.remove ? "button danger" : "button primary";
  editor.showModal();
  if (options.remove) byId("cancel-editor").focus();
  else {
    input.focus();
    input.select();
  }
}

function rename(kind, item) {
  openEditor({
    title: kind === "project" ? "Переименовать проект" : "Переименовать тег",
    name: item.name,
    action: { type: "rename_" + kind, id: item.id },
  });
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
  action: { type: "add_project" },
  onSaved: (name) => {
    if (data.active) return;
    const project = data.projects.find((project) => project.name === name);
    if (project) chooseProject(project.id);
  },
}));

byId("cancel-editor").addEventListener("click", () => editor.close());
editor.addEventListener("cancel", (event) => { if (busy) event.preventDefault(); });
editorForm.addEventListener("submit", (event) => {
  event.preventDefault();
  if (busy || !edit) return;
  const { action, remove, onSaved } = edit;
  const name = byId("editor-name").value.trim();
  if (!remove && !name) {
    notice("editor-error", "Введите название.");
    return;
  }
  mutate(remove ? action : { ...action, name }, { onSaved: () => onSaved?.(name) });
});

restoreConnection();
setInterval(tick, 250);
loadDashboard(0).catch((error) => showAuth(error.status === 401 ? "" : error.message));
