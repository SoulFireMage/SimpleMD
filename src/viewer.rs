use crate::editor::{EditorEvent, FormatAction, SourceEditor, TableAlign};
use crate::llm::{StreamEvent, start_ste100_stream, strip_outer_markdown_fence};
use crate::markdown::{
    Block, Document, ListItemData, RichText, TableAlignment, TableData, parse_markdown,
};
use crate::math::LATEX_REFERENCE;
use crate::search::{
    SearchOptions, expand_replacement, find_matches, replace_all_matches,
};
use crate::settings::{SettingsChanged, SettingsModel};
use crate::settings_window::SettingsWindow;
use crate::taleflare::{TaleFlareEvent, start_taleflare_oneshot};
use crate::text_field::{TextField, TextFieldEvent};
use crate::theme::{Theme, ThemeMode};
use crate::welcome::WELCOME_MARKDOWN;
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, ElementId, Entity, ExternalPaths, FocusHandle,
    Focusable, Font, FontFeatures, FontStyle, FontWeight, InteractiveText, IntoElement, KeyBinding,
    MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point, Render, ScrollHandle,
    SharedString, StrikethroughStyle, StyledText, Subscription, TextRun, TitlebarOptions,
    UnderlineStyle, Window, WindowBounds, WindowHandle, WindowOptions, actions, div, img,
    prelude::*, px, size,
};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

actions!(
    simplemd,
    [
        NewFile,
        OpenFile,
        SaveFile,
        SaveFileAs,
        ReloadFile,
        ToggleOutline,
        ToggleSource,
        ToggleSplit,
        ToggleTheme,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        NavigateBack,
        NavigateForward,
        OpenFind,
        OpenReplace,
        FindNextAction,
        FindPrevAction,
        DismissOverlay,
    ]
);

pub fn register_keybindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewFile, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-s", SaveFile, None),
        KeyBinding::new("ctrl-shift-s", SaveFileAs, None),
        KeyBinding::new("ctrl-r", ReloadFile, None),
        KeyBinding::new("f5", ReloadFile, None),
        KeyBinding::new("ctrl-b", ToggleOutline, None),
        KeyBinding::new("ctrl-shift-b", ToggleOutline, None),
        KeyBinding::new("ctrl-u", ToggleSource, None),
        KeyBinding::new("ctrl-shift-u", ToggleSplit, None),
        KeyBinding::new("ctrl-t", ToggleTheme, None),
        KeyBinding::new("ctrl-=", ZoomIn, None),
        KeyBinding::new("ctrl-+", ZoomIn, None),
        KeyBinding::new("ctrl--", ZoomOut, None),
        KeyBinding::new("ctrl-0", ZoomReset, None),
        KeyBinding::new("alt-left", NavigateBack, None),
        KeyBinding::new("alt-right", NavigateForward, None),
        KeyBinding::new("ctrl-f", OpenFind, None),
        KeyBinding::new("ctrl-h", OpenReplace, None),
        KeyBinding::new("f3", FindNextAction, None),
        KeyBinding::new("shift-f3", FindPrevAction, None),
        KeyBinding::new("escape", DismissOverlay, None),
    ]);
}

const UI_FONT: &str = ".SystemUIFont";
const MONO_FONT: &str = "Consolas";

#[derive(Clone, Debug)]
enum PendingAction {
    NewFile,
    OpenDialog,
    Reload,
    LoadPath { path: PathBuf, record_history: bool },
    NavigateBack,
    NavigateForward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewMode {
    Preview,
    Split,
    Edit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DerivedMode {
    Ste100,
    SalesArticle,
}

impl DerivedMode {
    fn panel_title(self) -> &'static str {
        match self {
            Self::Ste100 => "ASD-STE100",
            Self::SalesArticle => "Sales Article",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Ste100 => "-STE.md",
            Self::SalesArticle => "-Sales.md",
        }
    }
}

#[derive(Clone, Debug)]
enum ContextMenuTarget {
    MainEditor,
    DerivedEditor,
    PreviewBlock { block_text: String, is_derived: bool },
}

#[derive(Clone, Debug)]
struct ContextMenuState {
    position: Point<Pixels>,
    target: ContextMenuTarget,
}

pub struct MarkdownViewer {
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    source_scroll_handle: ScrollHandle,
    outline_scroll_handle: ScrollHandle,
    latex_ref_scroll_handle: ScrollHandle,
    editor: Entity<SourceEditor>,
    _editor_sub: Subscription,
    current_path: Option<PathBuf>,
    is_untitled: bool,
    raw_source: String,
    last_saved_source: String,
    is_dirty: bool,
    document: Document,
    history_back: Vec<Option<PathBuf>>,
    history_forward: Vec<Option<PathBuf>>,
    theme_mode: ThemeMode,
    show_outline: bool,
    view_mode: ViewMode,
    show_table_builder: bool,
    show_latex_ref: bool,
    table_cols: usize,
    table_rows: usize,
    table_align: TableAlign,
    zoom: f32,
    status_message: Option<String>,
    error_message: Option<String>,
    pending_action: Option<PendingAction>,
    last_window_title: String,
    // Settings & ASD-STE100 split pane
    settings: Entity<SettingsModel>,
    _settings_sub: Subscription,
    settings_window: Option<WindowHandle<SettingsWindow>>,
    ste_open: bool,
    ste_mode: DerivedMode,
    ste_loading: bool,
    ste_progress: Option<String>,
    ste_cancel: Option<Arc<AtomicBool>>,
    ste_raw: String,
    ste_doc: Document,
    ste_editor: Entity<SourceEditor>,
    _ste_editor_sub: Subscription,
    ste_preview_scroll: ScrollHandle,
    ste_view_override: Option<bool>,
    ste_model_label: String,
    ste_review_reasons: Vec<String>,
    ste_error: Option<String>,
    // Find / Replace
    find_open: bool,
    replace_open: bool,
    find_field: Entity<TextField>,
    replace_field: Entity<TextField>,
    _find_sub: Subscription,
    _replace_sub: Subscription,
    search_options: SearchOptions,
    search_matches: Vec<Range<usize>>,
    search_active_idx: Option<usize>,
    search_error: Option<String>,
    // Right-click context menu
    context_menu: Option<ContextMenuState>,
}

impl Focusable for MarkdownViewer {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl MarkdownViewer {
    pub fn new(
        initial_path: Option<PathBuf>,
        settings: Entity<SettingsModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);

        let source_scroll_handle = ScrollHandle::new();
        let editor_scroll = source_scroll_handle.clone();
        let editor = cx.new(|cx| SourceEditor::new(editor_scroll, cx));
        let editor_sub = cx.subscribe(&editor, |this, editor, event, cx| {
            match event {
                EditorEvent::Changed => {
                    let new_text = editor.read(cx).text().to_string();
                    this.raw_source = new_text;
                    this.is_dirty = this.raw_source != this.last_saved_source;
                    this.document = parse_markdown(&this.raw_source);
                    this.status_message = None;
                    if this.find_open {
                        this.recompute_search_matches(false, cx);
                    }
                    cx.notify();
                }
                EditorEvent::ContextMenu { position } => {
                    this.context_menu = Some(ContextMenuState {
                        position: *position,
                        target: ContextMenuTarget::MainEditor,
                    });
                    cx.notify();
                }
            }
        });

        let ste_source_scroll = ScrollHandle::new();
        let ste_editor = cx.new(|cx| SourceEditor::new(ste_source_scroll, cx));
        let ste_editor_sub = cx.subscribe(&ste_editor, |this, ed, event, cx| {
            match event {
                EditorEvent::Changed => {
                    let new_text = ed.read(cx).text().to_string();
                    this.ste_raw = new_text;
                    this.ste_doc = parse_markdown(&this.ste_raw);
                    cx.notify();
                }
                EditorEvent::ContextMenu { position } => {
                    this.context_menu = Some(ContextMenuState {
                        position: *position,
                        target: ContextMenuTarget::DerivedEditor,
                    });
                    cx.notify();
                }
            }
        });

        let init_theme = Theme::dark();
        let find_field = cx.new(|cx| TextField::new("", "Find...", false, init_theme, cx));
        let find_sub = cx.subscribe_in(&find_field, window, |this, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed => {
                    this.recompute_search_matches(true, cx);
                }
                TextFieldEvent::Submit => {
                    this.find_next(cx);
                }
                TextFieldEvent::SubmitShift => {
                    this.find_prev(cx);
                }
                TextFieldEvent::Cancel => {
                    this.close_find_bar(window, cx);
                }
            }
        });

        let replace_field =
            cx.new(|cx| TextField::new("", "Replace with...", false, init_theme, cx));
        let replace_sub = cx.subscribe_in(&replace_field, window, |this, _, event, window, cx| {
            match event {
                TextFieldEvent::Changed => {
                    cx.notify();
                }
                TextFieldEvent::Submit => {
                    this.replace_current_match(cx);
                }
                TextFieldEvent::SubmitShift => {
                    this.replace_all_in_document(cx);
                }
                TextFieldEvent::Cancel => {
                    this.close_find_bar(window, cx);
                }
            }
        });

        let settings_sub = cx.subscribe(&settings, |this, _, _: &SettingsChanged, cx| {
            this.status_message = Some("Settings saved".to_string());
            cx.notify();
        });

        let mut viewer = Self {
            focus_handle,
            scroll_handle: ScrollHandle::new(),
            source_scroll_handle,
            outline_scroll_handle: ScrollHandle::new(),
            latex_ref_scroll_handle: ScrollHandle::new(),
            editor,
            _editor_sub: editor_sub,
            current_path: None,
            is_untitled: false,
            raw_source: String::new(),
            last_saved_source: String::new(),
            is_dirty: false,
            document: Document::default(),
            history_back: Vec::new(),
            history_forward: Vec::new(),
            theme_mode: ThemeMode::Dark,
            show_outline: true,
            view_mode: ViewMode::Preview,
            show_table_builder: false,
            show_latex_ref: false,
            table_cols: 3,
            table_rows: 3,
            table_align: TableAlign::Left,
            zoom: 1.0,
            status_message: None,
            error_message: None,
            pending_action: None,
            last_window_title: String::new(),
            settings,
            _settings_sub: settings_sub,
            settings_window: None,
            ste_open: false,
            ste_mode: DerivedMode::Ste100,
            ste_loading: false,
            ste_progress: None,
            ste_cancel: None,
            ste_raw: String::new(),
            ste_doc: Document::default(),
            ste_editor,
            _ste_editor_sub: ste_editor_sub,
            ste_preview_scroll: ScrollHandle::new(),
            ste_view_override: None,
            ste_model_label: String::new(),
            ste_review_reasons: Vec::new(),
            ste_error: None,
            find_open: false,
            replace_open: false,
            find_field,
            replace_field,
            _find_sub: find_sub,
            _replace_sub: replace_sub,
            search_options: SearchOptions::default(),
            search_matches: Vec::new(),
            search_active_idx: None,
            search_error: None,
            context_menu: None,
        };

        if let Some(path) = initial_path {
            viewer.load_file(path, false, window, cx);
        } else {
            viewer.load_welcome(window, cx);
        }

        viewer
    }

    fn update_window_title(&mut self, window: &mut Window) {
        let dot = if self.is_dirty { "• " } else { "" };
        let title = match &self.current_path {
            Some(path) => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("SimpleMD");
                format!("{dot}{name} — SimpleMD")
            }
            None if self.is_untitled => format!("{dot}Untitled.md — SimpleMD"),
            None => format!("{dot}SimpleMD — Welcome"),
        };
        if title != self.last_window_title {
            window.set_window_title(&title);
            self.last_window_title = title;
        }
    }

    fn sync_editor_content(&mut self, cx: &mut Context<Self>) {
        let content = self.raw_source.clone();
        self.editor.update(cx, |ed, cx| {
            ed.set_text(&content, cx);
        });
        let normalized = self.editor.read(cx).text().to_string();
        self.raw_source = normalized.clone();
        self.last_saved_source = normalized;
        self.is_dirty = false;
        if self.find_open {
            self.recompute_search_matches(false, cx);
        }
    }

    // --- Find & Replace ---

    fn open_find_bar(&mut self, with_replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.find_open = true;
        if with_replace {
            self.replace_open = true;
        }
        // Pre-fill Find with selected single-line editor text if any
        if let Some(sel) = self.editor.read(cx).selected_text()
            && !sel.is_empty()
            && !sel.contains('\n')
            && sel.len() <= 160
        {
            self.find_field.update(cx, |f, cx| {
                f.set_text(sel, cx);
                f.select_all_text(cx);
            });
        } else {
            self.find_field.update(cx, |f, cx| f.select_all_text(cx));
        }
        self.recompute_search_matches(true, cx);
        window.focus(&self.find_field.focus_handle(cx));
        cx.notify();
    }

    fn close_find_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.replace_open = false;
        self.search_matches.clear();
        self.search_active_idx = None;
        self.search_error = None;
        self.editor.update(cx, |ed, cx| {
            ed.set_search_highlights(Vec::new(), None, cx);
        });
        if self.is_editing() {
            window.focus(&self.editor.focus_handle(cx));
        } else {
            window.focus(&self.focus_handle);
        }
        cx.notify();
    }

    fn recompute_search_matches(&mut self, jump_to_nearest: bool, cx: &mut Context<Self>) {
        let query = self.find_field.read(cx).text().to_string();
        let res = find_matches(&self.raw_source, &query, self.search_options);
        self.search_error = res.error;
        self.search_matches = res.matches;

        if self.search_matches.is_empty() {
            self.search_active_idx = None;
        } else if jump_to_nearest {
            let cursor = self.editor.read(cx).cursor_offset();
            let idx = self
                .search_matches
                .iter()
                .position(|r| r.start >= cursor)
                .unwrap_or(0);
            self.search_active_idx = Some(idx);
            self.focus_active_match(cx);
        } else {
            let idx = self
                .search_active_idx
                .unwrap_or(0)
                .min(self.search_matches.len() - 1);
            self.search_active_idx = Some(idx);
        }

        self.sync_editor_search_highlights(cx);
        cx.notify();
    }

    fn sync_editor_search_highlights(&mut self, cx: &mut Context<Self>) {
        let matches = self.search_matches.clone();
        let active = self.search_active_idx;
        self.editor.update(cx, |ed, cx| {
            ed.set_search_highlights(matches, active, cx);
        });
    }

    fn focus_active_match(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.search_active_idx else {
            return;
        };
        let Some(range) = self.search_matches.get(idx).cloned() else {
            return;
        };
        if self.is_editing() {
            self.editor.update(cx, |ed, cx| {
                ed.select_range(range.clone(), cx);
            });
        }
        if self.view_mode != ViewMode::Edit {
            let query = self.find_field.read(cx).text().to_string();
            if !query.is_empty() {
                let mut seen = 0usize;
                for (block_idx, block) in self.document.blocks.iter().enumerate() {
                    let btxt = block_plain_text(block);
                    let count = find_matches(&btxt, &query, self.search_options).matches.len();
                    if count > 0 {
                        if idx < seen + count {
                            self.scroll_handle.scroll_to_top_of_item(block_idx);
                            break;
                        }
                        seen += count;
                    }
                }
            }
        }
    }

    fn find_next(&mut self, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            self.recompute_search_matches(true, cx);
            return;
        }
        let next = match self.search_active_idx {
            Some(i) => (i + 1) % self.search_matches.len(),
            None => 0,
        };
        self.search_active_idx = Some(next);
        self.focus_active_match(cx);
        self.sync_editor_search_highlights(cx);
        cx.notify();
    }

    fn find_prev(&mut self, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            self.recompute_search_matches(true, cx);
            return;
        }
        let prev = match self.search_active_idx {
            Some(0) | None => self.search_matches.len() - 1,
            Some(i) => i - 1,
        };
        self.search_active_idx = Some(prev);
        self.focus_active_match(cx);
        self.sync_editor_search_highlights(cx);
        cx.notify();
    }

    fn replace_current_match(&mut self, cx: &mut Context<Self>) {
        if self.search_matches.is_empty() {
            return;
        }
        let idx = self.search_active_idx.unwrap_or(0);
        let Some(range) = self.search_matches.get(idx).cloned() else {
            return;
        };
        let query = self.find_field.read(cx).text().to_string();
        let replacement_tpl = self.replace_field.read(cx).text().to_string();
        let matched = &self.raw_source[range.clone()];
        let expanded = match expand_replacement(matched, &query, &replacement_tpl, self.search_options) {
            Ok(s) => s,
            Err(err) => {
                self.search_error = Some(err);
                cx.notify();
                return;
            }
        };

        let after_offset = range.start + expanded.len();
        self.editor.update(cx, |ed, cx| {
            ed.replace_range_with_undo(range, &expanded, cx);
        });
        // Recompute and advance to the next match after replacement
        let res = find_matches(&self.raw_source, &query, self.search_options);
        self.search_error = res.error;
        self.search_matches = res.matches;
        if self.search_matches.is_empty() {
            self.search_active_idx = None;
        } else {
            let next = self
                .search_matches
                .iter()
                .position(|r| r.start >= after_offset)
                .unwrap_or(0);
            self.search_active_idx = Some(next);
            self.focus_active_match(cx);
        }
        self.sync_editor_search_highlights(cx);
        cx.notify();
    }

    fn replace_all_in_document(&mut self, cx: &mut Context<Self>) {
        let query = self.find_field.read(cx).text().to_string();
        if query.is_empty() {
            return;
        }
        let replacement = self.replace_field.read(cx).text().to_string();
        match replace_all_matches(&self.raw_source, &query, &replacement, self.search_options) {
            Ok((new_text, count)) => {
                if count > 0 {
                    self.editor.update(cx, |ed, cx| {
                        ed.replace_all_with_undo(new_text, cx);
                    });
                    self.status_message = Some(format!(
                        "Replaced {count} {}",
                        if count == 1 { "match" } else { "matches" }
                    ));
                } else {
                    self.status_message = Some("No matches to replace".to_string());
                }
                self.recompute_search_matches(false, cx);
            }
            Err(err) => {
                self.search_error = Some(err);
                cx.notify();
            }
        }
    }

    fn render_find_replace_bar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let query_empty = self.find_field.read(cx).text().is_empty();
        let count_text = if let Some(err) = &self.search_error {
            err.clone()
        } else if query_empty {
            String::new()
        } else if self.search_matches.is_empty() {
            "No matches".to_string()
        } else {
            let cur = self.search_active_idx.map(|i| i + 1).unwrap_or(1);
            format!("{cur} / {}", self.search_matches.len())
        };
        let has_matches = !self.search_matches.is_empty();

        div()
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(6.0))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap(px(5.0))
            // Find row
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.fmt_button(
                        "find-toggle-replace",
                        if self.replace_open { "▾" } else { "▸" },
                        self.replace_open,
                        true,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            this.replace_open = !this.replace_open;
                            if this.replace_open {
                                window.focus(&this.replace_field.focus_handle(cx));
                            }
                            cx.notify();
                        }),
                    ))
                    .child(div().w(px(240.0)).child(self.find_field.clone()))
                    .child(self.fmt_button(
                        "find-opt-case",
                        "Aa",
                        self.search_options.case_sensitive,
                        true,
                        FontWeight::SEMIBOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.search_options.case_sensitive = !this.search_options.case_sensitive;
                            this.recompute_search_matches(true, cx);
                        }),
                    ))
                    .child(self.fmt_button(
                        "find-opt-word",
                        "W",
                        self.search_options.whole_word,
                        true,
                        FontWeight::SEMIBOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.search_options.whole_word = !this.search_options.whole_word;
                            this.recompute_search_matches(true, cx);
                        }),
                    ))
                    .child(self.fmt_button(
                        "find-opt-regex",
                        ".*",
                        self.search_options.use_regex,
                        true,
                        FontWeight::SEMIBOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.search_options.use_regex = !this.search_options.use_regex;
                            this.recompute_search_matches(true, cx);
                        }),
                    ))
                    .child(self.fmt_button(
                        "find-prev-btn",
                        "↑",
                        false,
                        has_matches,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| this.find_prev(cx)),
                    ))
                    .child(self.fmt_button(
                        "find-next-btn",
                        "↓",
                        false,
                        has_matches,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| this.find_next(cx)),
                    ))
                    .when(!count_text.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(6.0))
                                .text_xs()
                                .text_color(if self.search_error.is_some() {
                                    theme.error_text
                                } else {
                                    theme.text_muted
                                })
                                .child(count_text),
                        )
                    })
                    .child(self.fmt_button(
                        "find-close-btn",
                        "✕",
                        false,
                        true,
                        FontWeight::NORMAL,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, window, cx| this.close_find_bar(window, cx)),
                    )),
            )
            // Replace row
            .when(self.replace_open, |el| {
                el.child(
                    div()
                        .w_full()
                        .pl(px(26.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().w(px(240.0)).child(self.replace_field.clone()))
                        .child(self.fmt_button(
                            "replace-one-btn",
                            "Replace",
                            false,
                            has_matches,
                            FontWeight::MEDIUM,
                            FontStyle::Normal,
                            theme,
                            cx.listener(|this, _, _, cx| this.replace_current_match(cx)),
                        ))
                        .child(self.fmt_button(
                            "replace-all-btn",
                            "Replace All",
                            false,
                            has_matches,
                            FontWeight::MEDIUM,
                            FontStyle::Normal,
                            theme,
                            cx.listener(|this, _, _, cx| this.replace_all_in_document(cx)),
                        ))
                        .when(self.search_options.use_regex, |el| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("Supports $1, $2 capture groups"),
                            )
                        }),
                )
            })
    }

    fn render_context_menu(
        &self,
        menu: &ContextMenuState,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let menu_w = 210.0_f32;
        let menu_h = match &menu.target {
            ContextMenuTarget::PreviewBlock { .. } => 170.0_f32,
            _ => 300.0_f32,
        };
        let vp = window.viewport_size();
        let max_x = (f32::from(vp.width) - menu_w - 8.0).max(8.0);
        let max_y = (f32::from(vp.height) - menu_h - 8.0).max(8.0);
        let x = f32::from(menu.position.x).clamp(8.0, max_x);
        let y = f32::from(menu.position.y).clamp(8.0, max_y);

        let sep = || {
            div()
                .w_full()
                .h(px(1.0))
                .my(px(3.0))
                .bg(theme.border_subtle)
                .into_any_element()
        };

        let make_item = |id: &'static str,
                         label: &'static str,
                         shortcut: &'static str,
                         enabled: bool,
                         on_click: Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App)>| {
            div()
                .id(id)
                .w_full()
                .px(px(10.0))
                .py(px(5.0))
                .rounded(px(4.0))
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(if enabled {
                    theme.text
                } else {
                    theme.text_muted.opacity(0.42)
                })
                .when(enabled, |el| {
                    el.cursor_pointer()
                        .hover(move |s| s.bg(theme.surface_hover))
                        .on_click(move |ev, win, cx| on_click(ev, win, cx))
                })
                .child(label)
                .when(!shortcut.is_empty(), |el| {
                    el.child(div().text_color(theme.text_muted).child(shortcut))
                })
                .into_any_element()
        };

        let mut items: Vec<AnyElement> = Vec::new();
        match &menu.target {
            ContextMenuTarget::MainEditor | ContextMenuTarget::DerivedEditor => {
                let is_main = matches!(menu.target, ContextMenuTarget::MainEditor);
                let ed = if is_main {
                    self.editor.clone()
                } else {
                    self.ste_editor.clone()
                };
                let has_sel = ed.read(cx).has_selection();
                let has_clip = cx.read_from_clipboard().and_then(|c| c.text()).is_some();
                let can_undo = ed.read(cx).can_undo();
                let can_redo = ed.read(cx).can_redo();

                let ed1 = ed.clone();
                items.push(make_item(
                    "ctx-cut",
                    "Cut",
                    "Ctrl+X",
                    has_sel,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed1.update(cx, |e, cx| e.cut_selection(cx));
                        window.focus(&ed1.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                let ed2 = ed.clone();
                items.push(make_item(
                    "ctx-copy",
                    "Copy",
                    "Ctrl+C",
                    has_sel,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed2.update(cx, |e, cx| e.copy_selection(cx));
                        this.status_message = Some("Copied selection".to_string());
                        window.focus(&ed2.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                let ed3 = ed.clone();
                items.push(make_item(
                    "ctx-paste",
                    "Paste",
                    "Ctrl+V",
                    has_clip,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed3.update(cx, |e, cx| e.paste_clipboard(cx));
                        window.focus(&ed3.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                items.push(sep());
                let ed4 = ed.clone();
                items.push(make_item(
                    "ctx-sel-word",
                    "Select Word",
                    "",
                    true,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed4.update(cx, |e, cx| e.select_word_at_cursor(cx));
                        window.focus(&ed4.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                let ed5 = ed.clone();
                items.push(make_item(
                    "ctx-sel-line",
                    "Select Line",
                    "",
                    true,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed5.update(cx, |e, cx| e.select_line_at_cursor(cx));
                        window.focus(&ed5.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                let ed6 = ed.clone();
                items.push(make_item(
                    "ctx-sel-all",
                    "Select All",
                    "Ctrl+A",
                    true,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed6.update(cx, |e, cx| e.select_all_content(cx));
                        window.focus(&ed6.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                if is_main {
                    items.push(sep());
                    items.push(make_item(
                        "ctx-find",
                        "Find...",
                        "Ctrl+F",
                        true,
                        Box::new(cx.listener(|this, _, window, cx| {
                            this.open_find_bar(false, window, cx);
                        })),
                    ));
                    items.push(make_item(
                        "ctx-replace",
                        "Find & Replace...",
                        "Ctrl+H",
                        true,
                        Box::new(cx.listener(|this, _, window, cx| {
                            this.open_find_bar(true, window, cx);
                        })),
                    ));
                }
                items.push(sep());
                let ed7 = ed.clone();
                items.push(make_item(
                    "ctx-undo",
                    "Undo",
                    "Ctrl+Z",
                    can_undo,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed7.update(cx, |e, cx| e.trigger_undo(cx));
                        window.focus(&ed7.focus_handle(cx));
                        cx.notify();
                    })),
                ));
                let ed8 = ed.clone();
                items.push(make_item(
                    "ctx-redo",
                    "Redo",
                    "Ctrl+Y",
                    can_redo,
                    Box::new(cx.listener(move |this, _, window, cx| {
                        this.context_menu = None;
                        ed8.update(cx, |e, cx| e.trigger_redo(cx));
                        window.focus(&ed8.focus_handle(cx));
                        cx.notify();
                    })),
                ));
            }
            ContextMenuTarget::PreviewBlock {
                block_text,
                is_derived,
            } => {
                let text_copy = block_text.clone();
                let is_derived = *is_derived;
                items.push(make_item(
                    "ctx-copy-block",
                    "Copy Block Text",
                    "",
                    !text_copy.is_empty(),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.context_menu = None;
                        this.copy_text(text_copy.clone(), "Copied block text", cx);
                    })),
                ));
                items.push(make_item(
                    "ctx-copy-md",
                    if is_derived {
                        "Copy Output Markdown"
                    } else {
                        "Copy Full Markdown"
                    },
                    "",
                    true,
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.context_menu = None;
                        let all = if is_derived {
                            this.ste_raw.clone()
                        } else {
                            this.raw_source.clone()
                        };
                        this.copy_text(all, "Copied Markdown", cx);
                    })),
                ));
                items.push(sep());
                items.push(make_item(
                    "ctx-preview-find",
                    "Find...",
                    "Ctrl+F",
                    true,
                    Box::new(cx.listener(|this, _, window, cx| {
                        this.open_find_bar(false, window, cx);
                    })),
                ));
                if !is_derived {
                    items.push(make_item(
                        "ctx-preview-split",
                        "Open in Split View",
                        "Ctrl+Shift+U",
                        true,
                        Box::new(cx.listener(|this, _, window, cx| {
                            this.context_menu = None;
                            this.set_view_mode(ViewMode::Split, window, cx);
                        })),
                    ));
                    items.push(make_item(
                        "ctx-preview-edit",
                        "Edit Source",
                        "Ctrl+U",
                        true,
                        Box::new(cx.listener(|this, _, window, cx| {
                            this.context_menu = None;
                            this.set_view_mode(ViewMode::Edit, window, cx);
                        })),
                    ));
                } else {
                    items.push(make_item(
                        "ctx-derived-source",
                        "Edit Output Source",
                        "",
                        true,
                        Box::new(cx.listener(|this, _, window, cx| {
                            this.context_menu = None;
                            this.ste_view_override = Some(true);
                            window.focus(&this.ste_editor.focus_handle(cx));
                            cx.notify();
                        })),
                    ));
                }
            }
        }

        // Full-screen transparent backdrop + positioned floating menu
        div()
            .id("context-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("context-menu-card")
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(menu_w))
                    .p(px(5.0))
                    .rounded(px(7.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .children(items),
            )
    }

    fn load_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.current_path = None;
        self.is_untitled = false;
        self.raw_source = WELCOME_MARKDOWN.to_string();
        self.sync_editor_content(cx);
        self.document = parse_markdown(&self.raw_source);
        self.error_message = None;
        self.status_message = None;
        self.pending_action = None;
        self.scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
        self.source_scroll_handle
            .set_offset(gpui::point(px(0.0), px(0.0)));
        self.update_window_title(window);
    }

    fn new_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dirty {
            self.pending_action = Some(PendingAction::NewFile);
            cx.notify();
            return;
        }
        self.execute_new_document(window, cx);
    }

    fn execute_new_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.current_path.is_some() {
            self.history_back.push(self.current_path.clone());
            self.history_forward.clear();
        }
        self.current_path = None;
        self.is_untitled = true;
        self.raw_source = "# Untitled\n\n".to_string();
        self.sync_editor_content(cx);
        self.editor.update(cx, |ed, cx| {
            let end = ed.text().len();
            ed.jump_to_offset(end, cx);
        });
        self.document = parse_markdown(&self.raw_source);
        self.error_message = None;
        self.status_message = Some("New document".to_string());
        self.pending_action = None;
        self.view_mode = ViewMode::Edit;
        self.scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
        self.source_scroll_handle
            .set_offset(gpui::point(px(0.0), px(0.0)));
        self.update_window_title(window);
        window.focus(&self.editor.focus_handle(cx));
        cx.notify();
    }

    pub fn load_file(
        &mut self,
        path: PathBuf,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let resolved = fs::canonicalize(&path).unwrap_or(path);
        match fs::read_to_string(&resolved) {
            Ok(content) => {
                if record_history && self.current_path.as_ref() != Some(&resolved) {
                    self.history_back.push(self.current_path.clone());
                    self.history_forward.clear();
                }
                self.current_path = Some(resolved);
                self.is_untitled = false;
                self.raw_source = content;
                self.sync_editor_content(cx);
                self.document = parse_markdown(&self.raw_source);
                self.error_message = None;
                self.status_message = None;
                self.pending_action = None;
                self.scroll_handle.set_offset(gpui::point(px(0.0), px(0.0)));
                self.source_scroll_handle
                    .set_offset(gpui::point(px(0.0), px(0.0)));
                self.update_window_title(window);
            }
            Err(err) => {
                self.error_message = Some(format!(
                    "Could not open {}: {err}",
                    resolved.display()
                ));
            }
        }
    }

    fn request_load_file(
        &mut self,
        path: PathBuf,
        record_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dirty {
            self.pending_action = Some(PendingAction::LoadPath {
                path,
                record_history,
            });
            cx.notify();
            return;
        }
        self.load_file(path, record_history, window, cx);
        cx.notify();
    }

    fn save_file(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(path) = self.current_path.clone() {
            self.write_to_path(path, window, cx)
        } else {
            self.save_file_as(window, cx);
            false
        }
    }

    fn write_to_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let disk_text = self.editor.read(cx).text_for_save();
        match fs::write(&path, &disk_text) {
            Ok(()) => {
                let resolved = fs::canonicalize(&path).unwrap_or(path);
                let name = resolved
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
                    .to_string();
                self.current_path = Some(resolved);
                self.is_untitled = false;
                self.last_saved_source = self.raw_source.clone();
                self.is_dirty = false;
                self.error_message = None;
                self.status_message = Some(format!("Saved {name}"));
                self.update_window_title(window);
                cx.notify();
                true
            }
            Err(err) => {
                self.error_message = Some(format!("Could not save {}: {err}", path.display()));
                cx.notify();
                false
            }
        }
    }

    fn save_file_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directory = self
            .current_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        let suggested_name = self
            .current_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("untitled.md")
            .to_string();

        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested_name));

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let _ = this.update_in(cx, |viewer, window, cx| {
                    if viewer.write_to_path(path, window, cx)
                        && let Some(action) = viewer.pending_action.take()
                    {
                        viewer.run_pending_action(action, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dirty {
            self.pending_action = Some(PendingAction::Reload);
            cx.notify();
            return;
        }
        self.execute_reload(window, cx);
    }

    fn execute_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.current_path.clone() {
            let prev_offset = self.scroll_handle.offset();
            let prev_src_offset = self.source_scroll_handle.offset();
            self.load_file(path, false, window, cx);
            self.scroll_handle.set_offset(prev_offset);
            self.source_scroll_handle.set_offset(prev_src_offset);
            if self.error_message.is_none() {
                self.status_message = Some("Reloaded".to_string());
            }
        } else {
            self.status_message = Some("Nothing on disk to reload".to_string());
        }
        cx.notify();
    }

    fn open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_dirty {
            self.pending_action = Some(PendingAction::OpenDialog);
            cx.notify();
            return;
        }
        self.execute_open_file_dialog(window, cx);
    }

    fn execute_open_file_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open Markdown File".into()),
        });

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |viewer, window, cx| {
                    viewer.load_file(path, true, window, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn navigate_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.history_back.is_empty() {
            return;
        }
        if self.is_dirty {
            self.pending_action = Some(PendingAction::NavigateBack);
            cx.notify();
            return;
        }
        self.execute_navigate_back(window, cx);
    }

    fn execute_navigate_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.history_back.pop() {
            self.history_forward.push(self.current_path.clone());
            match target {
                Some(path) => self.load_file(path, false, window, cx),
                None => self.load_welcome(window, cx),
            }
            cx.notify();
        }
    }

    fn navigate_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.history_forward.is_empty() {
            return;
        }
        if self.is_dirty {
            self.pending_action = Some(PendingAction::NavigateForward);
            cx.notify();
            return;
        }
        self.execute_navigate_forward(window, cx);
    }

    fn execute_navigate_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.history_forward.pop() {
            self.history_back.push(self.current_path.clone());
            match target {
                Some(path) => self.load_file(path, false, window, cx),
                None => self.load_welcome(window, cx),
            }
            cx.notify();
        }
    }

    fn run_pending_action(
        &mut self,
        action: PendingAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_dirty = false;
        match action {
            PendingAction::NewFile => self.execute_new_document(window, cx),
            PendingAction::OpenDialog => self.execute_open_file_dialog(window, cx),
            PendingAction::Reload => self.execute_reload(window, cx),
            PendingAction::LoadPath {
                path,
                record_history,
            } => {
                self.load_file(path, record_history, window, cx);
                cx.notify();
            }
            PendingAction::NavigateBack => self.execute_navigate_back(window, cx),
            PendingAction::NavigateForward => self.execute_navigate_forward(window, cx),
        }
    }

    fn is_editing(&self) -> bool {
        matches!(self.view_mode, ViewMode::Edit | ViewMode::Split)
    }

    fn set_view_mode(&mut self, mode: ViewMode, window: &mut Window, cx: &mut Context<Self>) {
        self.view_mode = mode;
        if self.is_editing() {
            window.focus(&self.editor.focus_handle(cx));
        } else {
            self.show_table_builder = false;
            window.focus(&self.focus_handle);
        }
        cx.notify();
    }

    fn toggle_source_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.view_mode {
            ViewMode::Preview => ViewMode::Edit,
            ViewMode::Edit | ViewMode::Split => ViewMode::Preview,
        };
        self.set_view_mode(next, window, cx);
    }

    fn toggle_split_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.view_mode {
            ViewMode::Split => ViewMode::Preview,
            ViewMode::Preview | ViewMode::Edit => ViewMode::Split,
        };
        self.set_view_mode(next, window, cx);
    }

    fn apply_format_action(
        &mut self,
        action: FormatAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.update(cx, |ed, cx| {
            ed.apply_format(action, cx);
        });
        window.focus(&self.editor.focus_handle(cx));
        cx.notify();
    }

    fn handle_link(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let url = url.trim();
        if url.is_empty() {
            return;
        }

        if let Some(anchor) = url.strip_prefix('#') {
            self.scroll_to_slug(anchor, cx);
            return;
        }

        if url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("mailto:")
        {
            cx.open_url(url);
            self.status_message = Some(format!("Opened {url}"));
            cx.notify();
            return;
        }

        let (file_part, anchor_part) = match url.split_once('#') {
            Some((f, a)) => (f, Some(a)),
            None => (url, None),
        };

        let target_path = if Path::new(file_part).is_absolute() {
            PathBuf::from(file_part)
        } else if let Some(base) = self.current_path.as_ref().and_then(|p| p.parent()) {
            base.join(file_part)
        } else {
            PathBuf::from(file_part)
        };

        if target_path.exists() {
            if self.is_dirty {
                self.pending_action = Some(PendingAction::LoadPath {
                    path: target_path,
                    record_history: true,
                });
                cx.notify();
                return;
            }
            self.load_file(target_path, true, window, cx);
            if let Some(anchor) = anchor_part {
                self.scroll_to_slug(anchor, cx);
            }
            cx.notify();
        } else {
            self.error_message = Some(format!("Linked file not found: {url}"));
            cx.notify();
        }
    }

    fn scroll_to_slug(&mut self, slug: &str, cx: &mut Context<Self>) {
        let target = slug.to_lowercase();
        if let Some(entry) = self.document.toc.iter().find(|e| e.slug == target) {
            if self.view_mode == ViewMode::Edit {
                self.view_mode = ViewMode::Preview;
            }
            self.scroll_handle.scroll_to_top_of_item(entry.block_index);
            cx.notify();
        }
    }

    fn scroll_to_toc_entry(
        &mut self,
        block_index: usize,
        source_offset: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_editing() {
            self.editor.update(cx, |ed, cx| {
                ed.jump_to_offset(source_offset, cx);
            });
            window.focus(&self.editor.focus_handle(cx));
        }
        if self.view_mode != ViewMode::Edit {
            self.scroll_handle.scroll_to_top_of_item(block_index);
        }
        cx.notify();
    }

    fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status_message = Some(label.to_string());
        cx.notify();
    }

    fn adjust_zoom(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.zoom = (self.zoom + delta).clamp(0.7, 2.0);
        self.status_message = Some(format!("Zoom {}%", (self.zoom * 100.0).round() as i32));
        cx.notify();
    }

    fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        self.zoom = 1.0;
        self.status_message = Some("Zoom 100%".to_string());
        cx.notify();
    }

    fn s(&self, base_px: f32) -> gpui::Pixels {
        px(base_px * self.zoom)
    }

    fn display_title(&self) -> String {
        match &self.current_path {
            Some(path) => path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Untitled")
                .to_string(),
            None if self.is_untitled => "Untitled.md".to_string(),
            None => "Welcome Guide".to_string(),
        }
    }

    fn can_create_ste100(&self, cx: &Context<Self>) -> bool {
        self.settings.read(cx).settings.has_any_api_key()
            && self.current_path.is_some()
            && !self.is_dirty
    }

    fn can_create_sales_article(&self, cx: &Context<Self>) -> bool {
        self.settings.read(cx).settings.taleflare.exe_exists()
            && self.current_path.is_some()
            && !self.is_dirty
    }

    fn open_settings_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.settings_window
            && handle
                .update(cx, |_, window, _| {
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }

        let bounds = Bounds::centered(None, size(px(780.0), px(640.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Settings — SimpleMD".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let store = self.settings.clone();
        let theme_mode = self.theme_mode;
        if let Ok(handle) = cx.open_window(options, move |window, cx| {
            cx.new(|cx| SettingsWindow::new(store, theme_mode, window, cx))
        }) {
            self.settings_window = Some(handle);
        }
    }

    fn cancel_ste_stream(&mut self) {
        if let Some(flag) = self.ste_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.ste_loading = false;
        self.ste_progress = None;
    }

    fn start_ste100_conversion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_create_ste100(cx) {
            self.status_message = Some(
                "Save the document and configure an API key in Settings first".to_string(),
            );
            cx.notify();
            return;
        }

        let Some((provider, cfg)) = self.settings.read(cx).settings.resolved_active() else {
            self.status_message = Some("Configure an API key in Settings first".to_string());
            cx.notify();
            return;
        };

        self.cancel_ste_stream();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.ste_cancel = Some(cancel_flag.clone());

        self.ste_open = true;
        self.ste_mode = DerivedMode::Ste100;
        self.ste_loading = true;
        self.ste_progress = Some("Streaming ASD-STE100 rewrite...".to_string());
        self.ste_error = None;
        self.ste_review_reasons.clear();
        self.ste_view_override = None;
        self.ste_raw.clear();
        self.ste_doc = Document::default();
        self.ste_editor.update(cx, |ed, cx| ed.set_text("", cx));
        self.ste_preview_scroll
            .set_offset(gpui::point(px(0.0), px(0.0)));
        self.ste_model_label = format!("{} · {}", provider.display_name(), cfg.selected_model);
        self.status_message = Some(format!("Generating ASD-STE100 via {}...", provider.display_name()));

        let rx = start_ste100_stream(
            provider,
            cfg.api_key,
            cfg.selected_model,
            self.raw_source.clone(),
            cancel_flag.clone(),
        );

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(ev) = rx.recv().await {
                if cancel_flag.load(Ordering::Relaxed) {
                    let _ = this.update_in(cx, |viewer, _window, cx| {
                        viewer.ste_loading = false;
                        viewer.ste_progress = None;
                        viewer.ste_cancel = None;
                        viewer.status_message = Some("ASD-STE100 cancelled".to_string());
                        cx.notify();
                    });
                    break;
                }

                let mut done = false;
                let _ = this.update_in(cx, |viewer, _window, cx| {
                    match ev {
                        StreamEvent::Delta(chunk) => {
                            viewer.ste_raw.push_str(&chunk);
                            viewer.ste_doc = parse_markdown(&viewer.ste_raw);
                            let txt = viewer.ste_raw.clone();
                            viewer.ste_editor.update(cx, |ed, cx| ed.set_text(&txt, cx));
                        }
                        StreamEvent::Done => {
                            let cleaned = strip_outer_markdown_fence(&viewer.ste_raw);
                            viewer.ste_raw = cleaned.clone();
                            viewer.ste_doc = parse_markdown(&viewer.ste_raw);
                            viewer
                                .ste_editor
                                .update(cx, |ed, cx| ed.set_text(&cleaned, cx));
                            viewer.ste_loading = false;
                            viewer.ste_progress = None;
                            viewer.ste_cancel = None;
                            viewer.status_message = Some("ASD-STE100 version ready".to_string());
                            done = true;
                        }
                        StreamEvent::Cancelled => {
                            viewer.ste_loading = false;
                            viewer.ste_progress = None;
                            viewer.ste_cancel = None;
                            viewer.status_message = Some("ASD-STE100 cancelled".to_string());
                            done = true;
                        }
                        StreamEvent::Error(err) => {
                            viewer.ste_loading = false;
                            viewer.ste_progress = None;
                            viewer.ste_cancel = None;
                            viewer.ste_error = Some(err);
                            viewer.status_message = None;
                            done = true;
                        }
                    }
                    cx.notify();
                });

                if done {
                    break;
                }
            }
        })
        .detach();

        cx.notify();
    }

    fn start_sales_article_conversion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_create_sales_article(cx) {
            self.status_message = Some(
                "Save the document and verify TaleFlare tf.exe path in Settings first".to_string(),
            );
            cx.notify();
            return;
        }
        let Some(input_path) = self.current_path.clone() else {
            return;
        };
        let tf_settings = self.settings.read(cx).settings.taleflare.clone();

        self.cancel_ste_stream();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.ste_cancel = Some(cancel_flag.clone());

        self.ste_open = true;
        self.ste_mode = DerivedMode::SalesArticle;
        self.ste_loading = true;
        self.ste_progress = Some(format!(
            "Running TaleFlare ({})...",
            tf_settings.route.as_cli_str()
        ));
        self.ste_error = None;
        self.ste_review_reasons.clear();
        self.ste_view_override = None;
        self.ste_raw.clear();
        self.ste_doc = Document::default();
        self.ste_editor.update(cx, |ed, cx| ed.set_text("", cx));
        self.ste_preview_scroll
            .set_offset(gpui::point(px(0.0), px(0.0)));
        self.ste_model_label = format!("TaleFlare · {}", tf_settings.route.as_cli_str());
        self.status_message = Some("Generating Sales Article via TaleFlare...".to_string());

        let rx = start_taleflare_oneshot(input_path, tf_settings, cancel_flag.clone());

        cx.spawn_in(window, async move |this, cx| {
            while let Ok(ev) = rx.recv().await {
                if cancel_flag.load(Ordering::Relaxed) {
                    let _ = this.update_in(cx, |viewer, _window, cx| {
                        viewer.ste_loading = false;
                        viewer.ste_progress = None;
                        viewer.ste_cancel = None;
                        viewer.status_message = Some("Sales Article cancelled".to_string());
                        cx.notify();
                    });
                    break;
                }

                let mut done = false;
                let _ = this.update_in(cx, |viewer, _window, cx| {
                    match ev {
                        TaleFlareEvent::Progress(line) => {
                            viewer.ste_progress = Some(line);
                        }
                        TaleFlareEvent::Done(output) => {
                            let badge = output.summary_badge();
                            if !badge.is_empty() {
                                viewer.ste_model_label = badge;
                            }
                            let text = output.text.unwrap_or_default();
                            viewer.ste_raw = text.clone();
                            viewer.ste_doc = parse_markdown(&viewer.ste_raw);
                            viewer
                                .ste_editor
                                .update(cx, |ed, cx| ed.set_text(&text, cx));
                            viewer.ste_review_reasons = output.review_reasons;
                            viewer.ste_loading = false;
                            viewer.ste_progress = None;
                            viewer.ste_cancel = None;
                            viewer.status_message = Some("Sales Article ready".to_string());
                            done = true;
                        }
                        TaleFlareEvent::Cancelled => {
                            viewer.ste_loading = false;
                            viewer.ste_progress = None;
                            viewer.ste_cancel = None;
                            viewer.status_message = Some("Sales Article cancelled".to_string());
                            done = true;
                        }
                        TaleFlareEvent::Error(err) => {
                            viewer.ste_loading = false;
                            viewer.ste_progress = None;
                            viewer.ste_cancel = None;
                            viewer.ste_error = Some(err);
                            viewer.status_message = None;
                            done = true;
                        }
                    }
                    cx.notify();
                });

                if done {
                    break;
                }
            }
        })
        .detach();

        cx.notify();
    }

    fn save_ste_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ste_raw.trim().is_empty() {
            return;
        }
        let directory = self
            .current_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));

        let suggested_name = default_derived_filename(self.current_path.as_deref(), self.ste_mode);
        let content_to_save = self.ste_editor.read(cx).text_for_save();
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested_name));

        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = receiver.await {
                let _ = this.update_in(cx, |viewer, _window, cx| {
                    match fs::write(&path, &content_to_save) {
                        Ok(()) => {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("file")
                                .to_string();
                            viewer.status_message = Some(format!("Saved {name}"));
                            viewer.ste_error = None;
                        }
                        Err(err) => {
                            viewer.ste_error =
                                Some(format!("Could not save {}: {err}", path.display()));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn render_toolbar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let can_back = !self.history_back.is_empty();
        let can_forward = !self.history_forward.is_empty();
        let zoom_label = format!("{}%", (self.zoom * 100.0).round() as i32);
        let theme_label = match self.theme_mode {
            ThemeMode::Dark => "Light",
            ThemeMode::Light => "Dark",
        };
        let save_label = if self.is_dirty { "Save •" } else { "Save" };

        div()
            .w_full()
            .h(px(44.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.0))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(self.toolbar_button(
                        "nav-back",
                        "←",
                        false,
                        can_back,
                        theme,
                        cx.listener(|this, _, window, cx| this.navigate_back(window, cx)),
                    ))
                    .child(self.toolbar_button(
                        "nav-forward",
                        "→",
                        false,
                        can_forward,
                        theme,
                        cx.listener(|this, _, window, cx| this.navigate_forward(window, cx)),
                    ))
                    .child(self.toolbar_button(
                        "new-btn",
                        "New",
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| this.new_document(window, cx)),
                    ))
                    .child(self.toolbar_button(
                        "open-btn",
                        "Open",
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| this.open_file_dialog(window, cx)),
                    ))
                    .child(self.toolbar_button(
                        "save-btn",
                        save_label,
                        self.is_dirty,
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            this.save_file(window, cx);
                        }),
                    ))
                    .child(self.toolbar_button(
                        "save-as-btn",
                        "Save As",
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| this.save_file_as(window, cx)),
                    ))
                    .child(self.toolbar_button(
                        "reload-btn",
                        "Reload",
                        false,
                        self.current_path.is_some(),
                        theme,
                        cx.listener(|this, _, window, cx| this.reload(window, cx)),
                    ))
                    .child(
                        div()
                            .pl(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .when(self.is_dirty, |el| {
                                el.child(
                                    div()
                                        .w(px(7.0))
                                        .h(px(7.0))
                                        .rounded(px(4.0))
                                        .bg(theme.dirty_dot),
                                )
                            })
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.heading)
                                    .child(self.display_title()),
                            )
                            .when_some(self.status_message.clone(), |el, msg| {
                                el.child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(theme.badge_bg)
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(msg),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(self.toolbar_button(
                        "ste-create-btn",
                        if self.ste_loading && self.ste_mode == DerivedMode::Ste100 {
                            "Generating STE-100..."
                        } else {
                            "Create ASD-STE100 Version"
                        },
                        self.ste_open && self.ste_mode == DerivedMode::Ste100,
                        self.can_create_ste100(cx) && !self.ste_loading,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            this.start_ste100_conversion(window, cx);
                        }),
                    ))
                    .child(self.toolbar_button(
                        "sales-article-btn",
                        if self.ste_loading && self.ste_mode == DerivedMode::SalesArticle {
                            "Writing Sales..."
                        } else {
                            "Sales Article"
                        },
                        self.ste_open && self.ste_mode == DerivedMode::SalesArticle,
                        self.can_create_sales_article(cx) && !self.ste_loading,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            this.start_sales_article_conversion(window, cx);
                        }),
                    ))
                    .child(self.toolbar_button(
                        "settings-btn",
                        "Settings",
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.open_settings_window(cx);
                        }),
                    ))
                    .child(self.toolbar_button(
                        "outline-btn",
                        "Outline",
                        self.show_outline,
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.show_outline = !this.show_outline;
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(self.toolbar_button(
                                "mode-preview-btn",
                                "Preview",
                                self.view_mode == ViewMode::Preview,
                                true,
                                theme,
                                cx.listener(|this, _, window, cx| {
                                    this.set_view_mode(ViewMode::Preview, window, cx);
                                }),
                            ))
                            .child(self.toolbar_button(
                                "mode-split-btn",
                                "Split",
                                self.view_mode == ViewMode::Split,
                                true,
                                theme,
                                cx.listener(|this, _, window, cx| {
                                    this.set_view_mode(ViewMode::Split, window, cx);
                                }),
                            ))
                            .child(self.toolbar_button(
                                "mode-edit-btn",
                                "Edit",
                                self.view_mode == ViewMode::Edit,
                                true,
                                theme,
                                cx.listener(|this, _, window, cx| {
                                    this.set_view_mode(ViewMode::Edit, window, cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(self.toolbar_button(
                                "zoom-out",
                                "−",
                                false,
                                true,
                                theme,
                                cx.listener(|this, _, _, cx| this.adjust_zoom(-0.1, cx)),
                            ))
                            .child(self.toolbar_button(
                                "zoom-reset",
                                zoom_label,
                                false,
                                true,
                                theme,
                                cx.listener(|this, _, _, cx| this.reset_zoom(cx)),
                            ))
                            .child(self.toolbar_button(
                                "zoom-in",
                                "+",
                                false,
                                true,
                                theme,
                                cx.listener(|this, _, _, cx| this.adjust_zoom(0.1, cx)),
                            )),
                    )
                    .child(self.toolbar_button(
                        "theme-btn",
                        theme_label,
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.theme_mode = match this.theme_mode {
                                ThemeMode::Dark => ThemeMode::Light,
                                ThemeMode::Light => ThemeMode::Dark,
                            };
                            cx.notify();
                        }),
                    )),
            )
    }

    fn render_format_bar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let can_undo = self.editor.read(cx).can_undo();
        let can_redo = self.editor.read(cx).can_redo();

        let sep = || {
            div()
                .w(px(1.0))
                .h(px(16.0))
                .mx(px(2.0))
                .bg(theme.border)
        };

        div()
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(6.0))
            .bg(theme.sidebar_bg)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            // Common formatting
            .child(self.fmt_button(
                "fmt-h1",
                "H1",
                false,
                true,
                FontWeight::BOLD,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Heading(1), window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-h2",
                "H2",
                false,
                true,
                FontWeight::BOLD,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Heading(2), window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-h3",
                "H3",
                false,
                true,
                FontWeight::SEMIBOLD,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Heading(3), window, cx);
                }),
            ))
            .child(sep())
            .child(self.fmt_button(
                "fmt-bold",
                "B",
                false,
                true,
                FontWeight::BOLD,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Bold, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-italic",
                "I",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Italic,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Italic, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-strike",
                "S̶",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Strikethrough, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-code",
                "`Code`",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::InlineCode, window, cx);
                }),
            ))
            .child(sep())
            .child(self.fmt_button(
                "fmt-link",
                "Link",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Link, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-ul",
                "• List",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::BulletList, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-ol",
                "1. List",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::OrderedList, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-quote",
                "Quote",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::BlockQuote, window, cx);
                }),
            ))
            // Auxiliary formatting
            .child(sep())
            .child(self.fmt_button(
                "fmt-task",
                "☑ Task",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::TaskList, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-codeblock",
                "{ } Block",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::CodeBlock, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-table",
                "⊞ Table",
                self.show_table_builder,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.show_table_builder = !this.show_table_builder;
                    cx.notify();
                }),
            ))
            .child(self.fmt_button(
                "fmt-latex",
                "∑ LaTeX",
                self.show_latex_ref,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.show_latex_ref = !this.show_latex_ref;
                    cx.notify();
                }),
            ))
            .child(self.fmt_button(
                "fmt-image",
                "Image",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Image, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-callout",
                "Note",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::Callout, window, cx);
                }),
            ))
            .child(self.fmt_button(
                "fmt-hr",
                "― Rule",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.apply_format_action(FormatAction::HorizontalRule, window, cx);
                }),
            ))
            .child(sep())
            .child(self.fmt_button(
                "fmt-undo",
                "Undo",
                false,
                can_undo,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.editor.update(cx, |ed, cx| ed.trigger_undo(cx));
                    window.focus(&this.editor.focus_handle(cx));
                }),
            ))
            .child(self.fmt_button(
                "fmt-redo",
                "Redo",
                false,
                can_redo,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.editor.update(cx, |ed, cx| ed.trigger_redo(cx));
                    window.focus(&this.editor.focus_handle(cx));
                }),
            ))
            .child(sep())
            .child(self.fmt_button(
                "fmt-find",
                "Find / Replace",
                self.find_open,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    if this.find_open {
                        this.close_find_bar(window, cx);
                    } else {
                        this.open_find_bar(true, window, cx);
                    }
                }),
            ))
    }

    fn render_table_builder(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let cols = self.table_cols;
        let rows = self.table_rows;
        let align = self.table_align;

        div()
            .w_full()
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(6.0))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .text_xs()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("INSERT TABLE:"),
            )
            .child(self.fmt_button(
                "tbl-preset-2x2",
                "2×2",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(move |this, _, window, cx| {
                    this.show_table_builder = false;
                    this.apply_format_action(
                        FormatAction::Table {
                            cols: 2,
                            rows: 2,
                            align: this.table_align,
                        },
                        window,
                        cx,
                    );
                }),
            ))
            .child(self.fmt_button(
                "tbl-preset-3x3",
                "3×3",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(move |this, _, window, cx| {
                    this.show_table_builder = false;
                    this.apply_format_action(
                        FormatAction::Table {
                            cols: 3,
                            rows: 3,
                            align: this.table_align,
                        },
                        window,
                        cx,
                    );
                }),
            ))
            .child(self.fmt_button(
                "tbl-preset-4x3",
                "4×3",
                false,
                true,
                FontWeight::MEDIUM,
                FontStyle::Normal,
                theme,
                cx.listener(move |this, _, window, cx| {
                    this.show_table_builder = false;
                    this.apply_format_action(
                        FormatAction::Table {
                            cols: 4,
                            rows: 3,
                            align: this.table_align,
                        },
                        window,
                        cx,
                    );
                }),
            ))
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(div().text_color(theme.text_muted).child("Cols"))
                    .child(self.fmt_button(
                        "tbl-cols-dec",
                        "−",
                        false,
                        cols > 1,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_cols = this.table_cols.saturating_sub(1).max(1);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .w(px(18.0))
                            .text_center()
                            .text_color(theme.heading)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{cols}")),
                    )
                    .child(self.fmt_button(
                        "tbl-cols-inc",
                        "+",
                        false,
                        cols < 8,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_cols = (this.table_cols + 1).min(8);
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(div().text_color(theme.text_muted).child("Rows"))
                    .child(self.fmt_button(
                        "tbl-rows-dec",
                        "−",
                        false,
                        rows > 1,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_rows = this.table_rows.saturating_sub(1).max(1);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .w(px(18.0))
                            .text_center()
                            .text_color(theme.heading)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{rows}")),
                    )
                    .child(self.fmt_button(
                        "tbl-rows-inc",
                        "+",
                        false,
                        rows < 12,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_rows = (this.table_rows + 1).min(12);
                            cx.notify();
                        }),
                    )),
            )
            .child(div().w(px(1.0)).h(px(14.0)).bg(theme.border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.0))
                    .child(self.fmt_button(
                        "tbl-align-left",
                        "Left",
                        align == TableAlign::Left,
                        true,
                        FontWeight::MEDIUM,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_align = TableAlign::Left;
                            cx.notify();
                        }),
                    ))
                    .child(self.fmt_button(
                        "tbl-align-center",
                        "Center",
                        align == TableAlign::Center,
                        true,
                        FontWeight::MEDIUM,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_align = TableAlign::Center;
                            cx.notify();
                        }),
                    ))
                    .child(self.fmt_button(
                        "tbl-align-right",
                        "Right",
                        align == TableAlign::Right,
                        true,
                        FontWeight::MEDIUM,
                        FontStyle::Normal,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.table_align = TableAlign::Right;
                            cx.notify();
                        }),
                    )),
            )
            .child(self.fmt_button(
                "tbl-insert-custom",
                format!("Insert {cols}×{rows}"),
                true,
                true,
                FontWeight::SEMIBOLD,
                FontStyle::Normal,
                theme,
                cx.listener(move |this, _, window, cx| {
                    this.show_table_builder = false;
                    this.apply_format_action(
                        FormatAction::Table {
                            cols: this.table_cols,
                            rows: this.table_rows,
                            align: this.table_align,
                        },
                        window,
                        cx,
                    );
                }),
            ))
            .child(self.fmt_button(
                "tbl-close",
                "✕",
                false,
                true,
                FontWeight::NORMAL,
                FontStyle::Normal,
                theme,
                cx.listener(|this, _, window, cx| {
                    this.show_table_builder = false;
                    window.focus(&this.editor.focus_handle(cx));
                    cx.notify();
                }),
            ))
    }

    fn render_latex_ref_panel(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut group_els = Vec::new();
        let mut btn_idx: usize = 0;

        for group in LATEX_REFERENCE {
            let is_symbol_grid = group.title.contains("Greek");
            let mut item_els = Vec::new();

            for item in group.items {
                let id = btn_idx;
                btn_idx += 1;
                let snippet = item.snippet;

                if is_symbol_grid {
                    item_els.push(
                        div()
                            .id(("latex-ref-item", id))
                            .w(px(116.0))
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(5.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.surface_hover))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(4.0))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.apply_format_action(
                                    FormatAction::InsertLatex(snippet),
                                    window,
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.math_text)
                                    .child(item.preview),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(MONO_FONT)
                                    .text_color(theme.text_muted)
                                    .child(item.hint),
                            )
                            .into_any_element(),
                    );
                } else {
                    item_els.push(
                        div()
                            .id(("latex-ref-item", id))
                            .w_full()
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(5.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.surface_hover))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.apply_format_action(
                                    FormatAction::InsertLatex(snippet),
                                    window,
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(28.0))
                                            .text_center()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.math_text)
                                            .child(item.preview),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(theme.text)
                                            .child(item.label),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(MONO_FONT)
                                    .text_color(theme.text_muted)
                                    .child(item.hint),
                            )
                            .into_any_element(),
                    );
                }
            }

            group_els.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .pt(px(4.0))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child(group.title.to_uppercase()),
                    )
                    .child(if is_symbol_grid {
                        div()
                            .w_full()
                            .flex()
                            .flex_wrap()
                            .gap(px(5.0))
                            .children(item_els)
                            .into_any_element()
                    } else {
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .children(item_els)
                            .into_any_element()
                    }),
            );
        }

        div()
            .w(px(270.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(theme.sidebar_bg)
            .border_l_1()
            .border_color(theme.border)
            .child(
                div()
                    .px(px(12.0))
                    .py(px(9.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("LATEX REFERENCE"),
                    )
                    .child(
                        div()
                            .id("close-latex-ref")
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .text_xs()
                            .text_color(theme.text_muted)
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.surface_hover))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.show_latex_ref = false;
                                window.focus(&this.editor.focus_handle(cx));
                                cx.notify();
                            }))
                            .child("✕"),
                    ),
            )
            .child(
                div()
                    .id("latex-ref-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.latex_ref_scroll_handle)
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w_full()
                            .p(px(8.0))
                            .rounded(px(6.0))
                            .bg(theme.math_bg)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .text_xs()
                            .text_color(theme.text)
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child("Use $...$ for inline math and $$...$$ for display equations. Click any item to insert:")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(self.fmt_button(
                                        "latex-inline-btn",
                                        "$ Inline $",
                                        true,
                                        true,
                                        FontWeight::SEMIBOLD,
                                        FontStyle::Normal,
                                        theme,
                                        cx.listener(|this, _, window, cx| {
                                            this.apply_format_action(
                                                FormatAction::InlineMath,
                                                window,
                                                cx,
                                            );
                                        }),
                                    ))
                                    .child(self.fmt_button(
                                        "latex-block-btn",
                                        "$$ Block $$",
                                        true,
                                        true,
                                        FontWeight::SEMIBOLD,
                                        FontStyle::Normal,
                                        theme,
                                        cx.listener(|this, _, window, cx| {
                                            this.apply_format_action(
                                                FormatAction::DisplayMath,
                                                window,
                                                cx,
                                            );
                                        }),
                                    )),
                            ),
                    )
                    .children(group_els),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn fmt_button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        active: bool,
        enabled: bool,
        weight: FontWeight,
        style: FontStyle,
        theme: Theme,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let bg = if active {
            theme.surface_active
        } else {
            theme.surface
        };
        let fg = if !enabled {
            theme.text_muted.opacity(0.4)
        } else if active {
            theme.heading
        } else {
            theme.text
        };

        let mut btn = div()
            .id(id)
            .px(px(7.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(bg)
            .border_1()
            .border_color(if active {
                theme.accent.opacity(0.65)
            } else {
                theme.border_subtle
            })
            .text_xs()
            .font_weight(weight)
            .text_color(fg);

        if style == FontStyle::Italic {
            btn = btn.italic();
        }

        btn.when(enabled, |el| {
            el.cursor_pointer()
                .hover(move |s| s.bg(theme.surface_hover))
                .on_click(on_click)
        })
        .child(label.into())
    }

    fn render_unsaved_banner(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .px(px(14.0))
            .py(px(8.0))
            .bg(theme.warning_bg)
            .border_b_1()
            .border_color(theme.warning_text.opacity(0.4))
            .flex()
            .items_center()
            .justify_between()
            .text_xs()
            .text_color(theme.warning_text)
            .child("You have unsaved changes. Save before continuing?")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.toolbar_button(
                        "unsaved-save",
                        "Save",
                        true,
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            if this.save_file(window, cx)
                                && let Some(action) = this.pending_action.take()
                            {
                                this.run_pending_action(action, window, cx);
                            }
                        }),
                    ))
                    .child(self.toolbar_button(
                        "unsaved-discard",
                        "Discard",
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, window, cx| {
                            if let Some(action) = this.pending_action.take() {
                                this.run_pending_action(action, window, cx);
                            }
                        }),
                    ))
                    .child(self.toolbar_button(
                        "unsaved-cancel",
                        "Cancel",
                        false,
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.pending_action = None;
                            cx.notify();
                        }),
                    )),
            )
    }

    fn toolbar_button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        active: bool,
        enabled: bool,
        theme: Theme,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let bg = if active {
            theme.surface_active
        } else {
            theme.surface
        };
        let fg = if !enabled {
            theme.text_muted.opacity(0.45)
        } else if active {
            theme.heading
        } else {
            theme.text
        };

        div()
            .id(id)
            .px(px(9.0))
            .py(px(4.0))
            .rounded(px(5.0))
            .bg(bg)
            .border_1()
            .border_color(if active {
                theme.accent.opacity(0.6)
            } else {
                theme.border
            })
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg)
            .when(enabled, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(theme.surface_hover))
                    .on_click(on_click)
            })
            .child(label.into())
    }

    fn render_outline(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut items = Vec::with_capacity(self.document.toc.len());
        for (idx, entry) in self.document.toc.iter().enumerate() {
            let indent = px((entry.level.saturating_sub(1) as f32) * 12.0 + 10.0);
            let block_index = entry.block_index;
            let source_offset = entry.source_offset;
            let is_top = entry.level <= 2;

            items.push(
                div()
                    .id(("toc-item", idx))
                    .w_full()
                    .pl(indent)
                    .pr(px(10.0))
                    .py(px(5.0))
                    .rounded(px(5.0))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.surface_hover))
                    .text_xs()
                    .font_weight(if is_top {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if is_top { theme.text } else { theme.text_muted })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.scroll_to_toc_entry(block_index, source_offset, window, cx);
                    }))
                    .child(entry.title.clone()),
            );
        }

        div()
            .w(px(240.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(theme.sidebar_bg)
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .px(px(14.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("OUTLINE"),
            )
            .child(
                div()
                    .id("outline-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.outline_scroll_handle)
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .when(items.is_empty(), |el| {
                        el.child(
                            div()
                                .px(px(8.0))
                                .py(px(12.0))
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child("No headings in this document."),
                        )
                    })
                    .children(items),
            )
    }

    fn render_status_bar(&self, theme: Theme, cx: &Context<Self>) -> impl IntoElement {
        let path_text = match &self.current_path {
            Some(path) => path.display().to_string(),
            None if self.is_untitled => "Untitled document — press Ctrl+S to save".to_string(),
            None => "Built-in welcome document — drop any .md file to open".to_string(),
        };
        let stats = &self.document.stats;
        let stats_text = if self.is_editing() {
            let (line, col) = self.editor.read(cx).cursor_line_col();
            format!(
                "Ln {line}, Col {col}  ·  {} words  ·  {} lines  ·  {} headings",
                stats.words, stats.lines, stats.headings
            )
        } else {
            format!(
                "{} words  ·  {} lines  ·  {} headings  ·  ~{} min read",
                stats.words, stats.lines, stats.headings, stats.read_minutes
            )
        };

        div()
            .w_full()
            .h(px(28.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px(px(14.0))
            .bg(theme.surface)
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .text_color(theme.text_muted)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .overflow_hidden()
                    .when(self.is_dirty, |el| {
                        el.child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(3.0))
                                .bg(theme.warning_bg)
                                .text_color(theme.warning_text)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Modified"),
                        )
                    })
                    .child(div().overflow_hidden().child(path_text)),
            )
            .child(div().flex_shrink_0().pl(px(12.0)).child(stats_text))
    }

    fn compute_doc_content_width(&self, window: &Window) -> f32 {
        let sidebar_w = if self.show_outline { 240.0 } else { 0.0 };
        let latex_w = if self.is_editing() && self.show_latex_ref {
            270.0
        } else {
            0.0
        };
        let viewport_w: f32 = window.viewport_size().width.into();
        let workspace_w = (viewport_w - sidebar_w - latex_w).max(360.0);
        let pane_count = 1.0
            + if self.view_mode == ViewMode::Split { 1.0 } else { 0.0 }
            + if self.ste_open { 1.0 } else { 0.0 };
        let pane_w = workspace_w / pane_count;
        let avail_w = (pane_w - 72.0).max(220.0);
        avail_w.min(1120.0)
    }

    fn render_document(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content_width = self.compute_doc_content_width(window);

        let mut id_counter: usize = 0;
        let blocks: Vec<AnyElement> = self
            .document
            .blocks
            .iter()
            .enumerate()
            .map(|(b_idx, block)| {
                let rendered =
                    self.render_block(block, content_width, theme, &mut id_counter, cx);
                let plain = block_plain_text(block);
                div()
                    .id(("doc-block", b_idx))
                    .w(px(content_width))
                    .flex_shrink_0()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            this.context_menu = Some(ContextMenuState {
                                position: ev.position,
                                target: ContextMenuTarget::PreviewBlock {
                                    block_text: plain.clone(),
                                    is_derived: false,
                                },
                            });
                            cx.notify();
                        }),
                    )
                    .child(rendered)
                    .into_any_element()
            })
            .collect();

        div()
            .id("doc-scroll")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .flex()
            .flex_col()
            .items_center()
            .px(px(36.0))
            .py(px(28.0))
            .gap(self.s(14.0))
            .children(blocks)
            .child(div().h(px(48.0)).flex_shrink_0())
    }

    fn render_ste_split_pane(
        &self,
        theme: Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let show_source = self
            .ste_view_override
            .unwrap_or(self.view_mode == ViewMode::Edit);
        let has_content = !self.ste_raw.trim().is_empty();
        let default_name = default_derived_filename(self.current_path.as_deref(), self.ste_mode);
        let panel_title = self.ste_mode.panel_title();
        let copy_label = match self.ste_mode {
            DerivedMode::Ste100 => "Copied ASD-STE100 Markdown",
            DerivedMode::SalesArticle => "Copied Sales Article Markdown",
        };
        let progress_msg = self.ste_progress.clone().unwrap_or_else(|| match self.ste_mode {
            DerivedMode::Ste100 => "Rewriting document in ASD-STE100...".to_string(),
            DerivedMode::SalesArticle => "Running TaleFlare sales rewrite...".to_string(),
        });

        let body: AnyElement = if show_source {
            if self.ste_loading && !has_content {
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(theme.code_bg)
                    .p(px(24.0))
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child(progress_msg)
                    .into_any_element()
            } else {
                self.ste_editor.clone().into_any_element()
            }
        } else {
            let content_width = self.compute_doc_content_width(window);
            let mut id_counter: usize = 100_000;
            let blocks: Vec<AnyElement> = self
                .ste_doc
                .blocks
                .iter()
                .enumerate()
                .map(|(b_idx, block)| {
                    let rendered =
                        self.render_block(block, content_width, theme, &mut id_counter, cx);
                    let plain = block_plain_text(block);
                    div()
                        .id(("ste-block", b_idx))
                        .w(px(content_width))
                        .flex_shrink_0()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                this.context_menu = Some(ContextMenuState {
                                    position: ev.position,
                                    target: ContextMenuTarget::PreviewBlock {
                                        block_text: plain.clone(),
                                        is_derived: true,
                                    },
                                });
                                cx.notify();
                            }),
                        )
                        .child(rendered)
                        .into_any_element()
                })
                .collect();

            div()
                .id("ste-doc-scroll")
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .overflow_y_scroll()
                .track_scroll(&self.ste_preview_scroll)
                .flex()
                .flex_col()
                .items_center()
                .px(px(32.0))
                .py(px(24.0))
                .gap(self.s(14.0))
                .when(blocks.is_empty() && self.ste_loading, |el| {
                    el.child(
                        div()
                            .pt(px(24.0))
                            .text_sm()
                            .text_color(theme.text_muted)
                            .child(progress_msg),
                    )
                })
                .children(blocks)
                .child(div().h(px(48.0)).flex_shrink_0())
                .into_any_element()
        };

        let review_banner = if !self.ste_review_reasons.is_empty() {
            let items: Vec<AnyElement> = self
                .ste_review_reasons
                .iter()
                .map(|reason| {
                    div()
                        .text_xs()
                        .text_color(theme.warning_text)
                        .child(format!("• {reason}"))
                        .into_any_element()
                })
                .collect();
            Some(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(8.0))
                    .bg(theme.warning_bg)
                    .border_b_1()
                    .border_color(theme.warning_text.opacity(0.4))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.warning_text)
                                    .child("TaleFlare Claims Guard Review Notes:"),
                            )
                            .child(
                                div()
                                    .id("dismiss-review-reasons")
                                    .px(px(5.0))
                                    .py(px(1.0))
                                    .text_xs()
                                    .text_color(theme.warning_text)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.ste_review_reasons.clear();
                                        cx.notify();
                                    }))
                                    .child("✕"),
                            ),
                    )
                    .children(items),
            )
        } else {
            None
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.bg)
            // Split pane header
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px(px(12.0))
                    .py(px(7.0))
                    .bg(theme.surface)
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.heading)
                                    .child(panel_title),
                            )
                            .when(!self.ste_model_label.is_empty(), |el| {
                                el.child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(theme.badge_bg)
                                        .text_xs()
                                        .text_color(theme.text_muted)
                                        .child(self.ste_model_label.clone()),
                                )
                            })
                            .when(self.ste_loading, |el| {
                                el.child(
                                    div()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(theme.accent.opacity(0.2))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.accent)
                                        .child(match self.ste_mode {
                                            DerivedMode::Ste100 => "Streaming...",
                                            DerivedMode::SalesArticle => "Running...",
                                        }),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .when(self.ste_loading, |el| {
                                el.child(self.toolbar_button(
                                    "ste-cancel-btn",
                                    "Cancel",
                                    false,
                                    true,
                                    theme,
                                    cx.listener(|this, _, _, cx| {
                                        this.cancel_ste_stream();
                                        this.status_message = Some("Cancelled".to_string());
                                        cx.notify();
                                    }),
                                ))
                            })
                            .child(self.toolbar_button(
                                "ste-mode-toggle",
                                if show_source { "Preview" } else { "Source" },
                                show_source,
                                true,
                                theme,
                                cx.listener(move |this, _, _, cx| {
                                    this.ste_view_override = Some(!show_source);
                                    cx.notify();
                                }),
                            ))
                            .child(self.toolbar_button(
                                "ste-copy-btn",
                                "Copy",
                                false,
                                has_content,
                                theme,
                                cx.listener(move |this, _, _, cx| {
                                    let text = this.ste_raw.clone();
                                    this.copy_text(text, copy_label, cx);
                                }),
                            ))
                            .child(self.toolbar_button(
                                "ste-save-btn",
                                format!("Save ({default_name})"),
                                has_content && !self.ste_loading,
                                has_content && !self.ste_loading,
                                theme,
                                cx.listener(|this, _, window, cx| {
                                    this.save_ste_version(window, cx);
                                }),
                            ))
                            .child(self.toolbar_button(
                                "ste-close-btn",
                                "✕",
                                false,
                                true,
                                theme,
                                cx.listener(|this, _, _, cx| {
                                    this.cancel_ste_stream();
                                    this.ste_open = false;
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            // Claims guard review banner (TaleFlare)
            .when_some(review_banner, |el, b| el.child(b))
            // Error banner inside right pane
            .when_some(self.ste_error.clone(), |el, err| {
                el.child(
                    div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .bg(theme.error_bg)
                        .border_b_1()
                        .border_color(theme.error_text.opacity(0.4))
                        .text_xs()
                        .text_color(theme.error_text)
                        .child(err),
                )
            })
            .child(body)
    }

    fn render_block(
        &self,
        block: &Block,
        available_width: f32,
        theme: Theme,
        id_counter: &mut usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let available_width = available_width.max(120.0);
        match block {
            Block::Heading { level, text, .. } => {
                let (font_size, line_height, top_pad, has_border) = match level {
                    1 => (30.0, 38.0, 8.0, true),
                    2 => (23.0, 31.0, 14.0, true),
                    3 => (19.0, 26.0, 10.0, false),
                    4 => (16.5, 23.0, 8.0, false),
                    5 => (15.0, 21.0, 6.0, false),
                    _ => (14.0, 20.0, 6.0, false),
                };

                let color = if *level == 6 {
                    theme.text_muted
                } else {
                    theme.heading
                };

                div()
                    .w(px(available_width))
                    .pt(self.s(top_pad))
                    .when(has_border, |el| {
                        el.pb(self.s(8.0))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                    })
                    .text_size(self.s(font_size))
                    .line_height(self.s(line_height))
                    .child(self.render_rich_text(
                        text,
                        color,
                        FontWeight::BOLD,
                        theme,
                        id_counter,
                        cx,
                    ))
                    .into_any_element()
            }
            Block::Paragraph(text) => div()
                .w(px(available_width))
                .text_size(self.s(15.5))
                .line_height(self.s(25.0))
                .child(self.render_rich_text(
                    text,
                    theme.text,
                    FontWeight::NORMAL,
                    theme,
                    id_counter,
                    cx,
                ))
                .into_any_element(),
            Block::CodeBlock { language, code } => {
                let copy_id = *id_counter;
                *id_counter += 1;
                let code_for_copy = code.clone();
                let lang_label = if language.is_empty() {
                    "TEXT".to_string()
                } else {
                    language.to_uppercase()
                };

                div()
                    .w(px(available_width))
                    .rounded(px(8.0))
                    .bg(theme.code_bg)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(6.0))
                            .bg(theme.surface)
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(MONO_FONT)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text_muted)
                                    .child(lang_label),
                            )
                            .child(
                                div()
                                    .id(("copy-code", copy_id))
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_xs()
                                    .text_color(theme.text)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.surface_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_text(
                                            code_for_copy.clone(),
                                            "Copied code block",
                                            cx,
                                        );
                                    }))
                                    .child("Copy"),
                            ),
                    )
                    .child(
                        div()
                            .w(px((available_width - 2.0).max(100.0)))
                            .p(px(14.0))
                            .font_family(MONO_FONT)
                            .text_size(self.s(13.5))
                            .line_height(self.s(20.5))
                            .text_color(theme.text)
                            .child(code.clone()),
                    )
                    .into_any_element()
            }
            Block::MathBlock { raw, formatted } => {
                let copy_id = *id_counter;
                *id_counter += 1;
                let raw_for_copy = raw.clone();

                div()
                    .w(px(available_width))
                    .rounded(px(8.0))
                    .bg(theme.math_bg)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(5.0))
                            .bg(theme.surface.opacity(0.7))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(MONO_FONT)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.math_text)
                                    .child("LATEX"),
                            )
                            .child(
                                div()
                                    .id(("copy-math", copy_id))
                                    .px(px(8.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_xs()
                                    .text_color(theme.text)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(theme.surface_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_text(
                                            raw_for_copy.clone(),
                                            "Copied LaTeX",
                                            cx,
                                        );
                                    }))
                                    .child("Copy TeX"),
                            ),
                    )
                    .child(
                        div()
                            .w(px((available_width - 2.0).max(100.0)))
                            .px(px(18.0))
                            .py(px(16.0))
                            .text_center()
                            .text_size(self.s(18.0))
                            .line_height(self.s(28.0))
                            .italic()
                            .text_color(theme.heading)
                            .child(formatted.clone()),
                    )
                    .into_any_element()
            }
            Block::BlockQuote(blocks) => {
                let inner_width = (available_width - 34.0).max(120.0);
                let inner: Vec<AnyElement> = blocks
                    .iter()
                    .map(|b| self.render_block(b, inner_width, theme, id_counter, cx))
                    .collect();

                div()
                    .w(px(available_width))
                    .pl(px(16.0))
                    .pr(px(14.0))
                    .py(px(10.0))
                    .bg(theme.quote_bg)
                    .border_l_4()
                    .border_color(theme.quote_bar)
                    .rounded_r(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(self.s(8.0))
                    .text_color(theme.text_muted)
                    .children(inner)
                    .into_any_element()
            }
            Block::List {
                ordered_start,
                items,
            } => self.render_list(*ordered_start, items, available_width, theme, id_counter, cx),
            Block::Table(table) => {
                self.render_table(table, available_width, theme, id_counter, cx)
            }
            Block::Image { url, alt } => self.render_image(url, alt, available_width, theme),
            Block::Rule => div()
                .w(px(available_width))
                .py(self.s(6.0))
                .child(div().w_full().h(px(1.0)).bg(theme.border))
                .into_any_element(),
        }
    }

    fn render_list(
        &self,
        ordered_start: Option<u64>,
        items: &[ListItemData],
        available_width: f32,
        theme: Theme,
        id_counter: &mut usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item_content_width = (available_width - 36.0).max(120.0);
        let mut rows = Vec::with_capacity(items.len());
        for (idx, item) in items.iter().enumerate() {
            let marker = if let Some(checked) = item.checked {
                div()
                    .w(px(24.0))
                    .flex_shrink_0()
                    .pt(self.s(4.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .w(px(15.0))
                            .h(px(15.0))
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(if checked {
                                theme.checkbox_done
                            } else {
                                theme.border
                            })
                            .bg(if checked {
                                theme.checkbox_done.opacity(0.2)
                            } else {
                                theme.surface
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.checkbox_done)
                            .child(if checked { "✓" } else { "" }),
                    )
                    .into_any_element()
            } else {
                let marker_text = match ordered_start {
                    Some(start) => format!("{}.", start + idx as u64),
                    None => "•".to_string(),
                };
                div()
                    .w(px(24.0))
                    .flex_shrink_0()
                    .text_size(self.s(15.5))
                    .line_height(self.s(25.0))
                    .text_color(theme.accent)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(marker_text)
                    .into_any_element()
            };

            let item_blocks: Vec<AnyElement> = item
                .blocks
                .iter()
                .map(|b| self.render_block(b, item_content_width, theme, id_counter, cx))
                .collect();

            rows.push(
                div()
                    .w(px((available_width - 6.0).max(120.0)))
                    .flex()
                    .items_start()
                    .gap(px(6.0))
                    .child(marker)
                    .child(
                        div()
                            .w(px(item_content_width))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(self.s(6.0))
                            .children(item_blocks),
                    ),
            );
        }

        div()
            .w(px(available_width))
            .pl(px(6.0))
            .flex()
            .flex_col()
            .gap(self.s(6.0))
            .children(rows)
            .into_any_element()
    }

    fn render_table(
        &self,
        table: &TableData,
        available_width: f32,
        theme: Theme,
        id_counter: &mut usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let col_count = table
            .headers
            .len()
            .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
        if col_count == 0 {
            return div().into_any_element();
        }

        let inner_width = (available_width - 2.0).max(120.0);
        let col_widths = compute_column_widths(table, col_count, inner_width, self.zoom);

        let header_cells: Vec<AnyElement> = (0..col_count)
            .map(|col_idx| {
                let cell = table.headers.get(col_idx);
                let align = table
                    .alignments
                    .get(col_idx)
                    .copied()
                    .unwrap_or(TableAlignment::None);
                self.render_table_cell(
                    cell,
                    col_widths[col_idx],
                    align,
                    true,
                    col_idx > 0,
                    theme,
                    id_counter,
                    cx,
                )
            })
            .collect();

        let body_rows: Vec<AnyElement> = table
            .rows
            .iter()
            .enumerate()
            .map(|(row_idx, row)| {
                let cells: Vec<AnyElement> = (0..col_count)
                    .map(|col_idx| {
                        let cell = row.get(col_idx);
                        let align = table
                            .alignments
                            .get(col_idx)
                            .copied()
                            .unwrap_or(TableAlignment::None);
                        self.render_table_cell(
                            cell,
                            col_widths[col_idx],
                            align,
                            false,
                            col_idx > 0,
                            theme,
                            id_counter,
                            cx,
                        )
                    })
                    .collect();

                div()
                    .w(px(inner_width))
                    .flex()
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .when(row_idx % 2 == 1, |el| el.bg(theme.table_alt_row_bg))
                    .children(cells)
                    .into_any_element()
            })
            .collect();

        div()
            .w(px(available_width))
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .w(px(inner_width))
                    .flex()
                    .bg(theme.table_header_bg)
                    .children(header_cells),
            )
            .children(body_rows)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_table_cell(
        &self,
        cell: Option<&RichText>,
        col_width: f32,
        align: TableAlignment,
        is_header: bool,
        has_left_border: bool,
        theme: Theme,
        id_counter: &mut usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let h_pad = if col_width < 70.0 { 8.0 } else { 12.0 };
        let mut container = div()
            .w(px(col_width))
            .flex_shrink_0()
            .overflow_hidden()
            .px(px(h_pad))
            .py(px(8.0))
            .text_size(self.s(13.5))
            .line_height(self.s(20.5));

        if has_left_border {
            container = container.border_l_1().border_color(theme.border_subtle);
        }

        container = match align {
            TableAlignment::Center => container.text_center(),
            TableAlignment::Right => container.text_right(),
            TableAlignment::Left | TableAlignment::None => container.text_left(),
        };

        if let Some(rt) = cell {
            let color = if is_header { theme.heading } else { theme.text };
            let weight = if is_header {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            };
            container
                .child(self.render_rich_text(rt, color, weight, theme, id_counter, cx))
                .into_any_element()
        } else {
            container.into_any_element()
        }
    }

    fn render_image(&self, url: &str, alt: &str, available_width: f32, theme: Theme) -> AnyElement {
        let local_path = if url.starts_with("http://") || url.starts_with("https://") {
            None
        } else {
            let candidate = if Path::new(url).is_absolute() {
                PathBuf::from(url)
            } else if let Some(base) = self.current_path.as_ref().and_then(|p| p.parent()) {
                base.join(url)
            } else {
                PathBuf::from(url)
            };
            candidate.exists().then_some(candidate)
        };

        let caption = if alt.is_empty() {
            url.to_string()
        } else {
            alt.to_string()
        };

        if let Some(path) = local_path {
            div()
                .w(px(available_width))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    img(path)
                        .max_w_full()
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(theme.border_subtle),
                )
                .when(!alt.is_empty(), |el| {
                    el.child(div().text_xs().text_color(theme.text_muted).child(caption))
                })
                .into_any_element()
        } else {
            div()
                .w(px(available_width))
                .p(px(12.0))
                .rounded(px(6.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .text_xs()
                .text_color(theme.text_muted)
                .child(format!("Image: {caption} ({url})"))
                .into_any_element()
        }
    }

    fn render_rich_text(
        &self,
        rt: &RichText,
        base_color: gpui::Hsla,
        base_weight: FontWeight,
        theme: Theme,
        id_counter: &mut usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if rt.text.is_empty() {
            return div().into_any_element();
        }

        let highlight_ranges = if self.find_open {
            let query = self.find_field.read(cx).text();
            if !query.is_empty() {
                find_matches(&rt.text, query, self.search_options).matches
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let runs = build_text_runs(rt, base_color, base_weight, theme, &highlight_ranges);
        let styled = StyledText::new(rt.text.clone()).with_runs(runs);

        if rt.links.is_empty() {
            styled.into_any_element()
        } else {
            let id = *id_counter;
            *id_counter += 1;
            let ranges: Vec<_> = rt.links.iter().map(|l| l.range.clone()).collect();
            let urls: Vec<String> = rt.links.iter().map(|l| l.url.clone()).collect();

            let entity = cx.entity().clone();
            InteractiveText::new(ElementId::NamedInteger("md-text".into(), id as u64), styled)
                .on_click(ranges, move |clicked_idx, window, cx| {
                    if let Some(url) = urls.get(clicked_idx).cloned() {
                        entity.update(cx, |this, cx| {
                            this.handle_link(&url, window, cx);
                        });
                    }
                })
                .into_any_element()
        }
    }
}

fn build_text_runs(
    rt: &RichText,
    base_color: gpui::Hsla,
    base_weight: FontWeight,
    theme: Theme,
    highlights: &[Range<usize>],
) -> Vec<TextRun> {
    let mut base_runs = Vec::new();
    let mut cursor = 0usize;

    let make_font = |family: &'static str, weight: FontWeight, style: FontStyle| Font {
        family: family.into(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight,
        style,
    };

    for span in &rt.spans {
        if span.range.start > cursor {
            base_runs.push((
                cursor..span.range.start,
                TextRun {
                    len: span.range.start - cursor,
                    font: make_font(UI_FONT, base_weight, FontStyle::Normal),
                    color: base_color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                },
            ));
        }

        let len = span.range.end.saturating_sub(span.range.start);
        if len == 0 {
            continue;
        }

        let s = &span.style;
        let weight = if s.bold {
            FontWeight::BOLD
        } else {
            base_weight
        };
        let font_style = if s.italic || s.math {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let family = if s.code { MONO_FONT } else { UI_FONT };
        let color = if s.link_index.is_some() {
            theme.link
        } else if s.code {
            theme.inline_code_text
        } else if s.math {
            theme.math_text
        } else {
            base_color
        };
        let background_color = if s.code {
            Some(theme.inline_code_bg)
        } else if s.math {
            Some(theme.math_bg)
        } else {
            None
        };
        let underline = s.link_index.map(|_| UnderlineStyle {
            color: Some(theme.link.opacity(0.75)),
            thickness: px(1.0),
            wavy: false,
        });
        let strikethrough = s.strikethrough.then(|| StrikethroughStyle {
            color: Some(color.opacity(0.8)),
            thickness: px(1.0),
        });

        base_runs.push((
            span.range.clone(),
            TextRun {
                len,
                font: make_font(family, weight, font_style),
                color,
                background_color,
                underline,
                strikethrough,
            },
        ));
        cursor = span.range.end;
    }

    if cursor < rt.text.len() {
        base_runs.push((
            cursor..rt.text.len(),
            TextRun {
                len: rt.text.len() - cursor,
                font: make_font(UI_FONT, base_weight, FontStyle::Normal),
                color: base_color,
                background_color: None,
                underline: None,
                strikethrough: None,
            },
        ));
    }

    if highlights.is_empty() {
        return base_runs.into_iter().map(|(_, r)| r).collect();
    }

    // Split runs along search highlight boundaries
    let mut out = Vec::with_capacity(base_runs.len() + highlights.len() * 2);
    for (range, run) in base_runs {
        let mut pos = range.start;
        for hl in highlights {
            if hl.end <= pos {
                continue;
            }
            if hl.start >= range.end {
                break;
            }
            let inter_start = hl.start.max(pos);
            let inter_end = hl.end.min(range.end);
            if inter_start > pos {
                let mut before = run.clone();
                before.len = inter_start - pos;
                out.push(before);
            }
            if inter_end > inter_start {
                let mut mid = run.clone();
                mid.len = inter_end - inter_start;
                mid.background_color = Some(theme.search_active_bg);
                out.push(mid);
            }
            pos = inter_end;
        }
        if pos < range.end {
            let mut tail = run;
            tail.len = range.end - pos;
            out.push(tail);
        }
    }
    out
}

fn block_plain_text(block: &Block) -> String {
    match block {
        Block::Heading { text, .. } | Block::Paragraph(text) => text.text.clone(),
        Block::CodeBlock { code, .. } => code.clone(),
        Block::MathBlock { raw, .. } => raw.clone(),
        Block::BlockQuote(inner) => inner
            .iter()
            .map(block_plain_text)
            .collect::<Vec<_>>()
            .join("\n"),
        Block::List {
            ordered_start,
            items,
        } => items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let prefix = match (item.checked, ordered_start) {
                    (Some(true), _) => "[x] ".to_string(),
                    (Some(false), _) => "[ ] ".to_string(),
                    (None, Some(start)) => format!("{}. ", start + i as u64),
                    (None, None) => "- ".to_string(),
                };
                let body = item
                    .blocks
                    .iter()
                    .map(block_plain_text)
                    .collect::<Vec<_>>()
                    .join("\n");
                format!("{prefix}{body}")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Table(table) => {
            let mut lines = Vec::new();
            let header = table
                .headers
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\t");
            lines.push(header);
            for row in &table.rows {
                lines.push(
                    row.iter()
                        .map(|c| c.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\t"),
                );
            }
            lines.join("\n")
        }
        Block::Image { alt, url } => {
            if alt.is_empty() {
                url.clone()
            } else {
                alt.clone()
            }
        }
        Block::Rule => "---".to_string(),
    }
}

impl Render for MarkdownViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_mode(self.theme_mode);
        let theme_key = match self.theme_mode {
            ThemeMode::Dark => 0,
            ThemeMode::Light => 1,
        };
        self.editor.update(cx, |ed, _| {
            ed.set_appearance(theme, theme_key, self.zoom);
        });
        self.ste_editor.update(cx, |ed, _| {
            ed.set_appearance(theme, theme_key, self.zoom);
        });
        self.find_field.update(cx, |f, _| f.set_theme(theme));
        self.replace_field.update(cx, |f, _| f.set_theme(theme));
        self.update_window_title(window);

        div()
            .id("simplemd-root")
            .relative()
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg)
            .text_color(theme.text)
            .font_family(UI_FONT)
            .on_action(cx.listener(|this, _: &NewFile, window, cx| {
                this.new_document(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                this.open_file_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveFile, window, cx| {
                this.save_file(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveFileAs, window, cx| {
                this.save_file_as(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ReloadFile, window, cx| {
                this.reload(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleOutline, _, cx| {
                this.show_outline = !this.show_outline;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSource, window, cx| {
                this.toggle_source_mode(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSplit, window, cx| {
                this.toggle_split_mode(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, _, cx| {
                this.theme_mode = match this.theme_mode {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                };
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.adjust_zoom(0.1, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.adjust_zoom(-0.1, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.reset_zoom(cx);
            }))
            .on_action(cx.listener(|this, _: &NavigateBack, window, cx| {
                this.navigate_back(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NavigateForward, window, cx| {
                this.navigate_forward(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenFind, window, cx| {
                this.open_find_bar(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenReplace, window, cx| {
                this.open_find_bar(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindNextAction, _, cx| {
                if this.find_open {
                    this.find_next(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FindPrevAction, _, cx| {
                if this.find_open {
                    this.find_prev(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &DismissOverlay, window, cx| {
                if this.context_menu.is_some() {
                    this.context_menu = None;
                    cx.notify();
                } else if this.find_open {
                    this.close_find_bar(window, cx);
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(first) = paths.paths().first() {
                    this.request_load_file(first.clone(), true, window, cx);
                }
            }))
            .child(self.render_toolbar(theme, cx))
            .when(self.is_editing(), |el| {
                el.child(self.render_format_bar(theme, cx))
            })
            .when(self.is_editing() && self.show_table_builder, |el| {
                el.child(self.render_table_builder(theme, cx))
            })
            .when(self.find_open, |el| {
                el.child(self.render_find_replace_bar(theme, cx))
            })
            .when(self.pending_action.is_some(), |el| {
                el.child(self.render_unsaved_banner(theme, cx))
            })
            .when_some(self.error_message.clone(), |el, err| {
                el.child(
                    div()
                        .w_full()
                        .px(px(14.0))
                        .py(px(8.0))
                        .bg(theme.error_bg)
                        .border_b_1()
                        .border_color(theme.error_text.opacity(0.4))
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .text_color(theme.error_text)
                        .child(err)
                        .child(
                            div()
                                .id("dismiss-error")
                                .px(px(6.0))
                                .py(px(2.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.error_message = None;
                                    cx.notify();
                                }))
                                .child("✕"),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .when(self.show_outline, |el| {
                        el.child(self.render_outline(theme, cx))
                    })
                    .when(self.is_editing(), |el| el.child(self.editor.clone()))
                    .when(self.view_mode != ViewMode::Edit, |el| {
                        let preview = self.render_document(theme, window, cx);
                        if self.view_mode == ViewMode::Split {
                            el.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .flex()
                                    .border_l_1()
                                    .border_color(theme.border)
                                    .child(preview),
                            )
                        } else {
                            el.child(preview)
                        }
                    })
                    .when(self.is_editing() && self.show_latex_ref, |el| {
                        el.child(self.render_latex_ref_panel(theme, cx))
                    })
                    .when(self.ste_open, |el| {
                        el.child(self.render_ste_split_pane(theme, window, cx))
                    }),
            )
            .child(self.render_status_bar(theme, cx))
            .when_some(self.context_menu.clone(), |el, m| {
                el.child(self.render_context_menu(&m, theme, window, cx))
            })
    }
}

fn default_derived_filename(original_path: Option<&Path>, mode: DerivedMode) -> String {
    let stem = original_path
        .and_then(|p| p.file_stem())
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("document");
    format!("{stem}{}", mode.suffix())
}

fn compute_column_widths(
    table: &TableData,
    col_count: usize,
    total_width: f32,
    zoom: f32,
) -> Vec<f32> {
    if col_count == 0 {
        return Vec::new();
    }
    if col_count == 1 {
        return vec![total_width];
    }

    let mut min_widths = Vec::with_capacity(col_count);
    let mut weights = Vec::with_capacity(col_count);

    for col in 0..col_count {
        let header_len = table
            .headers
            .get(col)
            .map(|h| h.text.chars().count())
            .unwrap_or(0);
        let mut lengths: Vec<usize> = table
            .rows
            .iter()
            .map(|r| r.get(col).map(|c| c.text.chars().count()).unwrap_or(0))
            .collect();
        lengths.push(header_len);
        lengths.sort_unstable();

        let max_len = *lengths.last().unwrap_or(&0);
        let p80_idx = ((lengths.len().saturating_sub(1)) * 4) / 5;
        let p80_len = lengths.get(p80_idx).copied().unwrap_or(max_len);

        let is_compact = max_len <= 6;
        let min_w = if is_compact {
            ((max_len.max(1) as f32) * 9.5 * zoom + 26.0).clamp(44.0 * zoom, 84.0 * zoom)
        } else {
            ((header_len.min(14) as f32) * 8.5 * zoom + 28.0).clamp(76.0 * zoom, 150.0 * zoom)
        };
        let weight = if is_compact {
            0.0
        } else {
            (p80_len.max(header_len).clamp(6, 140) as f32).powf(0.75)
        };

        min_widths.push(min_w);
        weights.push(weight);
    }

    let min_sum: f32 = min_widths.iter().sum();
    let mut widths = if min_sum >= total_width {
        let scale = total_width / min_sum;
        min_widths.into_iter().map(|w| w * scale).collect::<Vec<_>>()
    } else {
        let extra = total_width - min_sum;
        let weight_sum: f32 = weights.iter().sum();
        if weight_sum > 0.0 {
            min_widths
                .into_iter()
                .zip(weights)
                .map(|(min_w, w)| min_w + extra * (w / weight_sum))
                .collect()
        } else {
            let share = extra / col_count as f32;
            min_widths.into_iter().map(|min_w| min_w + share).collect()
        }
    };

    // Floor intermediate columns to integer pixels and assign remainder to the last column
    // so total width matches `total_width` cleanly with no subpixel drift.
    let mut running = 0.0;
    for w in widths.iter_mut().take(col_count - 1) {
        *w = w.floor();
        running += *w;
    }
    if let Some(last) = widths.last_mut() {
        *last = (total_width - running).max(1.0);
    }
    widths
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown;

    #[test]
    fn proportional_table_widths_keep_index_column_compact() {
        let md = "\
| # | Finding | Area | Where |
| --- | --- | --- | --- |
| 1 | Running `NightlyDepreciationRun` would wipe the imputed capital sum and drop four columns | Depreciation | `NightlyDepreciationRun` |
| 2 | Maintenance contract revenue has been counted twice since 12 Nov, in both `ContractProfit` and `Jobs` | Maintenance | `ContractProfit` |
";
        let doc = parse_markdown(md);
        let Block::Table(table) = &doc.blocks[0] else {
            panic!("expected table");
        };
        let widths = compute_column_widths(table, 4, 1000.0, 1.0);
        assert_eq!(widths.len(), 4);
        assert!((widths.iter().sum::<f32>() - 1000.0).abs() < 0.01);
        assert!(widths[0] < 70.0, "expected compact # column, got {}", widths[0]);
        assert!(widths[1] > widths[2] * 1.5, "expected Finding wider than Area: {widths:?}");
    }

    #[test]
    fn builds_default_derived_filenames_from_original_path() {
        assert_eq!(
            default_derived_filename(Some(Path::new(r"C:\docs\manual.md")), DerivedMode::Ste100),
            "manual-STE.md"
        );
        assert_eq!(
            default_derived_filename(
                Some(Path::new("guide.v2.markdown")),
                DerivedMode::SalesArticle
            ),
            "guide.v2-Sales.md"
        );
        assert_eq!(
            default_derived_filename(None, DerivedMode::SalesArticle),
            "document-Sales.md"
        );
    }
}
