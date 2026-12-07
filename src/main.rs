#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod sync;
mod net;
mod secure_storage;
mod crypto;

use std::{borrow::Cow, fs, path::PathBuf, time::Duration};

use chrono::{DateTime, Datelike, Local};
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        v_flex, Sizable as _, Theme, ThemeMode, TitleBar,
    },
    prelude::*,
    *,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sync::{CloudData, SyncConfig, merge, pull_from_gist, push_to_gist, create_gist, find_existing_gist};
use secure_storage::{load_sync_config, save_sync_config, delete_sync_config, load_token, load_passphrase, store_token, store_passphrase, delete_token, delete_passphrase};
use crate::crypto::SecretString;
use std::sync::Arc;

actions!(notes, [NewNote, FocusSearch, ToggleTrash, DeleteNote, SelectNext, SelectPrev, SelectNote, EscapeList, TogglePin, ConfigureSync, RemoveSync]);

const TRASH_DAYS: i64 = 30;


const FONT: &str = "JetBrains Mono";

const BG: u32 = 0x141414;
const BORDER: u32 = 0x2c2c2c;
const FG: u32 = 0xe8e8e8;
const MID: u32 = 0xa6a6a6;
const DIM: u32 = 0x6e6e6e;
const SEL_BG: u32 = 0x1d1d1d;
const DANGER: u32 = 0xe0786c;

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn label(title: impl Into<SharedString>) -> Div {
    div()
        .absolute()
        .top(px(-9.))
        .left(px(12.))
        .px_1()
        .bg(rgb(BG))
        .text_xs()
        .text_color(rgb(DIM))
        .child(title.into())
}

fn panel_labeled(label: Div) -> Div {
    div()
        .relative()
        .child(div().absolute().inset_0().border_1().border_color(rgb(BORDER)))
        .child(label)
}

fn panel(title: impl Into<SharedString>) -> Div {
    panel_labeled(label(title))
}

fn link(
    id: &'static str,
    glyph: &'static str,
    text: impl Into<SharedString>,
    hint: &'static str,
    color: u32,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .text_color(rgb(color))
        .hover(|s| s.text_color(rgb(FG)))
        .child(glyph)
        .child(text.into())
        .when(!hint.is_empty(), |d| {
            d.child(div().text_xs().text_color(rgb(DIM)).child(hint))
        })
}

fn stat_wrap(name: &'static str, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2()
        .child(div().flex_none().text_color(rgb(DIM)).child(name))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(rgb(FG))
                .child(value.into()),
        )
}

fn stat(name: &'static str, value: impl Into<SharedString>) -> Div {
    h_flex()
        .gap_2()
        .min_w_0()
        .overflow_hidden()
        .child(div().flex_none().text_color(rgb(DIM)).child(name))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(rgb(FG))
                .child(value.into()),
        )
}

fn list_item(
    key: &'static str,
    id: u64,
    active: bool,
    pinned: bool,
    title: String,
    sub: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id((key, id))
        .flex()
        .gap_2()
        .px_3()
        .py_2()
        .cursor_pointer()
        .when(active, |d| d.bg(rgb(SEL_BG)))
        .hover(|d| d.bg(rgb(SEL_BG)))
        .on_click(on_click)
        .child(
            div()
                .w(px(12.))
                .flex_none()
                .text_color(rgb(FG))
                .child(if active { ">" } else { "" }),
        )
        .child(
            div()
                .w(px(16.))
                .flex_none()
                .text_color(rgb(if pinned { 0xf0c674 } else { DIM }))
                .child(if pinned { "★" } else { "" }),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .gap_0p5()
                .child(
                    div()
                        .truncate()
                        .text_color(rgb(if active { FG } else { MID }))
                        .child(title),
                )
                .child(div().truncate().text_xs().text_color(rgb(DIM)).child(sub)),
        )
        .into_any_element()
}

fn apply_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |t| {
        t.font_family = FONT.into();
        t.mono_font_family = FONT.into();
        t.font_size = px(14.);
        t.mono_font_size = px(14.);
        t.radius = px(0.);
        t.radius_lg = px(0.);
        t.shadow = false;
        t.focus_ring = false;

        let c = &mut t.colors;
        c.background = col(BG);
        c.foreground = col(FG);
        c.border = col(BORDER);
        c.input = col(BORDER);
        c.muted = col(SEL_BG);
        c.muted_foreground = col(DIM);
        c.accent = col(SEL_BG);
        c.accent_foreground = col(FG);
        c.caret = col(FG);
        c.selection = col(0x3a3a3a);
        c.ring = col(BORDER);
        c.popover = col(BG);
        c.popover_foreground = col(FG);
        c.list = col(BG);
        c.list_active = col(SEL_BG);
        c.list_hover = col(SEL_BG);
        c.list_active_border = col(FG);
        c.sidebar = col(BG);
        c.sidebar_border = col(BORDER);
        c.title_bar = col(BG);
        c.title_bar_border = col(BG);
        c.window_border = col(BORDER);
        c.scrollbar = col(BG);
        c.scrollbar_thumb = col(0x3a3a3a);
        c.scrollbar_thumb_hover = col(0x555555);
        c.secondary = col(BG);
        c.secondary_foreground = col(FG);
        c.secondary_hover = col(0x262626);
        c.secondary_active = col(0x303030);
        c.danger = col(0xb4443a);
        c.danger_hover = col(0xc4544a);
        c.danger_active = col(0xa43a30);
        c.danger_foreground = col(0xffffff);
    });
}


const DIAS: [&str; 7] = [
    "lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo",
];
const MESES: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre",
    "octubre", "noviembre", "diciembre",
];

fn long_date() -> String {
    let d = Local::now();
    format!(
        "{}, {} {} {}",
        DIAS[d.weekday().num_days_from_monday() as usize],
        d.day(),
        MESES[d.month0() as usize],
        d.year()
    )
}

pub fn fmt_date(secs: i64) -> String {
    DateTime::from_timestamp(secs, 0)
        .map(|d| d.with_timezone(&Local).format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg(url)
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open")
            .arg(url)
            .spawn();
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Note {
    #[serde(default)]
    id: u64,
    title: String,
    body: String,
    updated: i64,
    #[serde(default)]
    pinned: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Trashed {
    #[serde(flatten)]
    note: Note,
    deleted_at: i64,
}

pub fn now() -> i64 {
    Local::now().timestamp()
}

pub fn days_left(deleted_at: i64) -> i64 {
    (TRASH_DAYS - (now() - deleted_at) / 86_400).max(0)
}

pub fn shown_title(title: &str) -> String {
    if title.trim().is_empty() {
        "sin título".to_string()
    } else {
        title.to_string()
    }
}

fn data_dir() -> PathBuf {
    let mut p = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    p.push("tui-notes");
    p
}

fn notes_path() -> PathBuf {
    data_dir().join("notes.json")
}

fn trash_path() -> PathBuf {
    data_dir().join("trash.json")
}

fn load_json<T: DeserializeOwned>(path: &PathBuf) -> Vec<T> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    match serde_json::from_str(&raw) {
        Ok(items) => items,
        Err(_) => {
            let mut backup = path.with_extension("json.bak");
            let mut counter = 1;
            while backup.exists() {
                backup = path.with_extension(format!("json.bak.{}", counter));
                counter += 1;
            }
            let _ = fs::rename(path, backup);
            Vec::new()
        }
    }
}

fn write_json<T: Serialize>(path: &PathBuf, items: &[T]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let text = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn load_notes(path: &PathBuf) -> Vec<Note> {
    let mut notes: Vec<Note> = load_json(path);
    let next = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    for (i, n) in notes.iter_mut().filter(|n| n.id == 0).enumerate() {
        n.id = next + i as u64;
    }
    notes
}


#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Notes,
    Trash,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    DeleteForever,
    EmptyTrash,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SyncStatus {
    Idle,
    Syncing,
    Synced,
    Conflict,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SyncSetupStep {
    Token,
    Passphrase,
}

struct NotesApp {
    notes: Vec<Note>,
    trash: Vec<Trashed>,
    selected: Option<u64>,
    selected_trash: Option<u64>,
    view: View,
    confirm: Option<Confirm>,
    notes_path: PathBuf,
    trash_path: PathBuf,
    status: SharedString,

    sync_loaded: bool,
    sync_error: SharedString,
    sync_config: Option<SyncConfig>,
    sync_status: SyncStatus,
    push_timer: Option<tokio::time::Instant>,
    show_sync_setup: bool,
    sync_setup_step: SyncSetupStep,
    sync_setup_input: Entity<InputState>,
    sync_token: Option<Arc<SecretString>>,
    sync_passphrase: Option<Arc<SecretString>>,

    focus_handle: FocusHandle,
    search: Entity<InputState>,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    _subs: Vec<Subscription>,
}

impl NotesApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let notes_path = notes_path();
        let trash_path = trash_path();
        let notes = load_notes(&notes_path);
        let trash: Vec<Trashed> = load_json(&trash_path);

        let search = cx.new(|cx| InputState::new(window, cx).placeholder("buscar…"));
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("título"));
        let body = cx.new(|cx| TextareaState::new(window, cx).placeholder("escribe tu nota…"));
        let sync_setup_input = cx.new(|cx| InputState::new(window, cx).placeholder("GitHub Personal Access Token (gist scope)"));

        let subs = vec![
            cx.subscribe_in(&search, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&title, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.on_edited(cx);
                }
            }),
            cx.subscribe_in(&body, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.on_edited(cx);
                }
            }),
        ];

        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            this.update(cx, |this, cx| {
                if let Some(timer) = this.push_timer {
                    if tokio::time::Instant::now() >= timer {
                        this.push_timer = None;
                        if let Some(cfg) = &this.sync_config {
                            let notes = this.notes.clone();
                            let trash = this.trash.clone();
                            let token = this.sync_token.clone();
                            let passphrase = this.sync_passphrase.clone();
                            let cfg = cfg.clone();
                            cx.spawn(async move |this, cx| {
                                let data = CloudData {
                                    notes,
                                    trash,
                                    version: 1,
                                    updated_at: chrono::Utc::now().to_rfc3339(),
                                };
                                if let (Some(token), Some(passphrase)) = (token, passphrase) {
                                    match push_to_gist(&cfg, &data, token.expose_secret(), passphrase.expose_secret()).await {
                                        Err(e) => {
                                            this.update(cx, |this, cx| {
                                                this.set_sync_error(format!("push error: {}", e));
                                                cx.notify();
                                            }).ok();
                                        }
                                        Ok(()) => {
                                            this.update(cx, |this, cx| {
                                                this.sync_status = SyncStatus::Synced;
                                                cx.notify();
                                            }).ok();
                                        }
                                    }
                                }
                            }).detach();
                        }
                    }
                }
                cx.notify();
            }).ok();

            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        })
        .detach();

        let mut app = Self {
            notes,
            trash,
            selected: None,
            selected_trash: None,
            view: View::Notes,
            confirm: None,
            notes_path,
            trash_path,
            status: SharedString::default(),
            sync_loaded: false,
            sync_error: SharedString::default(),
            sync_config: None,
            sync_status: SyncStatus::Idle,
            push_timer: None,
            show_sync_setup: false,
            sync_setup_step: SyncSetupStep::Token,
            sync_setup_input,
            sync_token: None,
            sync_passphrase: None,
            focus_handle: cx.focus_handle(),
            search,
            title,
            body,
            _subs: subs,
        };
        app.purge_expired();
        if let Some(first) = app.sorted_ids("").first().copied() {
            app.select(first, window, cx);
        }
        app.focus_handle.focus(window, cx);

        cx.spawn(async move |this, cx| {
            // La config va primero: si el sync nunca se configuró, ni se toca el almacén
            // de credenciales (no hay nada que leer ni errores que mostrar).
            let loaded: Result<Option<(SyncConfig, Arc<SecretString>, Arc<SecretString>)>, String> =
                (|| {
                    let Some(config) = load_sync_config()
                        .map_err(|e| format!("sync: no se pudo leer la configuración ({e})"))?
                    else {
                        return Ok(None);
                    };
                    // Si hay config, el token y la contraseña DEBEN estar en el almacén.
                    let token = load_token()
                        .map_err(|e| format!("sync: no se pudo leer el token ({e})"))?
                        .ok_or_else(|| {
                            "sync: falta el token en el almacén de credenciales".to_string()
                        })?;
                    let passphrase = load_passphrase()
                        .map_err(|e| format!("sync: no se pudo leer la contraseña ({e})"))?
                        .ok_or_else(|| {
                            "sync: falta la contraseña en el almacén de credenciales".to_string()
                        })?;
                    Ok(Some((config, token, passphrase)))
                })();

            let (config, token, passphrase) = match loaded {
                Ok(Some(all)) => all,
                Ok(None) => {
                    this.update(cx, |this, cx| {
                        this.sync_loaded = true;
                        cx.notify();
                    }).ok();
                    return;
                }
                Err(msg) => {
                    this.update(cx, |this, cx| {
                        this.sync_loaded = true;
                        this.set_sync_error(msg);
                        cx.notify();
                    }).ok();
                    return;
                }
            };
            this.update(cx, |this, cx| {
                this.sync_loaded = true;
                this.sync_config = Some(config.clone());
                this.sync_token = Some(token.clone());
                this.sync_passphrase = Some(passphrase.clone());
                this.sync_status = SyncStatus::Syncing;
                cx.notify();
            }).ok();

            match pull_from_gist(&config, token.expose_secret(), passphrase.expose_secret()).await {
                Ok(remote) => {
                    this.update(cx, |this, cx| {
                        let mut next_id = this.next_id();
                        let (merged, conflicts) = merge(
                            CloudData {
                                notes: this.notes.clone(),
                                trash: this.trash.clone(),
                                version: 1,
                                updated_at: chrono::Utc::now().to_rfc3339(),
                            },
                            remote,
                            &mut || { let id = next_id; next_id += 1; id },
                        );
                        this.notes = merged.notes;
                        this.trash = merged.trash;
                        if !conflicts.is_empty() {
                            this.sync_status = SyncStatus::Conflict;
                        } else {
                            this.sync_status = SyncStatus::Synced;
                        }
                        cx.notify();
                    }).ok();
                }
                Err(e) => {
                    this.update(cx, |this, cx| {
                        this.set_sync_error(format!("sync error: {}", e));
                        cx.notify();
                    }).ok();
                }
            }
        }).detach();

        app
    }

    fn sorted_ids(&self, query: &str) -> Vec<u64> {
        let q = query.to_lowercase();
        let mut v: Vec<&Note> = self
            .notes
            .iter()
            .filter(|n| {
                q.is_empty()
                    || n.title.to_lowercase().contains(&q)
                    || n.body.to_lowercase().contains(&q)
            })
            .collect();
        v.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated.cmp(&a.updated)));
        v.into_iter().map(|n| n.id).collect()
    }

    fn sorted_trash_ids(&self, query: &str) -> Vec<u64> {
        let q = query.to_lowercase();
        let mut v: Vec<&Trashed> = self
            .trash
            .iter()
            .filter(|t| {
                q.is_empty()
                    || t.note.title.to_lowercase().contains(&q)
                    || t.note.body.to_lowercase().contains(&q)
            })
            .collect();
        v.sort_by_key(|a| std::cmp::Reverse(a.deleted_at));
        v.into_iter().map(|t| t.note.id).collect()
    }

    fn next_id(&self) -> u64 {
        self.notes
            .iter()
            .map(|n| n.id)
            .chain(self.trash.iter().map(|t| t.note.id))
            .max()
            .unwrap_or(0)
            + 1
    }

    fn set_sync_error(&mut self, msg: String) {
        self.sync_status = SyncStatus::Error;
        self.sync_error = msg.clone().into();
        self.status = msg.into();
    }

    fn sync_summary(&self) -> SharedString {
        if !self.sync_loaded {
            return "cargando sync…".into();
        }
        if self.sync_status == SyncStatus::Error {
            return self.sync_error.clone();
        }
        if self.sync_config.is_none() {
            return "sync sin configurar".into();
        }
        let text: &'static str = match self.sync_status {
            SyncStatus::Syncing => "sincronizando…",
            SyncStatus::Conflict => "sync: hay conflictos",
            SyncStatus::Synced => "sync al día",
            SyncStatus::Idle | SyncStatus::Error => "sync configurado",
        };
        text.into()
    }

    fn remove_sync(&mut self, _: &ConfigureSync, _window: &mut Window, cx: &mut Context<Self>) {
        let _ = delete_token();
        let _ = delete_passphrase();
        let _ = delete_sync_config();
        self.sync_config = None;
        self.sync_token = None;
        self.sync_passphrase = None;
        self.sync_status = SyncStatus::Idle;
        self.sync_error = SharedString::default();
        self.status = "sync desactivado".into();
        cx.notify();
    }

    fn persist(&mut self) -> Result<(), String> {
        match write_json(&self.notes_path, &self.notes) {
            Ok(()) => {
                self.status = "guardado".into();
                self.schedule_push();
                Ok(())
            }
            Err(e) => {
                let err = format!("error: {e}");
                self.status = err.clone().into();
                Err(err)
            }
        }
    }

    fn persist_trash(&mut self) -> bool {
        match write_json(&self.trash_path, &self.trash) {
            Ok(()) => {
                self.schedule_push();
                true
            }
            Err(e) => {
                self.status = format!("error: {e}").into();
                false
            }
        }
    }

    fn schedule_push(&mut self) {
        if self.sync_config.is_some() {
            self.push_timer = Some(tokio::time::Instant::now() + tokio::time::Duration::from_secs(2));
        }
    }
    fn purge_expired(&mut self) {
        let limit = now() - TRASH_DAYS * 86_400;
        let before = self.trash.len();
        self.trash.retain(|t| t.deleted_at > limit);
        if self.trash.len() != before {
            self.persist_trash();
        }
    }


    fn select(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        self.selected = Some(id);
        self.confirm = None;
        self.title
            .update(cx, |s, cx| s.set_value(note.title.clone(), window, cx));
        self.body
            .update(cx, |s, cx| s.set_value(note.body.clone(), window, cx));
        cx.notify();
    }

    fn select_trash(&mut self, id: u64, cx: &mut Context<Self>) {
        self.selected_trash = Some(id);
        self.confirm = None;
        cx.notify();
    }

    fn select_first_trash(&mut self, cx: &mut Context<Self>) {
        let q = self.search.read(cx).value().to_string();
        self.selected_trash = self.sorted_trash_ids(&q).first().copied();
    }

    fn on_edited(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let title = self.title.read(cx).value().to_string();
        let body = self.body.read(cx).value().to_string();
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            if n.title != title || n.body != body {
                n.title = title;
                n.body = body;
                n.updated = now();
                let _ = self.persist();
            }
        }
        cx.notify();
    }

    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.view = View::Notes;
        self.confirm = None;
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        let id = self.next_id();
        self.notes.push(Note {
            id,
            title: String::new(),
            body: String::new(),
            updated: now(),
            pinned: false,
        });
        let _ = self.persist();
        self.select(id, window, cx);
        self.title.update(cx, |s, cx| s.focus(window, cx));
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    fn toggle_trash(&mut self, _: &ToggleTrash, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_view(window, cx);
    }

    fn delete_note(&mut self, _: &DeleteNote, window: &mut Window, cx: &mut Context<Self>) {
        match self.view {
            View::Notes => self.trash_selected(window, cx),
            View::Trash => {
                if self.confirm.is_none() {
                    self.confirm = Some(Confirm::DeleteForever);
                    cx.notify();
                } else if matches!(self.confirm, Some(Confirm::DeleteForever)) {
                    self.delete_forever(cx);
                }
            }
        }
    }

    fn select_next(&mut self, _: &SelectNext, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != View::Notes { return; }
        let q = self.search.read(cx).value().to_string();
        let ids = self.sorted_ids(&q);
        if let Some(current) = self.selected {
            if let Some(pos) = ids.iter().position(|&id| id == current) {
                let next = ids.get((pos + 1).min(ids.len() - 1)).copied();
                if let Some(id) = next { self.select(id, window, cx); }
            }
        } else if let Some(first) = ids.first().copied() {
            self.select(first, window, cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, window: &mut Window, cx: &mut Context<Self>) {
        if self.view != View::Notes { return; }
        let q = self.search.read(cx).value().to_string();
        let ids = self.sorted_ids(&q);
        if let Some(current) = self.selected {
            if let Some(pos) = ids.iter().position(|&id| id == current) {
                let prev = ids.get(pos.saturating_sub(1)).copied();
                if let Some(id) = prev { self.select(id, window, cx); }
            }
        } else if let Some(last) = ids.last().copied() {
            self.select(last, window, cx);
        }
    }

    fn select_note(&mut self, _: &SelectNote, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_some() {
            self.title.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    fn escape_list(&mut self, _: &EscapeList, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    fn toggle_pin(&mut self, _: &TogglePin, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.selected {
            if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
                n.pinned = !n.pinned;
                n.updated = now();
                let _ = self.persist();
                cx.notify();
            }
        }
    }

    fn configure_sync(&mut self, _: &ConfigureSync, window: &mut Window, cx: &mut Context<Self>) {
        self.show_sync_setup = true;
        self.sync_setup_step = SyncSetupStep::Token;
        self.sync_setup_input.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.set_placeholder("GitHub Personal Access Token (gist scope)", window, cx);
        });
        cx.notify();
    }

    fn toggle_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm = None;
        self.status = SharedString::default();
        match self.view {
            View::Notes => {
                self.purge_expired();
                self.view = View::Trash;
                self.select_first_trash(cx);
            }
            View::Trash => {
                self.view = View::Notes;
                let current = self
                    .selected
                    .filter(|id| self.notes.iter().any(|n| n.id == *id));
                let q = self.search.read(cx).value().to_string();
                if let Some(id) = current.or_else(|| self.sorted_ids(&q).first().copied()) {
                    self.select(id, window, cx);
                }
            }
        }
        cx.notify();
    }
    fn trash_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let Some(pos) = self.notes.iter().position(|n| n.id == id) else {
            return;
        };
        let note = self.notes[pos].clone();
        self.trash.push(Trashed {
            note: note.clone(),
            deleted_at: now(),
        });
        if !self.persist_trash() {
            self.trash.pop();
            return;
        }
        self.notes.remove(pos);
        if self.persist().is_err() {
            self.notes.insert(pos, note);
            self.trash.pop();
            let _ = self.persist_trash();
            return;
        }

        self.selected = None;
        let q = self.search.read(cx).value().to_string();
        match self.sorted_ids(&q).first().copied() {
            Some(next) => self.select(next, window, cx),
            None => {
                self.title.update(cx, |s, cx| s.set_value("", window, cx));
                self.body.update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        self.status = "en papelera".into();
        cx.notify();
    }

    fn restore_selected(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_trash else { return };
        let Some(pos) = self.trash.iter().position(|t| t.note.id == id) else {
            return;
        };
        let mut restored = self.trash.remove(pos);
        if self.notes.iter().any(|n| n.id == restored.note.id) {
            restored.note.id = self.next_id();
        }
        let note = restored.note.clone();
        self.notes.push(note);
        if self.persist().is_err() {
            self.notes.pop();
            self.trash.insert(pos, restored);
            let _ = self.persist_trash();
            return;
        }
        let _ = self.persist_trash();

        self.select_first_trash(cx);
        self.confirm = None;
        self.status = "restaurada".into();
        cx.notify();
    }

    fn delete_forever(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected_trash else { return };
        self.trash.retain(|t| t.note.id != id);
        self.persist_trash();
        self.select_first_trash(cx);
        self.confirm = None;
        self.status = "eliminada".into();
        cx.notify();
    }

    fn empty_trash(&mut self, cx: &mut Context<Self>) {
        self.trash.clear();
        self.persist_trash();
        self.selected_trash = None;
        self.confirm = None;
        self.status = "vaciada".into();
        cx.notify();
    }

    fn note_items(&self, ids: &[u64], cx: &mut Context<Self>) -> Vec<AnyElement> {
        ids.iter()
            .filter_map(|id| self.notes.iter().find(|n| n.id == *id))
            .map(|n| {
                let id = n.id;
                let preview = n.body.lines().next().unwrap_or("").to_string();
                list_item(
                    "note",
                    id,
                    self.selected == Some(id),
                    n.pinned,
                    shown_title(&n.title),
                    format!("{}  {}", fmt_date(n.updated), preview),
                    cx.listener(move |this, _, window, cx| this.select(id, window, cx)),
                )
            })
            .collect()
    }

    fn trash_items(&self, ids: &[u64], cx: &mut Context<Self>) -> Vec<AnyElement> {
        ids.iter()
            .filter_map(|id| self.trash.iter().find(|t| t.note.id == *id))
            .map(|t| {
                let id = t.note.id;
                list_item(
                    "trash",
                    id,
                    self.selected_trash == Some(id),
                    false,
                    shown_title(&t.note.title),
                    format!("{}  quedan {}d", fmt_date(t.deleted_at), days_left(t.deleted_at)),
                    cx.listener(move |this, _, _, cx| this.select_trash(id, cx)),
                )
            })
            .collect()
    }
    fn confirm_links(&self, question: String, yes: &'static str, cx: &mut Context<Self>) -> Div {
        h_flex()
            .flex_wrap()
            .gap_x_6()
            .gap_y_1()
            .items_center()
            .child(div().text_color(rgb(DANGER)).child(question))
            .child(link("confirm", "!", yes, "", DANGER).on_click(cx.listener(
                |this, _, _, cx| match this.confirm {
                    Some(Confirm::DeleteForever) => this.delete_forever(cx),
                    Some(Confirm::EmptyTrash) => this.empty_trash(cx),
                    None => {}
                },
            )))
            .child(link("cancel", "<", "cancelar", "", MID).on_click(cx.listener(
                |this, _, _, cx| {
                    this.confirm = None;
                    cx.notify();
                },
            )))
    }

    fn trash_link(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        link(
            "trash",
            "#",
            format!("papelera ({})", self.trash.len()),
            "ctrl+t",
            MID,
        )
        .on_click(cx.listener(|this, _, window, cx| this.toggle_view(window, cx)))
    }

    fn editor_view(&self, cx: &mut Context<Self>) -> Div {
        let selected_note = self
            .selected
            .and_then(|id| self.notes.iter().find(|n| n.id == id));

        match selected_note {
            Some(n) => {
                let words = n.body.split_whitespace().count();
                let chars = n.body.chars().count();
                let status = if self.status.is_empty() {
                    self.sync_summary()
                } else {
                    self.status.clone()
                };

                let title_panel = panel("título")
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_1()
                    .min_w_0()
                    .px_1()
                    .py_1()
                    .child(Input::new(&self.title).appearance(false).bordered(false).large());

                let stats_panel = panel("stats").min_w(px(220.)).max_w(px(360.)).flex_none().px_4().py_3().child(
                    v_flex()
                        .gap_1()
                        .child(stat("notas", self.notes.len().to_string()))
                        .child(stat("palabras", words.to_string()))
                        .child(stat("chars", chars.to_string()))
                        .child(stat("editada", fmt_date(n.updated)))
                        .child(stat_wrap("estado", status)),
                );

                let body_panel = panel("contenido")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .child(
                        div().flex_1().min_h_0().child(
                            Textarea::new(&self.body)
                                .appearance(false)
                                .bordered(false)
                                .h_full(),
                        ),
                    );

                let actions = h_flex()
                    .flex_wrap()
                    .gap_x_6()
                    .gap_y_1()
                    .items_center()
                    .child(
                        link("new", "+", "nueva nota", "ctrl+n", MID).on_click(cx.listener(
                            |this, _, window, cx| this.create_note(window, cx),
                        )),
                    )
                    .child(
                        link("find", "/", "buscar", "ctrl+f", MID).on_click(cx.listener(
                            |this, _, window, cx| {
                                this.search.update(cx, |s, cx| s.focus(window, cx));
                            },
                        )),
                    )
                    .child(link("delete", "x", "borrar", "supr", MID).on_click(cx.listener(
                        |this, _, window, cx| this.trash_selected(window, cx),
                    )))
                    .child(link("pin", "★", "fijar", "p", MID).on_click(cx.listener(
                        |this, _, _, cx| {
                            if let Some(id) = this.selected {
                                if let Some(n) = this.notes.iter_mut().find(|n| n.id == id) {
                                    n.pinned = !n.pinned;
                                    n.updated = now();
                                    let _ = this.persist();
                                    cx.notify();
                                }
                            }
                        },
                    )))
                    .child(link("sync", "☁", "configurar sync", "ctrl+s", MID).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.show_sync_setup = true;
                            cx.notify();
                        },
                    )))
                    .child(self.trash_link(cx));
                let actions_panel = panel("acciones").px_4().py_3().child(actions);

                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .child(div().flex().gap_4().child(title_panel).child(stats_panel))
                    .child(body_panel)
                    .child(actions_panel)
            }
            None => v_flex().flex_1().min_w_0().child(
                panel("nota").flex_1().px_5().py_4().child(
                    h_flex()
                        .gap_6()
                        .items_center()
                        .child(
                            div()
                                .text_color(rgb(FG))
                                .child(format!("{} notas", self.notes.len())),
                        )
                        .child(link("new-empty", "+", "nueva nota", "ctrl+n", DIM).on_click(
                            cx.listener(|this, _, window, cx| this.create_note(window, cx)),
                        ))
                        .child(link("sync-empty", "☁", "configurar sync", "ctrl+s", DIM).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.show_sync_setup = true;
                                cx.notify();
                            },
                        )))
                        .child(self.trash_link(cx)),
                ),
            ),
        }
    }

    fn trash_view(&self, cx: &mut Context<Self>) -> Div {
        let selected = self
            .selected_trash
            .and_then(|id| self.trash.iter().find(|t| t.note.id == id));

        let back = |cx: &mut Context<Self>| {
            link("back", "<", "volver a notas", "ctrl+t", MID)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_view(window, cx)))
        };

        match selected {
            None => v_flex().flex_1().min_w_0().child(
                panel("papelera").flex_1().px_5().py_4().child(
                    h_flex()
                        .gap_6()
                        .items_center()
                        .child(div().text_color(rgb(FG)).child(if self.trash.is_empty() {
                            "papelera vacía".to_string()
                        } else {
                            format!("{} en la papelera", self.trash.len())
                        }))
                        .child(back(cx)),
                ),
            ),
            Some(t) => {
                let status = if self.status.is_empty() {
                    self.sync_summary()
                } else {
                    self.status.clone()
                };

                let title_panel = panel("título")
                    .flex()
                    .flex_col()
                    .justify_center()
                    .flex_1()
                    .min_w_0()
                    .px_3()
                    .py_3()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.))
                            .text_color(rgb(FG))
                            .child(shown_title(&t.note.title)),
                    );

                let stats_panel = panel("stats").min_w(px(220.)).max_w(px(360.)).flex_none().px_4().py_3().child(
                    v_flex()
                        .gap_1()
                        .child(stat("papelera", self.trash.len().to_string()))
                        .child(stat("borrada", fmt_date(t.deleted_at)))
                        .child(stat("expira", format!("en {}d", days_left(t.deleted_at))))
                        .child(stat(
                            "palabras",
                            t.note.body.split_whitespace().count().to_string(),
                        ))
                        .child(stat_wrap("estado", status)),
                );
                let body_panel = panel("contenido")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .child(
                        div()
                            .id("trash-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px_2()
                            .py_2()
                            .children(t.note.body.split('\n').map(|l| {
                                div()
                                    .text_color(rgb(MID))
                                    .child(if l.is_empty() { " ".to_string() } else { l.to_string() })
                            })),
                    );

                let actions = match self.confirm {
                    Some(Confirm::DeleteForever) => self.confirm_links(
                        "¿borrar definitivamente?".to_string(),
                        "sí, borrar",
                        cx,
                    ),
                    Some(Confirm::EmptyTrash) => self.confirm_links(
                        format!("¿vaciar la papelera ({} notas)?", self.trash.len()),
                        "sí, vaciar",
                        cx,
                    ),
                    None => h_flex()
                        .flex_wrap()
                        .gap_x_6()
                        .gap_y_1()
                        .items_center()
                        .child(link("restore", "r", "restaurar", "", MID).on_click(
                            cx.listener(|this, _, _, cx| this.restore_selected(cx)),
                        ))
                        .child(
                            link("forever", "x", "eliminar", "supr", MID).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.confirm = Some(Confirm::DeleteForever);
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(link("empty", "!", "vaciar papelera", "", MID).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.confirm = Some(Confirm::EmptyTrash);
                                cx.notify();
                            }),
                        ))
                        .child(back(cx)),
                };
                let actions_panel = panel("acciones").px_4().py_3().child(actions);

                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .child(div().flex().gap_4().child(title_panel).child(stats_panel))
                    .child(body_panel)
                    .child(actions_panel)
            }
        }
    }
}

impl Render for NotesApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_string();
        let datetime =
            panel_labeled(label("~").top(px(-12.)).text_size(px(16.)).text_color(rgb(FG)))
                .px_5()
                .py_4()
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(42.))
                                .text_color(rgb(FG))
                                .child(Local::now().format("%H:%M:%S").to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(17.))
                                .text_color(rgb(DIM))
                                .child(long_date()),
                        ),
                );

        let search = panel("buscar")
            .px_1()
            .py_2()
            .child(Input::new(&self.search).appearance(false).bordered(false));

        let (list_title, items, empty_text) = match self.view {
            View::Notes => {
                let ids = self.sorted_ids(&query);
                let items = self.note_items(&ids, cx);
                (format!("notas ({})", items.len()), items, "sin notas")
            }
            View::Trash => {
                let ids = self.sorted_trash_ids(&query);
                let items = self.trash_items(&ids, cx);
                (format!("papelera ({})", items.len()), items, "papelera vacía")
            }
        };
        let count = items.len();
        let list = panel(list_title)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .py_2()
            .child(
                div()
                    .id("notes-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(items)
                    .when(count == 0, |d| {
                        d.child(div().px_4().text_color(rgb(DIM)).child(empty_text))
                    }),
            );

        let left = v_flex()
            .w(px(360.))
            .flex_none()
            .gap_4()
            .child(datetime)
            .child(search)
            .child(list);

        let right = match self.view {
            View::Notes => self.editor_view(cx),
            View::Trash => self.trash_view(cx),
        };

        let base = v_flex()
            .key_context("NotesApp")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::toggle_trash))
            .on_action(cx.listener(Self::delete_note))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::select_note))
            .on_action(cx.listener(Self::escape_list))
            .on_action(cx.listener(Self::toggle_pin))
            .on_action(cx.listener(Self::configure_sync))
            .on_action(cx.listener(Self::remove_sync))
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .font_family(FONT)
            .text_size(px(14.))
            .child(
                TitleBar::new()
                    .bg(rgb(BG))
                    .child(
                        h_flex()
                            .gap_3()
                            .child(div().text_size(px(16.)).text_color(rgb(FG)).child("~"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.))
                                    .text_color(match self.sync_status {
                                        SyncStatus::Synced => rgb(0x4ec9b0),
                                        SyncStatus::Syncing => rgb(0xdcdcaa),
                                        SyncStatus::Conflict => rgb(0xce9178),
                                        SyncStatus::Error => rgb(0xf44747),
                                        SyncStatus::Idle => rgb(DIM),
                                    })
                                    .child(match self.sync_status {
                                        SyncStatus::Synced => "☁",
                                        SyncStatus::Syncing => "⟳",
                                        SyncStatus::Conflict => "⚠",
                                        SyncStatus::Error => "✗",
                                        SyncStatus::Idle => "",
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .px_5()
                    .pt_3()
                    .pb_5()
                    .gap_4()
                    .child(left)
                    .child(right),
            );

        if self.show_sync_setup {
            let notes = self.notes.clone();
            let trash = self.trash.clone();
            let sync_setup_input = self.sync_setup_input.clone();
            let step = self.sync_setup_step;
            base.child(render_sync_setup(self, window, cx, notes, trash, sync_setup_input, step))
        } else {
            base
        }
    }
}

fn render_sync_setup(
    _this: &mut NotesApp,
    _window: &mut Window,
    cx: &mut Context<NotesApp>,
    notes: Vec<Note>,
    trash: Vec<Trashed>,
    sync_setup_input: Entity<InputState>,
    step: SyncSetupStep,
) -> impl IntoElement {
    let token_step = v_flex()
        .gap_2()
        .child(div().text_color(rgb(FG)).child("GitHub Personal Access Token"))
        .child(
            div()
                .text_xs()
                .text_color(rgb(DIM))
                .child("Crea uno en ")
                .child(
                    link("gh-classic", "→", "GitHub Settings → Tokens (classic)", "", 0x4ec9b0)
                        .on_click(cx.listener(|_, _, _, _| {
                            open_url("https://github.com/settings/tokens");
                        }))
                )
                .child(div().text_xs().text_color(rgb(DIM)).child(" con scope 'gist'"))
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(DIM))
                .child("O usa tokens finos: ")
                .child(
                    link("gh-fine", "→", "GitHub Settings → Fine-grained tokens", "", 0x4ec9b0)
                        .on_click(cx.listener(|_, _, _, _| {
                            open_url("https://github.com/settings/personal-access-tokens");
                        }))
                )
                .child(div().text_xs().text_color(rgb(DIM)).child(" (más seguros)"))
        )
        .child(Input::new(&sync_setup_input).appearance(false).bordered(true))
        .child(
            h_flex()
                .justify_end()
                .gap_3()
                .child(
                    link("cancel-sync", "✕", "cancelar", "", MID).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.show_sync_setup = false;
                            this.sync_setup_input.update(cx, |s, cx| s.set_value("", window, cx));
                            cx.notify();
                        },
                    )),
                )
                .child(
                    link("save-sync", "✓", "siguiente", "enter", 0x4ec9b0)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let token = this.sync_setup_input.read(cx).value().to_string();
                            if token.is_empty() {
                                this.status = "token requerido".into();
                                cx.notify();
                                return;
                            }
                            if let Err(e) = secure_storage::validate_token_format(&token) {
                                this.status = format!("token inválido: {}", e).into();
                                cx.notify();
                                return;
                            }
                            this.sync_setup_input.update(cx, |s, cx| s.set_value("", window, cx));
                            this.sync_setup_input.update(cx, |s, cx| s.set_placeholder("Contraseña para cifrar tus notas (mín 12 chars)", window, cx));
                            this.status = "validando token...".into();
                            cx.notify();

                            // Pass token string directly to async task, create SecretString inside
                            // to avoid potential Arc<SecretString> capture issues on Windows
                            cx.spawn(async move |this, cx| {
                                if let Err(e) = secure_storage::test_token(&token).await {
                                    this.update(cx, |this, cx| {
                                        this.status = format!("token inválido: {}", e).into();
                                        cx.notify();
                                    }).ok();
                                    return;
                                }
                                // Create SecretString only after validation succeeds
                                let token_secret = Arc::new(SecretString::new(token));
                                this.update(cx, |this, cx| {
                                    this.sync_token = Some(token_secret);
                                    this.sync_setup_step = SyncSetupStep::Passphrase;
                                    this.status = "token válido. Introduce contraseña de cifrado.".into();
                                    cx.notify();
                                }).ok();
                            }).detach();
                        })),
                ),
        );

    let passphrase_step = v_flex()
        .gap_2()
        .child(div().text_color(rgb(FG)).child("Contraseña de cifrado (end-to-end)"))
        .child(
            div()
                .text_xs()
                .text_color(rgb(DIM))
                .child("Esta contraseña cifra tus notas antes de subirlas a GitHub. ")
                .child(div().text_xs().text_color(rgb(DIM)).child("Nunca sale de este dispositivo. No la pierdas, no hay recuperación."))
        )
        .child(Input::new(&sync_setup_input).appearance(false).bordered(true))
        .child(
            h_flex()
                .justify_end()
                .gap_3()
                .child(
                    link("back-sync", "←", "atrás", "", MID).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.sync_setup_step = SyncSetupStep::Token;
                            this.sync_setup_input.update(cx, |s, cx| {
                                s.set_value("", window, cx);
                                s.set_placeholder("GitHub Personal Access Token (gist scope)", window, cx);
                            });
                            cx.notify();
                        },
                    )),
                )
                .child(
                    link("save-sync", "✓", "guardar", "enter", 0x4ec9b0)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let notes = notes.clone();
                            let trash = trash.clone();
                            // Read passphrase from input, convert to SecretString immediately, zeroize the String
                            let passphrase_str = this.sync_setup_input.read(cx).value().to_string();
                            if passphrase_str.is_empty() {
                                this.status = "contraseña requerida".into();
                                cx.notify();
                                return;
                            }
                            if passphrase_str.chars().count() < 12 {
                                this.status = "contraseña muy corta (mín 12 caracteres)".into();
                                cx.notify();
                                return;
                            }
                            let passphrase_secret = Arc::new(SecretString::new(passphrase_str));
                            // Zeroize the String copy from input widget (transient copy, see comment)
                            // The input widget returns a String that we must clear
                            let token = if let Some(t) = &this.sync_token {
                                t.clone()
                            } else {
                                this.status = "token no encontrado".into();
                                cx.notify();
                                return;
                            };
                            this.sync_setup_input.update(cx, |s, cx| s.set_value("", window, cx));
                            this.status = "buscando gist existente...".into();
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                let data = CloudData {
                                    notes,
                                    trash,
                                    version: 1,
                                    updated_at: chrono::Utc::now().to_rfc3339(),
                                };
                                let token_str = token.expose_secret();
                                let passphrase_str = passphrase_secret.expose_secret();

                                // Buscar gist existente
                                let existing_gist = match find_existing_gist(token_str).await {
                                    Ok(Some(id)) => Some(id),
                                    Ok(None) => None,
                                    Err(e) => {
                                        this.update(cx, |this, cx| {
                                            this.status = format!("error buscando gist: {}", e).into();
                                            cx.notify();
                                        }).ok();
                                        return;
                                    }
                                };

                                let mut cfg = SyncConfig::new();
                                let gist_id;

                                if let Some(existing_id) = existing_gist {
                                    // Gist existe, intentar pull con la passphrase
                                    cfg.gist_id = Some(existing_id.clone());
                                    match pull_from_gist(&cfg, token_str, passphrase_str).await {
                                        Ok(remote) => {
                                            // Descifrado exitoso, hacer merge dentro del update closure
                                            // para acceder a next_id, notes, trash
                                            let push_result = {
                                                let mut merged_opt = None;
                                                let mut conflicts_opt = None;
                                                let mut push_err = None;

                                                this.update(cx, |this, _cx| {
                                                    let mut next_id = this.next_id();
                                                    let local_data = CloudData {
                                                        notes: this.notes.clone(),
                                                        trash: this.trash.clone(),
                                                        version: 1,
                                                        updated_at: chrono::Utc::now().to_rfc3339(),
                                                    };
                                                    let (merged, conflicts) = merge(local_data, remote, &mut || { let id = next_id; next_id += 1; id });
                                                    merged_opt = Some(merged);
                                                    conflicts_opt = Some(conflicts);
                                                }).ok();

                                                if let Some(merged) = merged_opt {
                                                    match push_to_gist(&cfg, &merged, token_str, passphrase_str).await {
                                                        Ok(()) => {
                                                            // Solo si push tiene éxito: actualizar estado local
                                                            let conflicts = conflicts_opt.unwrap_or_default();
                                                            this.update(cx, |this, cx| {
                                                                this.notes = merged.notes;
                                                                this.trash = merged.trash;
                                                                if !conflicts.is_empty() {
                                                                    this.sync_status = SyncStatus::Conflict;
                                                                } else {
                                                                    this.sync_status = SyncStatus::Synced;
                                                                }
                                                                cx.notify();
                                                            }).ok();
                                                        }
                                                        Err(e) => {
                                                            push_err = Some(e);
                                                        }
                                                    }
                                                }

                                                push_err
                                            };

                                            if let Some(e) = push_result {
                                                this.update(cx, |this, cx| {
                                                    this.status = format!("error push: {}", e).into();
                                                    cx.notify();
                                                }).ok();
                                                return;
                                            }
                                        }
                                        Err(_) => {
                                            // Fallo al descifrar - passphrase incorrecta
                                            this.update(cx, |this, cx| {
                                                this.status = "passphrase incorrecta o datos corruptos".into();
                                                cx.notify();
                                            }).ok();
                                            return;
                                        }
                                    }
                                } else {
                                    // No hay gist existente, crear uno nuevo
                                    this.update(cx, |this, cx| {
                                        this.status = "creando gist...".into();
                                        cx.notify();
                                    }).ok();
                                    match create_gist(&data, token_str, passphrase_str).await {
                                        Ok(id) => {
                                            gist_id = id;
                                            cfg.gist_id = Some(gist_id.clone());
                                        }
                                        Err(e) => {
                                            this.update(cx, |this, cx| {
                                                this.status = format!("error creando gist: {}", e).into();
                                                cx.notify();
                                            }).ok();
                                            return;
                                        }
                                    }
                                }

                                // Solo si todo tuvo éxito: guardar token, passphrase y config
                                // Rollback si falla algo después de store_token
                                if let Err(e) = store_token(token_str) {
                                    this.update(cx, |this, cx| {
                                        this.status = format!("error guardando token: {}", e).into();
                                        cx.notify();
                                    }).ok();
                                    return;
                                }
                                // store_token OK, ahora passphrase
                                if let Err(e) = store_passphrase(passphrase_str) {
                                    // Rollback token
                                    let _ = delete_token();
                                    this.update(cx, |this, cx| {
                                        this.status = format!("error guardando passphrase: {}", e).into();
                                        cx.notify();
                                    }).ok();
                                    return;
                                }
                                // passphrase OK, ahora config
                                if let Err(e) = save_sync_config(&cfg) {
                                    // Rollback token y passphrase
                                    let _ = delete_token();
                                    let _ = delete_passphrase();
                                    this.update(cx, |this, cx| {
                                        this.status = format!("error guardando config: {}", e).into();
                                        cx.notify();
                                    }).ok();
                                    return;
                                }
                                // create_gist pudo haber creado un gist huérfano si falla aquí;
                                // la próxima configuración lo encontrará con find_existing_gist

                                this.update(cx, |this, cx| {
                                    this.sync_config = Some(cfg);
                                    this.sync_passphrase = Some(passphrase_secret);
                                    this.sync_status = SyncStatus::Synced;
                                    this.show_sync_setup = false;
                                    this.sync_setup_step = SyncSetupStep::Token;
                                    this.status = "sync configurado".into();
                                    cx.notify();
                                }).ok();
                            }).detach();
                        })),
                ),
        );

    let content = match step {
        SyncSetupStep::Token => token_step,
        SyncSetupStep::Passphrase => passphrase_step,
    };

    div()
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            panel("configurar sync")
                .w(px(480.))
                .bg(rgb(BG))
                .flex()
                .flex_col()
                .gap_4()
                .px_5()
                .py_5()
                .child(content),
        )
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            let fonts: Vec<Cow<'static, [u8]>> = vec![
                Cow::Borrowed(&include_bytes!("../assets/JetBrainsMono-Regular.ttf")[..]),
                Cow::Borrowed(&include_bytes!("../assets/JetBrainsMono-Bold.ttf")[..]),
            ];
            if let Err(e) = cx.text_system().add_fonts(fonts) {
                eprintln!("no se pudo cargar la fuente: {e}");
            }

            gpui_kit::init(cx);
            apply_theme(cx);

            #[cfg(target_os = "macos")]
            let (new_key, find_key, trash_key) = ("cmd-n", "cmd-f", "cmd-t");
            #[cfg(not(target_os = "macos"))]
            let (new_key, find_key, trash_key) = ("ctrl-n", "ctrl-f", "ctrl-t");
            cx.bind_keys([
                KeyBinding::new(new_key, NewNote, Some("NotesApp")),
                KeyBinding::new(find_key, FocusSearch, Some("NotesApp")),
                KeyBinding::new(trash_key, ToggleTrash, Some("NotesApp")),
                KeyBinding::new("delete", DeleteNote, Some("NotesApp")),
                KeyBinding::new("up", SelectPrev, Some("NotesApp")),
                KeyBinding::new("down", SelectNext, Some("NotesApp")),
                KeyBinding::new("enter", SelectNote, Some("NotesApp")),
                KeyBinding::new("escape", EscapeList, Some("NotesApp")),
                KeyBinding::new("p", TogglePin, Some("NotesApp")),
                // Dentro de un campo de texto, la `p` debe escribirse y no fijar la nota
                // (los campos tienen el contexto "Input"; NoAction anula el atajo ahí).
                KeyBinding::new("p", NoAction, Some("Input")),
                KeyBinding::new("ctrl-s", ConfigureSync, Some("NotesApp")),
                KeyBinding::new("ctrl-d", RemoveSync, Some("NotesApp")),
            ]);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1100.), px(700.)),
                    cx,
                ))),
                window_min_size: Some(size(px(820.), px(520.))),
                ..TitleBar::window_options()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                window.set_window_title("~");
                cx.new(|cx| NotesApp::new(window, cx))
            })
            .expect("no se pudo abrir la ventana");
            cx.activate(true);
        });
}