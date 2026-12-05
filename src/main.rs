// Evita abrir una consola en Windows al ejecutar la app en modo release.
#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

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
use serde::{Deserialize, Serialize};

actions!(notes, [NewNote, FocusSearch]);

// ───────────────────────────── Estilo (TUI oscuro) ─────────────────────────────

const FONT: &str = "JetBrains Mono";

const BG: u32 = 0x141414; // fondo
const BORDER: u32 = 0x2c2c2c; // bordes de los paneles
const FG: u32 = 0xe8e8e8; // valores / texto principal
const MID: u32 = 0xa6a6a6; // texto secundario
const DIM: u32 = 0x6e6e6e; // etiquetas
const SEL_BG: u32 = 0x1d1d1d; // fila seleccionada / hover
const DANGER: u32 = 0xe0786c;

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Etiqueta que se incrusta en el borde superior de un panel.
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

/// Panel con borde fino y una etiqueta personalizada.
fn panel_labeled(label: Div) -> Div {
    div()
        .relative()
        .border_1()
        .border_color(rgb(BORDER))
        .child(label)
}

/// Panel con borde fino y el título "incrustado" en el borde superior.
fn panel(title: impl Into<SharedString>) -> Div {
    panel_labeled(label(title))
}

/// Enlace de texto: "+ nueva nota   ctrl+n"
fn link(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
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
        .child(label)
        .when(!hint.is_empty(), |d| {
            d.child(div().text_xs().text_color(rgb(DIM)).child(hint))
        })
}

/// Línea de estadística: etiqueta tenue + valor brillante.
fn stat(label: &'static str, value: impl Into<SharedString>) -> Div {
    h_flex()
        .gap_2()
        .child(div().text_color(rgb(DIM)).child(label))
        .child(div().text_color(rgb(FG)).child(value.into()))
}

fn apply_theme(cx: &mut App) {
    // Primero el modo (carga el tema oscuro) y después nuestros colores.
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
        // Botones de la ventana (minimizar / maximizar / cerrar)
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

// ───────────────────────────── Fechas en español ─────────────────────────────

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

fn fmt_date(secs: i64) -> String {
    DateTime::from_timestamp(secs, 0)
        .map(|d| d.with_timezone(&Local).format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

// ───────────────────────────── Modelo ─────────────────────────────

#[derive(Serialize, Deserialize, Clone)]
struct Note {
    /// 0 = nota creada por la versión TUI (sin id); se le asigna uno al cargar.
    #[serde(default)]
    id: u64,
    title: String,
    body: String,
    /// Segundos desde epoch (UTC)
    updated: i64,
}

fn now() -> i64 {
    Local::now().timestamp()
}

/// Mismo archivo que usa la versión TUI, así comparten las notas.
fn data_path() -> PathBuf {
    let mut p = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    p.push("tui-notes");
    p.push("notes.json");
    p
}

fn load_notes(path: &PathBuf) -> Vec<Note> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut notes: Vec<Note> = match serde_json::from_str(&raw) {
        Ok(n) => n,
        Err(_) => {
            // Archivo corrupto: lo respaldamos para no pisarlo al guardar.
            let _ = fs::rename(path, path.with_extension("json.bak"));
            return Vec::new();
        }
    };
    let mut next = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    for n in notes.iter_mut().filter(|n| n.id == 0) {
        n.id = next;
        next += 1;
    }
    notes
}

// ───────────────────────────── Vista ─────────────────────────────

struct NotesApp {
    notes: Vec<Note>,
    selected: Option<u64>,
    path: PathBuf,
    confirm_delete: bool,
    status: SharedString,

    focus_handle: FocusHandle,
    search: Entity<InputState>,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    _subs: Vec<Subscription>,
}

impl NotesApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = data_path();
        let notes = load_notes(&path);

        let search = cx.new(|cx| InputState::new(window, cx).placeholder("buscar…"));
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("título"));
        let body = cx.new(|cx| TextareaState::new(window, cx).placeholder("escribe tu nota…"));

        let subs = vec![
            // Buscar: solo hay que repintar la lista.
            cx.subscribe_in(&search, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
            // Título / cuerpo: autoguardado.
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

        // Reloj: repinta cada segundo.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        })
        .detach();

        let mut app = Self {
            notes,
            selected: None,
            path,
            confirm_delete: false,
            status: SharedString::default(),
            focus_handle: cx.focus_handle(),
            search,
            title,
            body,
            _subs: subs,
        };
        if let Some(first) = app.sorted_ids("").first().copied() {
            app.select(first, window, cx);
        }
        app.focus_handle.focus(window, cx);
        app
    }

    /// Ids de las notas visibles, de la más reciente a la más antigua.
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
        v.sort_by(|a, b| b.updated.cmp(&a.updated));
        v.into_iter().map(|n| n.id).collect()
    }

    fn persist(&mut self) {
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let result = serde_json::to_string_pretty(&self.notes)
            .map_err(|e| e.to_string())
            .and_then(|s| fs::write(&self.path, s).map_err(|e| e.to_string()));
        self.status = match result {
            Ok(()) => "guardado".into(),
            Err(e) => format!("error: {e}").into(),
        };
    }

    fn select(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        self.selected = Some(id);
        self.confirm_delete = false;
        // set_value no emite Change, así que no dispara el autoguardado.
        self.title
            .update(cx, |s, cx| s.set_value(note.title.clone(), window, cx));
        self.body
            .update(cx, |s, cx| s.set_value(note.body.clone(), window, cx));
        cx.notify();
    }

    /// Se llama cuando el usuario escribe en el título o en el cuerpo.
    fn on_edited(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let title = self.title.read(cx).value().to_string();
        let body = self.body.read(cx).value().to_string();
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            if n.title != title || n.body != body {
                n.title = title;
                n.body = body;
                n.updated = now();
                self.persist();
            }
        }
        cx.notify();
    }

    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Limpiamos la búsqueda para que la nota nueva sea visible.
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        let id = self.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        self.notes.push(Note {
            id,
            title: String::new(),
            body: String::new(),
            updated: now(),
        });
        self.persist();
        self.select(id, window, cx);
        self.title.update(cx, |s, cx| s.focus(window, cx));
    }

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        self.notes.retain(|n| n.id != id);
        self.persist();
        self.confirm_delete = false;
        self.selected = None;
        let q = self.search.read(cx).value().to_string();
        match self.sorted_ids(&q).first().copied() {
            Some(next) => self.select(next, window, cx),
            None => {
                self.title.update(cx, |s, cx| s.set_value("", window, cx));
                self.body.update(cx, |s, cx| s.set_value("", window, cx));
                cx.notify();
            }
        }
        self.status = "nota eliminada".into();
    }
}

impl Render for NotesApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_string();
        let ids = self.sorted_ids(&query);

        // ── panel "~": reloj + fecha ──
        let datetime = panel_labeled(label("~").top(px(-12.)).text_size(px(16.)).text_color(rgb(FG)))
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
                .child(div().text_size(px(17.)).text_color(rgb(DIM)).child(long_date())),
        );

        // ── panel "buscar" ──
        let search = panel("buscar")
            .px_1()
            .py_2()
            .child(Input::new(&self.search).appearance(false).bordered(false));

        // ── panel "notas (n)": lista ──
        let items: Vec<AnyElement> = ids
            .iter()
            .filter_map(|id| self.notes.iter().find(|n| n.id == *id))
            .map(|n| {
                let id = n.id;
                let active = self.selected == Some(id);
                let preview = n.body.lines().next().unwrap_or("").to_string();
                let shown_title = if n.title.trim().is_empty() {
                    "sin título".to_string()
                } else {
                    n.title.clone()
                };
                div()
                    .id(("note", id))
                    .flex()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(SEL_BG)))
                    .hover(|d| d.bg(rgb(SEL_BG)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(id, window, cx);
                    }))
                    .child(
                        div()
                            .w(px(12.))
                            .flex_none()
                            .text_color(rgb(FG))
                            .child(if active { ">" } else { "" }),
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
                                    .child(shown_title),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(rgb(DIM))
                                    .child(format!("{}  {}", fmt_date(n.updated), preview)),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        let count = items.len();
        let list = panel(format!("notas ({count})"))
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
                        d.child(div().px_4().text_color(rgb(DIM)).child("sin notas"))
                    }),
            );

        let left = v_flex()
            .w(px(360.))
            .flex_none()
            .gap_4()
            .child(datetime)
            .child(search)
            .child(list);

        // ── columna derecha: editor ──
        let selected_note = self
            .selected
            .and_then(|id| self.notes.iter().find(|n| n.id == id));

        let right = match selected_note {
            Some(n) => {
                let words = n.body.split_whitespace().count();
                let chars = n.body.chars().count();
                let status = if self.status.is_empty() {
                    SharedString::from("—")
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

                let stats_panel = panel("stats").w(px(220.)).flex_none().px_4().py_3().child(
                    v_flex()
                        .gap_1()
                        .child(stat("notas", self.notes.len().to_string()))
                        .child(stat("palabras", words.to_string()))
                        .child(stat("chars", chars.to_string()))
                        .child(stat("editada", fmt_date(n.updated)))
                        .child(stat("estado", status)),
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

                let actions = if self.confirm_delete {
                    h_flex()
                        .gap_6()
                        .items_center()
                        .child(div().text_color(rgb(DANGER)).child("¿borrar esta nota?"))
                        .child(
                            link("confirm", "!", "sí, borrar", "", DANGER).on_click(
                                cx.listener(|this, _, window, cx| this.delete_selected(window, cx)),
                            ),
                        )
                        .child(link("cancel", "<", "cancelar", "", MID).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.confirm_delete = false;
                                cx.notify();
                            },
                        )))
                } else {
                    h_flex()
                        .gap_6()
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
                        .child(link("delete", "x", "borrar", "", MID).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.confirm_delete = true;
                                cx.notify();
                            },
                        )))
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
            // Sin notas: "0 notas  + nueva nota"
            None => v_flex().flex_1().min_w_0().child(
                panel("nota").flex_1().px_5().py_4().child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(
                            div()
                                .text_color(rgb(FG))
                                .child(format!("{} notas", self.notes.len())),
                        )
                        .child(link("new-empty", "+", "nueva nota", "ctrl+n", DIM).on_click(
                            cx.listener(|this, _, window, cx| this.create_note(window, cx)),
                        )),
                ),
            ),
        };

        v_flex()
            .key_context("NotesApp")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::focus_search))
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .font_family(FONT)
            .text_size(px(14.))
            .child(
                TitleBar::new()
                    .bg(rgb(BG))
                    .child(div().text_size(px(16.)).text_color(rgb(FG)).child("~")),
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
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            // La fuente va dentro del ejecutable: se ve igual en cualquier PC.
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
            let (new_key, find_key) = ("cmd-n", "cmd-f");
            #[cfg(not(target_os = "macos"))]
            let (new_key, find_key) = ("ctrl-n", "ctrl-f");
            cx.bind_keys([
                KeyBinding::new(new_key, NewNote, Some("NotesApp")),
                KeyBinding::new(find_key, FocusSearch, Some("NotesApp")),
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
