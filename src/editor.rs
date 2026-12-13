use crate::theme::Theme;
use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    FontFeatures, FontStyle, FontWeight, GlobalElementId, IntoElement, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollHandle, ShapedLine, SharedString, Style, TextRun, UTF16Selection, Window,
    WrappedLine, actions, div, fill, point, prelude::*, px, relative, size,
};
use std::ops::Range;
use std::rc::Rc;

pub const MONO_FONT: &str = "Consolas";

actions!(
    source_editor,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Enter,
        Indent,
        Outdent,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        Home,
        End,
        SelectHome,
        SelectEnd,
        DocStart,
        DocEnd,
        SelectDocStart,
        SelectDocEnd,
        PageUp,
        PageDown,
        SelectPageUp,
        SelectPageDown,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo,
        FormatBold,
        FormatItalic,
        FormatInlineCode,
        FormatLink,
    ]
);

pub fn register_editor_keybindings(cx: &mut App) {
    let ctx = Some("SourceEditor");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, ctx),
        KeyBinding::new("ctrl-delete", DeleteWordRight, ctx),
        KeyBinding::new("enter", Enter, ctx),
        KeyBinding::new("tab", Indent, ctx),
        KeyBinding::new("shift-tab", Outdent, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new("ctrl-left", WordLeft, ctx),
        KeyBinding::new("ctrl-right", WordRight, ctx),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, ctx),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("shift-home", SelectHome, ctx),
        KeyBinding::new("shift-end", SelectEnd, ctx),
        KeyBinding::new("ctrl-home", DocStart, ctx),
        KeyBinding::new("ctrl-end", DocEnd, ctx),
        KeyBinding::new("ctrl-shift-home", SelectDocStart, ctx),
        KeyBinding::new("ctrl-shift-end", SelectDocEnd, ctx),
        KeyBinding::new("pageup", PageUp, ctx),
        KeyBinding::new("pagedown", PageDown, ctx),
        KeyBinding::new("shift-pageup", SelectPageUp, ctx),
        KeyBinding::new("shift-pagedown", SelectPageDown, ctx),
        KeyBinding::new("ctrl-a", SelectAll, ctx),
        KeyBinding::new("ctrl-c", Copy, ctx),
        KeyBinding::new("ctrl-x", Cut, ctx),
        KeyBinding::new("ctrl-v", Paste, ctx),
        KeyBinding::new("ctrl-z", Undo, ctx),
        KeyBinding::new("ctrl-y", Redo, ctx),
        KeyBinding::new("ctrl-shift-z", Redo, ctx),
        KeyBinding::new("ctrl-b", FormatBold, ctx),
        KeyBinding::new("ctrl-i", FormatItalic, ctx),
        KeyBinding::new("ctrl-e", FormatInlineCode, ctx),
        KeyBinding::new("ctrl-k", FormatLink, ctx),
    ]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatAction {
    Heading(u8),
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    Link,
    BulletList,
    OrderedList,
    BlockQuote,
    TaskList,
    CodeBlock,
    Table {
        cols: usize,
        rows: usize,
        align: TableAlign,
    },
    InlineMath,
    DisplayMath,
    InsertLatex(&'static str),
    Image,
    Callout,
    HorizontalRule,
}

#[derive(Clone, Debug)]
pub enum EditorEvent {
    Changed,
    ContextMenu { position: Point<Pixels> },
}

#[derive(Clone, Debug)]
struct UndoEntry {
    content: String,
    selected_range: Range<usize>,
    selection_reversed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    None,
    InsertChar,
    DeleteChar,
    Other,
}

struct LaidOutLine {
    byte_range: Range<usize>,
    y_top: Pixels,
    height: Pixels,
    wrapped: WrappedLine,
    line_num_shaped: ShapedLine,
}

struct LayoutCache {
    revision: u64,
    wrap_width_px: i32,
    font_size_px: i32,
    theme_key: u32,
    line_height: Pixels,
    gutter_width: Pixels,
    pad_left: Pixels,
    pad_top: Pixels,
    total_height: Pixels,
    lines: Vec<LaidOutLine>,
}

const MAX_UNDO_HISTORY: usize = 200;

pub struct SourceEditor {
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    content: String,
    uses_crlf: bool,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    preferred_x: Option<Pixels>,
    is_selecting: bool,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
    last_edit_kind: EditKind,
    revision: u64,
    theme: Theme,
    theme_key: u32,
    zoom: f32,
    layout_cache: Option<Rc<LayoutCache>>,
    last_canvas_bounds: Option<Bounds<Pixels>>,
    pending_scroll_to_cursor: bool,
    search_matches: Vec<Range<usize>>,
    active_search_match: Option<usize>,
}

impl EventEmitter<EditorEvent> for SourceEditor {}

impl Focusable for SourceEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl SourceEditor {
    pub fn new(scroll_handle: ScrollHandle, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            scroll_handle,
            content: String::new(),
            uses_crlf: false,
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            preferred_x: None,
            is_selecting: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_edit_kind: EditKind::None,
            revision: 0,
            theme: Theme::dark(),
            theme_key: 0,
            zoom: 1.0,
            layout_cache: None,
            last_canvas_bounds: None,
            pending_scroll_to_cursor: false,
            search_matches: Vec::new(),
            active_search_match: None,
        }
    }

    pub fn set_search_highlights(
        &mut self,
        matches: Vec<Range<usize>>,
        active: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.search_matches = matches;
        self.active_search_match = active;
        cx.notify();
    }

    pub fn has_selection(&self) -> bool {
        !self.selected_range.is_empty()
    }

    pub fn selected_text(&self) -> Option<String> {
        if self.selected_range.is_empty() {
            None
        } else {
            let start = clamp_char_boundary(&self.content, self.selected_range.start);
            let end = clamp_char_boundary(&self.content, self.selected_range.end).max(start);
            Some(self.content[start..end].to_string())
        }
    }

    pub fn select_range(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let start = clamp_char_boundary(&self.content, range.start);
        let end = clamp_char_boundary(&self.content, range.end).max(start);
        self.selected_range = start..end;
        self.selection_reversed = false;
        self.preferred_x = None;
        self.pending_scroll_to_cursor = true;
        cx.notify();
    }

    pub fn replace_range_with_undo(
        &mut self,
        range: Range<usize>,
        replacement: &str,
        cx: &mut Context<Self>,
    ) {
        let normalized = normalize_newlines(replacement);
        let start = clamp_char_boundary(&self.content, range.start);
        let end = clamp_char_boundary(&self.content, range.end).max(start);
        let new_end = start + normalized.len();
        self.apply_edit(start..end, &normalized, start..new_end, EditKind::Other, cx);
    }

    pub fn replace_all_with_undo(&mut self, new_content: String, cx: &mut Context<Self>) {
        let normalized = normalize_newlines(&new_content);
        if normalized == self.content {
            return;
        }
        self.push_undo_snapshot(EditKind::Other);
        self.content = normalized;
        let cur = clamp_char_boundary(&self.content, self.cursor_offset());
        self.selected_range = cur..cur;
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        self.revision = self.revision.wrapping_add(1);
        self.pending_scroll_to_cursor = true;
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    pub fn copy_selection(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn cut_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "", start..start, EditKind::Other, cx);
        }
    }

    pub fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let normalized = normalize_newlines(&text);
            let start = self.selected_range.start;
            let end_pos = start + normalized.len();
            self.apply_edit(
                self.selected_range.clone(),
                &normalized,
                end_pos..end_pos,
                EditKind::Other,
                cx,
            );
        }
    }

    pub fn select_all_content(&mut self, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        self.preferred_x = None;
        cx.notify();
    }

    pub fn select_word_at_cursor(&mut self, cx: &mut Context<Self>) {
        let range = word_range_at(&self.content, self.cursor_offset());
        self.select_range(range, cx);
    }

    pub fn select_line_at_cursor(&mut self, cx: &mut Context<Self>) {
        let offset = self.cursor_offset();
        let start = line_start_offset(&self.content, offset);
        let mut end = line_end_offset(&self.content, offset);
        if end < self.content.len() && self.content.as_bytes()[end] == b'\n' {
            end += 1;
        }
        self.select_range(start..end, cx);
    }

    pub fn set_appearance(&mut self, theme: Theme, theme_key: u32, zoom: f32) {
        self.theme = theme;
        self.theme_key = theme_key;
        self.zoom = zoom;
    }

    pub fn set_text(&mut self, raw: &str, cx: &mut Context<Self>) {
        self.uses_crlf = raw.contains("\r\n");
        self.content = normalize_newlines(raw);
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_edit_kind = EditKind::None;
        self.revision = self.revision.wrapping_add(1);
        self.layout_cache = None;
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn text_for_save(&self) -> String {
        if self.uses_crlf {
            self.content.replace('\n', "\r\n")
        } else {
            self.content.clone()
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns 1-based (line, column) of the current cursor.
    pub fn cursor_line_col(&self) -> (usize, usize) {
        let offset = self.cursor_offset().min(self.content.len());
        let prefix = &self.content[..offset];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col = self.content[line_start..offset].chars().count() + 1;
        (line, col)
    }

    pub fn jump_to_offset(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = clamp_char_boundary(&self.content, offset);
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        self.preferred_x = None;
        self.pending_scroll_to_cursor = true;
        cx.notify();
    }

    pub fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    pub fn trigger_undo(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.undo_stack.pop() {
            self.redo_stack.push(UndoEntry {
                content: self.content.clone(),
                selected_range: self.selected_range.clone(),
                selection_reversed: self.selection_reversed,
            });
            self.content = entry.content;
            self.selected_range = entry.selected_range;
            self.selection_reversed = entry.selection_reversed;
            self.marked_range = None;
            self.preferred_x = None;
            self.last_edit_kind = EditKind::None;
            self.revision = self.revision.wrapping_add(1);
            self.pending_scroll_to_cursor = true;
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    pub fn trigger_redo(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.redo_stack.pop() {
            self.undo_stack.push(UndoEntry {
                content: self.content.clone(),
                selected_range: self.selected_range.clone(),
                selection_reversed: self.selection_reversed,
            });
            self.content = entry.content;
            self.selected_range = entry.selected_range;
            self.selection_reversed = entry.selection_reversed;
            self.marked_range = None;
            self.preferred_x = None;
            self.last_edit_kind = EditKind::None;
            self.revision = self.revision.wrapping_add(1);
            self.pending_scroll_to_cursor = true;
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    fn push_undo_snapshot(&mut self, kind: EditKind) {
        let should_coalesce = matches!(kind, EditKind::InsertChar | EditKind::DeleteChar)
            && self.last_edit_kind == kind
            && !self.undo_stack.is_empty();

        if !should_coalesce {
            self.undo_stack.push(UndoEntry {
                content: self.content.clone(),
                selected_range: self.selected_range.clone(),
                selection_reversed: self.selection_reversed,
            });
            if self.undo_stack.len() > MAX_UNDO_HISTORY {
                self.undo_stack.remove(0);
            }
        }
        self.redo_stack.clear();
        self.last_edit_kind = kind;
    }

    fn apply_edit(
        &mut self,
        range: Range<usize>,
        replacement: &str,
        new_selection: Range<usize>,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        self.push_undo_snapshot(kind);
        let start = clamp_char_boundary(&self.content, range.start);
        let end = clamp_char_boundary(&self.content, range.end).max(start);
        self.content.replace_range(start..end, replacement);

        let sel_start = clamp_char_boundary(&self.content, new_selection.start);
        let sel_end = clamp_char_boundary(&self.content, new_selection.end).max(sel_start);
        self.selected_range = sel_start..sel_end;
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        self.revision = self.revision.wrapping_add(1);
        self.pending_scroll_to_cursor = true;
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    pub fn apply_format(&mut self, action: FormatAction, cx: &mut Context<Self>) {
        let (new_content, new_sel) = compute_format_edit(&self.content, self.selected_range.clone(), &action);
        if new_content != self.content || new_sel != self.selected_range {
            self.push_undo_snapshot(EditKind::Other);
            self.content = new_content;
            self.selected_range = new_sel;
            self.selection_reversed = false;
            self.marked_range = None;
            self.preferred_x = None;
            self.revision = self.revision.wrapping_add(1);
            self.pending_scroll_to_cursor = true;
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    fn move_to(&mut self, offset: usize, keep_preferred_x: bool, cx: &mut Context<Self>) {
        let clamped = clamp_char_boundary(&self.content, offset);
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        if !keep_preferred_x {
            self.preferred_x = None;
        }
        self.last_edit_kind = EditKind::None;
        self.pending_scroll_to_cursor = true;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, keep_preferred_x: bool, cx: &mut Context<Self>) {
        let clamped = clamp_char_boundary(&self.content, offset);
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        if !keep_preferred_x {
            self.preferred_x = None;
        }
        self.last_edit_kind = EditKind::None;
        self.pending_scroll_to_cursor = true;
        cx.notify();
    }

    // --- Keyboard actions ---

    fn backspace(&mut self, _: &Backspace, _window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            if cursor == 0 {
                return;
            }
            let prev = prev_char_boundary(&self.content, cursor);
            self.apply_edit(prev..cursor, "", prev..prev, EditKind::DeleteChar, cx);
        } else {
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "", start..start, EditKind::Other, cx);
        }
    }

    fn delete(&mut self, _: &Delete, _window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            if cursor >= self.content.len() {
                return;
            }
            let next = next_char_boundary(&self.content, cursor);
            self.apply_edit(cursor..next, "", cursor..cursor, EditKind::DeleteChar, cx);
        } else {
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "", start..start, EditKind::Other, cx);
        }
    }

    fn delete_word_left(&mut self, _: &DeleteWordLeft, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "", start..start, EditKind::Other, cx);
            return;
        }
        let cursor = self.cursor_offset();
        let target = prev_word_boundary(&self.content, cursor);
        if target < cursor {
            self.apply_edit(target..cursor, "", target..target, EditKind::Other, cx);
        }
    }

    fn delete_word_right(&mut self, _: &DeleteWordRight, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "", start..start, EditKind::Other, cx);
            return;
        }
        let cursor = self.cursor_offset();
        let target = next_word_boundary(&self.content, cursor);
        if target > cursor {
            self.apply_edit(cursor..target, "", cursor..cursor, EditKind::Other, cx);
        }
    }

    fn enter(&mut self, _: &Enter, _window: &mut Window, cx: &mut Context<Self>) {
        let start = self.selected_range.start;
        let line_start = line_start_offset(&self.content, start);
        let leading_ws: String = self.content[line_start..start]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let insert = format!("\n{leading_ws}");
        let new_pos = start + insert.len();
        self.apply_edit(self.selected_range.clone(), &insert, new_pos..new_pos, EditKind::Other, cx);
    }

    fn indent(&mut self, _: &Indent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty()
            || !self.content[self.selected_range.clone()].contains('\n')
        {
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "  ", (start + 2)..(start + 2), EditKind::Other, cx);
        } else {
            let (new_content, new_sel) = indent_lines(&self.content, self.selected_range.clone(), true);
            self.push_undo_snapshot(EditKind::Other);
            self.content = new_content;
            self.selected_range = new_sel;
            self.selection_reversed = false;
            self.revision = self.revision.wrapping_add(1);
            self.pending_scroll_to_cursor = true;
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    fn outdent(&mut self, _: &Outdent, _window: &mut Window, cx: &mut Context<Self>) {
        let (new_content, new_sel) = indent_lines(&self.content, self.selected_range.clone(), false);
        if new_content != self.content {
            self.push_undo_snapshot(EditKind::Other);
            self.content = new_content;
            self.selected_range = new_sel;
            self.selection_reversed = false;
            self.revision = self.revision.wrapping_add(1);
            self.pending_scroll_to_cursor = true;
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = prev_char_boundary(&self.content, self.cursor_offset());
            self.move_to(next, false, cx);
        } else {
            self.move_to(self.selected_range.start, false, cx);
        }
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = next_char_boundary(&self.content, self.cursor_offset());
            self.move_to(next, false, cx);
        } else {
            self.move_to(self.selected_range.end, false, cx);
        }
    }

    fn select_left(&mut self, _: &SelectLeft, _: &mut Window, cx: &mut Context<Self>) {
        let target = prev_char_boundary(&self.content, self.cursor_offset());
        self.select_to(target, false, cx);
    }

    fn select_right(&mut self, _: &SelectRight, _: &mut Window, cx: &mut Context<Self>) {
        let target = next_char_boundary(&self.content, self.cursor_offset());
        self.select_to(target, false, cx);
    }

    fn word_left(&mut self, _: &WordLeft, _: &mut Window, cx: &mut Context<Self>) {
        let target = prev_word_boundary(&self.content, self.cursor_offset());
        self.move_to(target, false, cx);
    }

    fn word_right(&mut self, _: &WordRight, _: &mut Window, cx: &mut Context<Self>) {
        let target = next_word_boundary(&self.content, self.cursor_offset());
        self.move_to(target, false, cx);
    }

    fn select_word_left(&mut self, _: &SelectWordLeft, _: &mut Window, cx: &mut Context<Self>) {
        let target = prev_word_boundary(&self.content, self.cursor_offset());
        self.select_to(target, false, cx);
    }

    fn select_word_right(&mut self, _: &SelectWordRight, _: &mut Window, cx: &mut Context<Self>) {
        let target = next_word_boundary(&self.content, self.cursor_offset());
        self.select_to(target, false, cx);
    }

    fn move_vertical(&mut self, delta_rows: isize, selecting: bool, cx: &mut Context<Self>) {
        let offset = self.cursor_offset();
        let target = self.offset_vertical_move(offset, delta_rows);
        if selecting {
            self.select_to(target, true, cx);
        } else {
            self.move_to(target, true, cx);
        }
    }

    fn offset_vertical_move(&mut self, offset: usize, delta_rows: isize) -> usize {
        if let Some(cache) = &self.layout_cache
            && let Some(pos) = position_for_offset_in_cache(cache, offset)
        {
            let target_x = *self.preferred_x.get_or_insert(pos.x);
            let target_y = (pos.y + cache.line_height * (delta_rows as f32) + cache.line_height * 0.5)
                .max(px(0.0));
            return offset_for_local_point_in_cache(cache, point(target_x, target_y));
        }

        // Fallback if layout cache isn't ready yet: move by logical line
        let line_start = line_start_offset(&self.content, offset);
        let col = self.content[line_start..offset].chars().count();
        if delta_rows < 0 {
            if line_start == 0 {
                return 0;
            }
            let prev_end = line_start - 1;
            let prev_start = line_start_offset(&self.content, prev_end);
            nth_char_offset(&self.content, prev_start, prev_end, col)
        } else {
            let cur_end = line_end_offset(&self.content, offset);
            if cur_end >= self.content.len() {
                return self.content.len();
            }
            let next_start = cur_end + 1;
            let next_end = line_end_offset(&self.content, next_start);
            nth_char_offset(&self.content, next_start, next_end, col)
        }
    }

    fn up(&mut self, _: &Up, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, false, cx);
    }

    fn down(&mut self, _: &Down, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, false, cx);
    }

    fn select_up(&mut self, _: &SelectUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(-1, true, cx);
    }

    fn select_down(&mut self, _: &SelectDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_vertical(1, true, cx);
    }

    fn page_rows(&self) -> isize {
        let viewport_h: f32 = self.scroll_handle.bounds().size.height.into();
        let line_h: f32 = self
            .layout_cache
            .as_ref()
            .map(|c| c.line_height.into())
            .unwrap_or(21.0);
        ((viewport_h / line_h.max(1.0)).floor() as isize - 2).max(5)
    }

    fn page_up(&mut self, _: &PageUp, _: &mut Window, cx: &mut Context<Self>) {
        let rows = self.page_rows();
        self.move_vertical(-rows, false, cx);
    }

    fn page_down(&mut self, _: &PageDown, _: &mut Window, cx: &mut Context<Self>) {
        let rows = self.page_rows();
        self.move_vertical(rows, false, cx);
    }

    fn select_page_up(&mut self, _: &SelectPageUp, _: &mut Window, cx: &mut Context<Self>) {
        let rows = self.page_rows();
        self.move_vertical(-rows, true, cx);
    }

    fn select_page_down(&mut self, _: &SelectPageDown, _: &mut Window, cx: &mut Context<Self>) {
        let rows = self.page_rows();
        self.move_vertical(rows, true, cx);
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        let target = line_start_offset(&self.content, self.cursor_offset());
        self.move_to(target, false, cx);
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        let target = line_end_offset(&self.content, self.cursor_offset());
        self.move_to(target, false, cx);
    }

    fn select_home(&mut self, _: &SelectHome, _: &mut Window, cx: &mut Context<Self>) {
        let target = line_start_offset(&self.content, self.cursor_offset());
        self.select_to(target, false, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, _: &mut Window, cx: &mut Context<Self>) {
        let target = line_end_offset(&self.content, self.cursor_offset());
        self.select_to(target, false, cx);
    }

    fn doc_start(&mut self, _: &DocStart, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, false, cx);
    }

    fn doc_end(&mut self, _: &DocEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), false, cx);
    }

    fn select_doc_start(&mut self, _: &SelectDocStart, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(0, false, cx);
    }

    fn select_doc_end(&mut self, _: &SelectDocEnd, _: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.content.len(), false, cx);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        self.preferred_x = None;
        cx.notify();
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            let start = self.selected_range.start;
            self.apply_edit(self.selected_range.clone(), "", start..start, EditKind::Other, cx);
        }
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let normalized = normalize_newlines(&text);
            let start = self.selected_range.start;
            let end_pos = start + normalized.len();
            self.apply_edit(
                self.selected_range.clone(),
                &normalized,
                end_pos..end_pos,
                EditKind::Other,
                cx,
            );
        }
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        self.trigger_undo(cx);
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        self.trigger_redo(cx);
    }

    // --- Mouse handling ---

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.is_selecting = true;
        let offset = self.index_for_mouse_position(event.position);

        if event.click_count >= 3 {
            let start = line_start_offset(&self.content, offset);
            let mut end = line_end_offset(&self.content, offset);
            if end < self.content.len() && self.content.as_bytes()[end] == b'\n' {
                end += 1;
            }
            self.selected_range = start..end;
            self.selection_reversed = false;
            self.preferred_x = None;
            cx.notify();
        } else if event.click_count == 2 {
            let range = word_range_at(&self.content, offset);
            self.selected_range = range;
            self.selection_reversed = false;
            self.preferred_x = None;
            cx.notify();
        } else if event.modifiers.shift {
            self.select_to(offset, false, cx);
        } else {
            self.move_to(offset, false, cx);
        }
    }

    fn on_right_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle);
        let offset = self.index_for_mouse_position(event.position);
        let inside_selection = !self.selected_range.is_empty()
            && offset >= self.selected_range.start
            && offset <= self.selected_range.end;
        if !inside_selection {
            self.move_to(offset, false, cx);
        }
        cx.emit(EditorEvent::ContextMenu {
            position: event.position,
        });
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            let offset = self.index_for_mouse_position(event.position);
            self.select_to(offset, false, cx);
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(cache)) = (self.last_canvas_bounds.as_ref(), self.layout_cache.as_ref()) else {
            return 0;
        };
        let local_x = (position.x - bounds.left() - cache.pad_left - cache.gutter_width).max(px(0.0));
        let local_y = (position.y - bounds.top() - cache.pad_top).max(px(0.0));
        offset_for_local_point_in_cache(cache, point(local_x, local_y))
    }

    // --- UTF-16 helpers for IME / EntityInputHandler ---

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn ensure_layout(&mut self, wrap_width: Pixels, window: &mut Window) {
        let font_size = px(13.5 * self.zoom);
        let line_height = px(21.5 * self.zoom);
        let gutter_width = px(56.0 * self.zoom);
        let pad_left = px(16.0);
        let pad_top = px(18.0);

        let wrap_px_f: f32 = wrap_width.into();
        let wrap_px_key = wrap_px_f.round() as i32;
        let font_px_f: f32 = font_size.into();
        let font_px_key = (font_px_f * 10.0).round() as i32;

        if let Some(cache) = &self.layout_cache
            && cache.revision == self.revision
            && cache.wrap_width_px == wrap_px_key
            && cache.font_size_px == font_px_key
            && cache.theme_key == self.theme_key
        {
            return;
        }

        let effective_wrap = px(wrap_px_f.max(120.0));
        let theme = self.theme;
        let mut lines = Vec::new();
        let mut y_cursor = px(0.0);
        let mut in_code_fence = false;
        let mut in_math_block = false;
        let mut line_start = 0usize;
        let mut line_number = 1usize;

        let num_font = mono_font(FontWeight::NORMAL, FontStyle::Normal);
        let bytes = self.content.as_bytes();

        loop {
            let line_end = bytes[line_start..]
                .iter()
                .position(|&b| b == b'\n')
                .map(|rel| line_start + rel)
                .unwrap_or(self.content.len());
            let line_str = &self.content[line_start..line_end];

            let trimmed = line_str.trim_start();
            let is_fence_toggle = trimmed.starts_with("```") || trimmed.starts_with("~~~");
            let is_math_delim = trimmed == "$$" || (trimmed.starts_with("$$") && trimmed.len() == 2);

            let runs = build_source_line_runs(line_str, in_code_fence, in_math_block, theme);

            if is_fence_toggle {
                in_code_fence = !in_code_fence;
            } else if !in_code_fence && is_math_delim {
                in_math_block = !in_math_block;
            }

            let wrapped = window
                .text_system()
                .shape_text(
                    SharedString::from(line_str.to_string()),
                    font_size,
                    &runs,
                    Some(effective_wrap),
                    None,
                )
                .ok()
                .and_then(|mut v| v.pop())
                .unwrap_or_default();

            let row_count = wrapped.wrap_boundaries().len() + 1;
            let height = line_height * (row_count as f32);

            let num_text = SharedString::from(format!("{line_number}"));
            let num_run = TextRun {
                len: num_text.len(),
                font: num_font.clone(),
                color: theme.text_muted.opacity(0.55),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line_num_shaped =
                window
                    .text_system()
                    .shape_line(num_text, font_size * 0.88, &[num_run], None);

            lines.push(LaidOutLine {
                byte_range: line_start..line_end,
                y_top: y_cursor,
                height,
                wrapped,
                line_num_shaped,
            });

            y_cursor += height;
            line_number += 1;

            if line_end >= self.content.len() {
                break;
            }
            line_start = line_end + 1;
        }

        let total_height = pad_top + y_cursor + px(80.0);

        self.layout_cache = Some(Rc::new(LayoutCache {
            revision: self.revision,
            wrap_width_px: wrap_px_key,
            font_size_px: font_px_key,
            theme_key: self.theme_key,
            line_height,
            gutter_width,
            pad_left,
            pad_top,
            total_height,
            lines,
        }));
    }

    fn scroll_cursor_into_view(&mut self) {
        let Some(cache) = &self.layout_cache else {
            return;
        };
        let Some(pos) = position_for_offset_in_cache(cache, self.cursor_offset()) else {
            return;
        };

        let viewport_h: f32 = self.scroll_handle.bounds().size.height.into();
        if viewport_h <= 1.0 {
            return;
        }
        let line_h: f32 = cache.line_height.into();
        let pad_top: f32 = cache.pad_top.into();
        let caret_top = pad_top + f32::from(pos.y);
        let caret_bottom = caret_top + line_h;

        let current_offset = self.scroll_handle.offset();
        let scroll_top = -f32::from(current_offset.y);
        let scroll_bottom = scroll_top + viewport_h;
        let margin = (line_h * 1.5).min(viewport_h * 0.25);

        let new_scroll_top = if caret_top < scroll_top + margin {
            (caret_top - margin).max(0.0)
        } else if caret_bottom > scroll_bottom - margin {
            (caret_bottom + margin - viewport_h).max(0.0)
        } else {
            return;
        };

        let max_y: f32 = self.scroll_handle.max_offset().height.into();
        let clamped_top = if max_y > 0.0 {
            new_scroll_top.min(max_y)
        } else {
            new_scroll_top
        };
        self.scroll_handle
            .set_offset(point(current_offset.x, px(-clamped_top)));
    }
}

impl EntityInputHandler for SourceEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.marked_range = None;
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        let normalized = normalize_newlines(new_text);
        let new_pos = range.start + normalized.len();
        let kind = if normalized.chars().count() == 1 && !normalized.contains('\n') && range.is_empty() {
            EditKind::InsertChar
        } else {
            EditKind::Other
        };
        self.apply_edit(range, &normalized, new_pos..new_pos, kind, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        let normalized = normalize_newlines(new_text);
        self.push_undo_snapshot(EditKind::Other);
        self.content.replace_range(range.clone(), &normalized);

        if !normalized.is_empty() {
            self.marked_range = Some(range.start..range.start + normalized.len());
        } else {
            self.marked_range = None;
        }

        self.selected_range = new_selected_range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .map(|r| {
                let s = clamp_char_boundary(&self.content, range.start + r.start);
                let e = clamp_char_boundary(&self.content, range.start + r.end).max(s);
                s..e
            })
            .unwrap_or_else(|| {
                let p = range.start + normalized.len();
                p..p
            });
        self.selection_reversed = false;
        self.revision = self.revision.wrapping_add(1);
        self.pending_scroll_to_cursor = true;
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let cache = self.layout_cache.as_ref()?;
        let range = self.range_from_utf16(&range_utf16);
        let p_start = position_for_offset_in_cache(cache, range.start)?;
        let p_end = position_for_offset_in_cache(cache, range.end)?;
        let text_left = bounds.left() + cache.pad_left + cache.gutter_width;
        let text_top = bounds.top() + cache.pad_top;
        Some(Bounds::from_corners(
            point(text_left + p_start.x, text_top + p_start.y),
            point(text_left + p_end.x, text_top + p_end.y + cache.line_height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        pt: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let utf8 = self.index_for_mouse_position(pt);
        Some(self.offset_to_utf16(utf8))
    }
}

struct EditorCanvasElement {
    editor: Entity<SourceEditor>,
}

struct EditorPrepaintState {
    active_line_quad: Option<PaintQuad>,
    selection_quads: Vec<PaintQuad>,
    cursor_quad: Option<PaintQuad>,
}

impl IntoElement for EditorCanvasElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for EditorCanvasElement {
    type RequestLayoutState = ();
    type PrepaintState = EditorPrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        let editor = self.editor.clone();

        let layout_id = window.request_measured_layout(style, move |known, avail, window, cx| {
            let width = known
                .width
                .or(match avail.width {
                    AvailableSpace::Definite(w) => Some(w),
                    _ => None,
                })
                .unwrap_or(px(800.0));

            let height = editor.update(cx, |ed, _cx| {
                let gutter_and_pad = px(56.0 * ed.zoom) + px(40.0);
                let wrap_width = (width - gutter_and_pad).max(px(160.0));
                ed.ensure_layout(wrap_width, window);
                ed.layout_cache
                    .as_ref()
                    .map(|c| c.total_height)
                    .unwrap_or(px(400.0))
            });

            let min_height = match avail.height {
                AvailableSpace::Definite(h) => h,
                _ => px(320.0),
            };
            size(width, height.max(min_height))
        });

        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.editor.update(cx, |ed, _cx| {
            let gutter_and_pad = px(56.0 * ed.zoom) + px(40.0);
            let wrap_width = (bounds.size.width - gutter_and_pad).max(px(160.0));
            ed.ensure_layout(wrap_width, window);
            ed.last_canvas_bounds = Some(bounds);
            if ed.pending_scroll_to_cursor {
                ed.pending_scroll_to_cursor = false;
                ed.scroll_cursor_into_view();
            }
        });

        let ed = self.editor.read(cx);
        let Some(cache) = &ed.layout_cache else {
            return EditorPrepaintState {
                active_line_quad: None,
                selection_quads: Vec::new(),
                cursor_quad: None,
            };
        };

        let text_left = bounds.left() + cache.pad_left + cache.gutter_width;
        let text_top = bounds.top() + cache.pad_top;
        let line_height = cache.line_height;
        let cursor_offset = ed.cursor_offset();
        let sel = ed.selected_range.clone();
        let theme = ed.theme;

        let active_line_quad = find_line_for_offset(cache, cursor_offset).map(|line| {
            fill(
                Bounds::new(
                    point(bounds.left(), text_top + line.y_top),
                    size(bounds.size.width, line.height),
                ),
                theme.active_line_bg,
            )
        });

        let mut selection_quads = Vec::new();
        let text_right = (bounds.right() - px(16.0)).max(text_left + px(40.0));
        // Search match highlights (painted under selection)
        for (idx, m) in ed.search_matches.iter().enumerate() {
            let color = if ed.active_search_match == Some(idx) {
                theme.search_active_bg
            } else {
                theme.search_match_bg
            };
            push_range_quads(
                cache,
                m.clone(),
                text_left,
                text_right,
                text_top,
                line_height,
                color,
                &mut selection_quads,
            );
        }
        if !sel.is_empty() {
            push_range_quads(
                cache,
                sel,
                text_left,
                text_right,
                text_top,
                line_height,
                theme.selection_bg,
                &mut selection_quads,
            );
        }

        let cursor_quad = position_for_offset_in_cache(cache, cursor_offset).map(|pos| {
            fill(
                Bounds::new(
                    point(text_left + pos.x, text_top + pos.y + px(1.0)),
                    size(px(2.0), (line_height - px(2.0)).max(px(8.0))),
                ),
                theme.cursor,
            )
        });

        EditorPrepaintState {
            active_line_quad,
            selection_quads,
            cursor_quad,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.editor.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );

        if let Some(quad) = prepaint.active_line_quad.take() {
            window.paint_quad(quad);
        }

        for quad in prepaint.selection_quads.drain(..) {
            window.paint_quad(quad);
        }

        let (cache, viewport_bounds) = {
            let ed = self.editor.read(cx);
            (ed.layout_cache.clone(), ed.scroll_handle.bounds())
        };
        if let Some(cache) = cache {
            let text_left = bounds.left() + cache.pad_left + cache.gutter_width;
            let text_top = bounds.top() + cache.pad_top;
            let gutter_right = text_left - px(14.0);
            let line_height = cache.line_height;
            let vis_top = viewport_bounds.top() - line_height * 2.0;
            let vis_bottom = viewport_bounds.bottom() + line_height * 2.0;
            let cull = f32::from(viewport_bounds.size.height) > 1.0;

            for line in &cache.lines {
                let y = text_top + line.y_top;
                if cull && (y + line.height < vis_top || y > vis_bottom) {
                    continue;
                }

                let num_x = (gutter_right - line.line_num_shaped.width).max(bounds.left() + px(4.0));
                let _ = line
                    .line_num_shaped
                    .paint(point(num_x, y), line_height, window, cx);

                let _ = line
                    .wrapped
                    .paint(point(text_left, y), line_height, gpui::TextAlign::Left, None, window, cx);
            }
        }

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor_quad.take()
        {
            window.paint_quad(cursor);
        }
    }
}

impl Render for SourceEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        div()
            .id("source-editor-scroll")
            .key_context("SourceEditor")
            .track_focus(&self.focus_handle)
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .bg(theme.code_bg)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::indent))
            .on_action(cx.listener(Self::outdent))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::doc_start))
            .on_action(cx.listener(Self::doc_end))
            .on_action(cx.listener(Self::select_doc_start))
            .on_action(cx.listener(Self::select_doc_end))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::select_page_up))
            .on_action(cx.listener(Self::select_page_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(|this, _: &FormatBold, _, cx| {
                this.apply_format(FormatAction::Bold, cx);
            }))
            .on_action(cx.listener(|this, _: &FormatItalic, _, cx| {
                this.apply_format(FormatAction::Italic, cx);
            }))
            .on_action(cx.listener(|this, _: &FormatInlineCode, _, cx| {
                this.apply_format(FormatAction::InlineCode, cx);
            }))
            .on_action(cx.listener(|this, _: &FormatLink, _, cx| {
                this.apply_format(FormatAction::Link, cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(EditorCanvasElement {
                editor: cx.entity(),
            })
    }
}

// --- Layout geometry helpers ---

#[allow(clippy::too_many_arguments)]
fn push_range_quads(
    cache: &LayoutCache,
    range: Range<usize>,
    text_left: Pixels,
    text_right: Pixels,
    text_top: Pixels,
    line_height: Pixels,
    color: gpui::Hsla,
    out: &mut Vec<PaintQuad>,
) {
    if range.is_empty() {
        return;
    }
    let start_idx = cache
        .lines
        .partition_point(|line| line.byte_range.end < range.start);
    for line in &cache.lines[start_idx..] {
        if line.byte_range.start > range.end {
            break;
        }
        let local_start = range.start.saturating_sub(line.byte_range.start);
        let line_len = line.byte_range.end - line.byte_range.start;
        let local_end = range.end.saturating_sub(line.byte_range.start).min(line_len);
        let includes_newline = range.end > line.byte_range.end;

        let p_start = line
            .wrapped
            .position_for_index(local_start, line_height)
            .unwrap_or(point(px(0.0), px(0.0)));
        let p_end = line
            .wrapped
            .position_for_index(local_end, line_height)
            .unwrap_or(point(px(0.0), px(0.0)));

        let start_row = (f32::from(p_start.y) / f32::from(line_height)).round() as usize;
        let end_row = (f32::from(p_end.y) / f32::from(line_height)).round() as usize;

        if start_row == end_row {
            let x0 = text_left + p_start.x;
            let mut x1 = text_left + p_end.x;
            if includes_newline {
                x1 = (x1 + px(8.0)).min(text_right);
            }
            if x1 > x0 {
                out.push(fill(
                    Bounds::from_corners(
                        point(x0, text_top + line.y_top + p_start.y),
                        point(x1, text_top + line.y_top + p_start.y + line_height),
                    ),
                    color,
                ));
            }
        } else {
            for row in start_row..=end_row {
                let row_y = text_top + line.y_top + line_height * (row as f32);
                let x0 = if row == start_row {
                    text_left + p_start.x
                } else {
                    text_left
                };
                let x1 = if row == end_row {
                    let base = text_left + p_end.x;
                    if includes_newline {
                        (base + px(8.0)).min(text_right)
                    } else {
                        base
                    }
                } else {
                    text_right
                };
                if x1 > x0 {
                    out.push(fill(
                        Bounds::from_corners(point(x0, row_y), point(x1, row_y + line_height)),
                        color,
                    ));
                }
            }
        }
    }
}

fn find_line_for_offset(cache: &LayoutCache, offset: usize) -> Option<&LaidOutLine> {
    let idx = cache
        .lines
        .partition_point(|line| line.byte_range.end < offset);
    cache.lines.get(idx).or_else(|| cache.lines.last())
}

fn position_for_offset_in_cache(cache: &LayoutCache, offset: usize) -> Option<Point<Pixels>> {
    let line = find_line_for_offset(cache, offset)?;
    let local = offset
        .saturating_sub(line.byte_range.start)
        .min(line.byte_range.end - line.byte_range.start);
    let rel = line
        .wrapped
        .position_for_index(local, cache.line_height)
        .unwrap_or(point(px(0.0), px(0.0)));
    Some(point(rel.x, line.y_top + rel.y))
}

fn offset_for_local_point_in_cache(cache: &LayoutCache, pt: Point<Pixels>) -> usize {
    if cache.lines.is_empty() {
        return 0;
    }
    let line = cache
        .lines
        .iter()
        .find(|l| pt.y < l.y_top + l.height)
        .unwrap_or_else(|| cache.lines.last().unwrap());
    let rel_y = (pt.y - line.y_top).max(px(0.0));
    let local = match line
        .wrapped
        .closest_index_for_position(point(pt.x.max(px(0.0)), rel_y), cache.line_height)
    {
        Ok(ix) | Err(ix) => ix,
    };
    (line.byte_range.start + local).min(line.byte_range.end)
}

// --- Pure text & syntax highlighting helpers ---

fn mono_font(weight: FontWeight, style: FontStyle) -> Font {
    Font {
        family: MONO_FONT.into(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight,
        style,
    }
}

fn build_source_line_runs(
    line: &str,
    in_code_fence: bool,
    in_math_block: bool,
    theme: Theme,
) -> Vec<TextRun> {
    if line.is_empty() {
        return vec![TextRun {
            len: 0,
            font: mono_font(FontWeight::NORMAL, FontStyle::Normal),
            color: theme.text,
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
    }

    let make_run = |len: usize, color: gpui::Hsla, weight: FontWeight, style: FontStyle| TextRun {
        len,
        font: mono_font(weight, style),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };

    let trimmed = line.trim_start();

    if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
        return vec![make_run(
            line.len(),
            theme.inline_code_text,
            FontWeight::SEMIBOLD,
            FontStyle::Normal,
        )];
    }
    if in_code_fence {
        return vec![make_run(
            line.len(),
            theme.inline_code_text.opacity(0.9),
            FontWeight::NORMAL,
            FontStyle::Normal,
        )];
    }

    if trimmed == "$$" || in_math_block {
        return vec![make_run(
            line.len(),
            theme.math_text,
            FontWeight::NORMAL,
            FontStyle::Normal,
        )];
    }

    // Headings
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
        let leading_ws = line.len() - trimmed.len();
        let marker_len = leading_ws + hashes + 1;
        let mut runs = vec![make_run(
            marker_len,
            theme.accent,
            FontWeight::BOLD,
            FontStyle::Normal,
        )];
        if line.len() > marker_len {
            runs.push(make_run(
                line.len() - marker_len,
                theme.heading,
                FontWeight::BOLD,
                FontStyle::Normal,
            ));
        }
        return runs;
    }

    // Horizontal rule
    if trimmed == "---" || trimmed == "***" || trimmed == "___" {
        return vec![make_run(
            line.len(),
            theme.syntax_marker,
            FontWeight::NORMAL,
            FontStyle::Normal,
        )];
    }

    // Blockquote
    if trimmed.starts_with('>') {
        let leading_ws = line.len() - trimmed.len();
        let marker_end = (leading_ws + 1 + usize::from(trimmed.as_bytes().get(1) == Some(&b' ')))
            .min(line.len());
        let mut runs = vec![make_run(
            marker_end,
            theme.accent,
            FontWeight::BOLD,
            FontStyle::Normal,
        )];
        if line.len() > marker_end {
            runs.push(make_run(
                line.len() - marker_end,
                theme.text_muted,
                FontWeight::NORMAL,
                FontStyle::Italic,
            ));
        }
        return runs;
    }

    // Inline scan for `code`, $math$, **bold**, *italic*, [links](url), and list/table markers
    let mut runs = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |runs: &mut Vec<TextRun>, from: usize, to: usize| {
        if to > from {
            runs.push(make_run(
                to - from,
                theme.text,
                FontWeight::NORMAL,
                FontStyle::Normal,
            ));
        }
    };

    // Highlight leading list marker or table pipe
    let ws = line.len() - trimmed.len();
    if trimmed.starts_with("- [ ] ") || trimmed.starts_with("- [x] ") || trimmed.starts_with("- [X] ") {
        let end = ws + 6;
        runs.push(make_run(end, theme.accent, FontWeight::SEMIBOLD, FontStyle::Normal));
        i = end;
        plain_start = end;
    } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        let end = ws + 2;
        runs.push(make_run(end, theme.accent, FontWeight::BOLD, FontStyle::Normal));
        i = end;
        plain_start = end;
    } else {
        let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 && trimmed[digits..].starts_with(". ") {
            let end = ws + digits + 2;
            runs.push(make_run(end, theme.accent, FontWeight::SEMIBOLD, FontStyle::Normal));
            i = end;
            plain_start = end;
        }
    }

    while i < bytes.len() {
        match bytes[i] {
            b'`' => {
                if let Some(rel_end) = line[i + 1..].find('`') {
                    let end = i + 1 + rel_end + 1;
                    flush_plain(&mut runs, plain_start, i);
                    runs.push(make_run(
                        end - i,
                        theme.inline_code_text,
                        FontWeight::NORMAL,
                        FontStyle::Normal,
                    ));
                    i = end;
                    plain_start = end;
                    continue;
                }
            }
            b'$' => {
                let delim_len = if bytes.get(i + 1) == Some(&b'$') { 2 } else { 1 };
                let delim = if delim_len == 2 { "$$" } else { "$" };
                if let Some(rel_end) = line[i + delim_len..].find(delim)
                    && rel_end > 0
                {
                    let end = i + delim_len + rel_end + delim_len;
                    flush_plain(&mut runs, plain_start, i);
                    runs.push(make_run(
                        end - i,
                        theme.math_text,
                        FontWeight::NORMAL,
                        FontStyle::Normal,
                    ));
                    i = end;
                    plain_start = end;
                    continue;
                }
            }
            b'*' if bytes.get(i + 1) == Some(&b'*') => {
                if let Some(rel_end) = line[i + 2..].find("**")
                    && rel_end > 0
                {
                    let end = i + 2 + rel_end + 2;
                    flush_plain(&mut runs, plain_start, i);
                    runs.push(make_run(
                        end - i,
                        theme.heading,
                        FontWeight::BOLD,
                        FontStyle::Normal,
                    ));
                    i = end;
                    plain_start = end;
                    continue;
                }
            }
            b'[' => {
                if let Some(close_bracket) = line[i + 1..].find("](") {
                    let url_start = i + 1 + close_bracket + 2;
                    if let Some(close_paren) = line[url_start..].find(')') {
                        let link_end = url_start + close_paren + 1;
                        flush_plain(&mut runs, plain_start, i);
                        runs.push(make_run(
                            url_start - i - 1,
                            theme.link,
                            FontWeight::NORMAL,
                            FontStyle::Normal,
                        ));
                        runs.push(make_run(
                            link_end - (url_start - 1),
                            theme.syntax_marker,
                            FontWeight::NORMAL,
                            FontStyle::Normal,
                        ));
                        i = link_end;
                        plain_start = link_end;
                        continue;
                    }
                }
            }
            b'|' => {
                flush_plain(&mut runs, plain_start, i);
                runs.push(make_run(
                    1,
                    theme.syntax_marker,
                    FontWeight::NORMAL,
                    FontStyle::Normal,
                ));
                i += 1;
                plain_start = i;
                continue;
            }
            _ => {}
        }
        i = next_char_boundary(line, i);
    }

    flush_plain(&mut runs, plain_start, bytes.len());
    runs
}

pub fn normalize_newlines(s: &str) -> String {
    if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s.to_string()
    }
}

fn clamp_char_boundary(s: &str, mut offset: usize) -> usize {
    offset = offset.min(s.len());
    while offset > 0 && !s.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn prev_char_boundary(s: &str, offset: usize) -> usize {
    let offset = clamp_char_boundary(s, offset);
    if offset == 0 {
        return 0;
    }
    s[..offset]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn next_char_boundary(s: &str, offset: usize) -> usize {
    let offset = clamp_char_boundary(s, offset);
    if offset >= s.len() {
        return s.len();
    }
    let ch = s[offset..].chars().next().unwrap();
    offset + ch.len_utf8()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn prev_word_boundary(s: &str, offset: usize) -> usize {
    let mut i = clamp_char_boundary(s, offset);
    if i == 0 {
        return 0;
    }
    // Skip non-word chars (except stop if crossing a newline after skipping something)
    while i > 0 {
        let p = prev_char_boundary(s, i);
        let ch = s[p..i].chars().next().unwrap();
        if is_word_char(ch) {
            break;
        }
        i = p;
        if ch == '\n' {
            return i;
        }
    }
    while i > 0 {
        let p = prev_char_boundary(s, i);
        let ch = s[p..i].chars().next().unwrap();
        if !is_word_char(ch) {
            break;
        }
        i = p;
    }
    i
}

fn next_word_boundary(s: &str, offset: usize) -> usize {
    let mut i = clamp_char_boundary(s, offset);
    let len = s.len();
    if i >= len {
        return len;
    }
    while i < len {
        let ch = s[i..].chars().next().unwrap();
        if is_word_char(ch) {
            break;
        }
        i += ch.len_utf8();
        if ch == '\n' {
            return i;
        }
    }
    while i < len {
        let ch = s[i..].chars().next().unwrap();
        if !is_word_char(ch) {
            break;
        }
        i += ch.len_utf8();
    }
    i
}

fn word_range_at(s: &str, offset: usize) -> Range<usize> {
    let offset = clamp_char_boundary(s, offset);
    if s.is_empty() {
        return 0..0;
    }
    let probe = if offset < s.len() {
        offset
    } else {
        prev_char_boundary(s, offset)
    };
    let ch = s[probe..].chars().next().unwrap();
    let target_word = is_word_char(ch);

    let mut start = probe;
    while start > 0 {
        let p = prev_char_boundary(s, start);
        let c = s[p..start].chars().next().unwrap();
        if c == '\n' || is_word_char(c) != target_word {
            break;
        }
        start = p;
    }

    let mut end = probe;
    while end < s.len() {
        let c = s[end..].chars().next().unwrap();
        if c == '\n' || is_word_char(c) != target_word {
            break;
        }
        end += c.len_utf8();
    }
    start..end
}

fn line_start_offset(s: &str, offset: usize) -> usize {
    let offset = clamp_char_boundary(s, offset);
    s[..offset].rfind('\n').map(|i| i + 1).unwrap_or(0)
}

fn line_end_offset(s: &str, offset: usize) -> usize {
    let offset = clamp_char_boundary(s, offset);
    s[offset..]
        .find('\n')
        .map(|rel| offset + rel)
        .unwrap_or(s.len())
}

fn nth_char_offset(s: &str, start: usize, end: usize, col: usize) -> usize {
    s[start..end]
        .char_indices()
        .nth(col)
        .map(|(rel, _)| start + rel)
        .unwrap_or(end)
}

fn indent_lines(content: &str, sel: Range<usize>, indent: bool) -> (String, Range<usize>) {
    let block_start = line_start_offset(content, sel.start);
    let effective_end = if sel.end > sel.start && content.as_bytes().get(sel.end - 1) == Some(&b'\n') {
        sel.end - 1
    } else {
        sel.end
    };
    let block_end = line_end_offset(content, effective_end);
    let slice = &content[block_start..block_end];

    let mut replaced = String::with_capacity(slice.len() + 16);
    for (idx, line) in slice.split('\n').enumerate() {
        if idx > 0 {
            replaced.push('\n');
        }
        if indent {
            replaced.push_str("  ");
            replaced.push_str(line);
        } else if let Some(rest) = line.strip_prefix("  ") {
            replaced.push_str(rest);
        } else if let Some(rest) = line.strip_prefix('\t') {
            replaced.push_str(rest);
        } else if let Some(rest) = line.strip_prefix(' ') {
            replaced.push_str(rest);
        } else {
            replaced.push_str(line);
        }
    }

    let mut out = String::with_capacity(content.len() + replaced.len());
    out.push_str(&content[..block_start]);
    out.push_str(&replaced);
    out.push_str(&content[block_end..]);
    (out, block_start..(block_start + replaced.len()))
}

// --- Smart Markdown formatting transformations ---

pub fn compute_format_edit(
    content: &str,
    sel: Range<usize>,
    action: &FormatAction,
) -> (String, Range<usize>) {
    match action {
        FormatAction::Bold => toggle_inline_wrap(content, sel, "**", "**", "bold text"),
        FormatAction::Italic => toggle_inline_wrap(content, sel, "*", "*", "italic text"),
        FormatAction::Strikethrough => toggle_inline_wrap(content, sel, "~~", "~~", "strikethrough"),
        FormatAction::InlineCode => toggle_inline_wrap(content, sel, "`", "`", "code"),
        FormatAction::InlineMath => toggle_inline_wrap(content, sel, "$", "$", "E = mc^2"),
        FormatAction::Link => {
            let selected = &content[sel.clone()];
            let (label, select_url) = if selected.is_empty() {
                ("link text", false)
            } else {
                (selected, true)
            };
            let url = "https://";
            let insert = format!("[{label}]({url})");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let new_sel = if select_url {
                let url_start = sel.start + 1 + label.len() + 2;
                url_start..(url_start + url.len())
            } else {
                (sel.start + 1)..(sel.start + 1 + label.len())
            };
            (out, new_sel)
        }
        FormatAction::Image => {
            let selected = &content[sel.clone()];
            let alt = if selected.is_empty() { "alt text" } else { selected };
            let path = "image.png";
            let insert = format!("![{alt}]({path})");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let path_start = sel.start + 2 + alt.len() + 2;
            (out, path_start..(path_start + path.len()))
        }
        FormatAction::Heading(level) => apply_heading_prefix(content, sel, *level),
        FormatAction::BulletList => toggle_line_prefix(content, sel, "- "),
        FormatAction::OrderedList => apply_ordered_list(content, sel),
        FormatAction::BlockQuote => toggle_line_prefix(content, sel, "> "),
        FormatAction::TaskList => toggle_line_prefix(content, sel, "- [ ] "),
        FormatAction::CodeBlock => {
            let selected = &content[sel.clone()];
            let body = if selected.is_empty() { "code here" } else { selected };
            let prefix = block_leading_newlines(content, sel.start);
            let suffix = block_trailing_newline(content, sel.end);
            let insert = format!("{prefix}```rust\n{body}\n```{suffix}");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let body_start = sel.start + prefix.len() + "```rust\n".len();
            (out, body_start..(body_start + body.len()))
        }
        FormatAction::DisplayMath => {
            let selected = &content[sel.clone()];
            let body = if selected.is_empty() {
                r"\sum_{i=1}^{n} x_i = \frac{n(n+1)}{2}"
            } else {
                selected
            };
            let prefix = block_leading_newlines(content, sel.start);
            let suffix = block_trailing_newline(content, sel.end);
            let insert = format!("{prefix}$$\n{body}\n$${suffix}");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let body_start = sel.start + prefix.len() + "$$\n".len();
            (out, body_start..(body_start + body.len()))
        }
        FormatAction::InsertLatex(snippet) => {
            let inside_math = is_cursor_inside_math(content, sel.start);
            let mut out = content.to_string();
            if inside_math {
                out.replace_range(sel.clone(), snippet);
                let end = sel.start + snippet.len();
                (out, end..end)
            } else if snippet.contains('\n') {
                let prefix = block_leading_newlines(content, sel.start);
                let suffix = block_trailing_newline(content, sel.end);
                let insert = format!("{prefix}$$\n{snippet}\n$${suffix}");
                out.replace_range(sel.clone(), &insert);
                let body_start = sel.start + prefix.len() + "$$\n".len();
                (out, body_start..(body_start + snippet.len()))
            } else {
                let insert = format!("${snippet}$");
                out.replace_range(sel.clone(), &insert);
                let body_start = sel.start + 1;
                (out, body_start..(body_start + snippet.len()))
            }
        }
        FormatAction::Table { cols, rows, align } => {
            let cols = (*cols).clamp(1, 8);
            let rows = (*rows).clamp(1, 12);
            let sep = match align {
                TableAlign::Left => ":---",
                TableAlign::Center => ":---:",
                TableAlign::Right => "---:",
            };
            let mut table = String::new();
            table.push('|');
            for c in 1..=cols {
                table.push_str(&format!(" Column {c} |"));
            }
            table.push('\n');
            table.push('|');
            for _ in 0..cols {
                table.push_str(&format!(" {sep} |"));
            }
            for r in 1..=rows {
                table.push('\n');
                table.push('|');
                for c in 1..=cols {
                    table.push_str(&format!(" R{r}C{c} |"));
                }
            }

            let prefix = block_leading_newlines(content, sel.start);
            let suffix = block_trailing_newline(content, sel.end);
            let insert = format!("{prefix}{table}{suffix}");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let first_header_start = sel.start + prefix.len() + 2;
            let first_header_end = first_header_start + "Column 1".len();
            (out, first_header_start..first_header_end)
        }
        FormatAction::Callout => {
            let selected = &content[sel.clone()];
            let body = if selected.is_empty() {
                "Key takeaway or helpful note here."
            } else {
                selected
            };
            let prefix = block_leading_newlines(content, sel.start);
            let suffix = block_trailing_newline(content, sel.end);
            let quoted: String = body
                .lines()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join("\n");
            let insert = format!("{prefix}> **Note:**\n{quoted}{suffix}");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let body_start = sel.start + prefix.len() + "> **Note:**\n> ".len();
            let body_end = (sel.start + prefix.len() + "> **Note:**\n".len() + quoted.len())
                .min(out.len());
            (out, body_start..body_end)
        }
        FormatAction::HorizontalRule => {
            let prefix = block_leading_newlines(content, sel.start);
            let suffix = if content[sel.end..].starts_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            let insert = format!("{prefix}---{suffix}");
            let mut out = content.to_string();
            out.replace_range(sel.clone(), &insert);
            let pos = sel.start + insert.len();
            (out, pos..pos)
        }
    }
}

fn toggle_inline_wrap(
    content: &str,
    sel: Range<usize>,
    open: &str,
    close: &str,
    placeholder: &str,
) -> (String, Range<usize>) {
    let mut out = content.to_string();
    if sel.is_empty() {
        let insert = format!("{open}{placeholder}{close}");
        out.replace_range(sel.clone(), &insert);
        let start = sel.start + open.len();
        return (out, start..(start + placeholder.len()));
    }

    // Check if selection is already wrapped immediately outside
    if sel.start >= open.len()
        && sel.end + close.len() <= content.len()
        && &content[sel.start - open.len()..sel.start] == open
        && &content[sel.end..sel.end + close.len()] == close
    {
        let inner = content[sel.clone()].to_string();
        let outer_start = sel.start - open.len();
        let outer_end = sel.end + close.len();
        out.replace_range(outer_start..outer_end, &inner);
        return (out, outer_start..(outer_start + inner.len()));
    }

    // Or if selection itself starts and ends with open/close
    let selected = &content[sel.clone()];
    if selected.len() >= open.len() + close.len()
        && selected.starts_with(open)
        && selected.ends_with(close)
    {
        let inner = selected[open.len()..selected.len() - close.len()].to_string();
        out.replace_range(sel.clone(), &inner);
        return (out, sel.start..(sel.start + inner.len()));
    }

    let wrapped = format!("{open}{selected}{close}");
    out.replace_range(sel.clone(), &wrapped);
    let inner_start = sel.start + open.len();
    (out, inner_start..(inner_start + selected.len()))
}

fn apply_heading_prefix(content: &str, sel: Range<usize>, level: u8) -> (String, Range<usize>) {
    let level = level.clamp(1, 6) as usize;
    let target_prefix = format!("{} ", "#".repeat(level));
    let block_start = line_start_offset(content, sel.start);
    let block_end = line_end_offset(content, sel.end);
    let slice = &content[block_start..block_end];

    let mut replaced = String::with_capacity(slice.len() + 8);
    for (idx, line) in slice.split('\n').enumerate() {
        if idx > 0 {
            replaced.push('\n');
        }
        let existing_hashes = line.bytes().take_while(|&b| b == b'#').count();
        let stripped = if existing_hashes > 0 && line.as_bytes().get(existing_hashes) == Some(&b' ') {
            &line[existing_hashes + 1..]
        } else {
            line
        };
        if existing_hashes == level && line.as_bytes().get(existing_hashes) == Some(&b' ') {
            // Toggle off same heading level
            replaced.push_str(stripped);
        } else {
            replaced.push_str(&target_prefix);
            replaced.push_str(stripped);
        }
    }

    let mut out = String::with_capacity(content.len() + 8);
    out.push_str(&content[..block_start]);
    out.push_str(&replaced);
    out.push_str(&content[block_end..]);
    let end = block_start + replaced.len();
    (out, end..end)
}

fn toggle_line_prefix(content: &str, sel: Range<usize>, prefix: &str) -> (String, Range<usize>) {
    let block_start = line_start_offset(content, sel.start);
    let effective_end = if sel.end > sel.start && content.as_bytes().get(sel.end - 1) == Some(&b'\n') {
        sel.end - 1
    } else {
        sel.end
    };
    let block_end = line_end_offset(content, effective_end);
    let slice = &content[block_start..block_end];

    let all_prefixed = slice
        .split('\n')
        .all(|l| l.is_empty() || l.starts_with(prefix));

    let mut replaced = String::with_capacity(slice.len() + 16);
    for (idx, line) in slice.split('\n').enumerate() {
        if idx > 0 {
            replaced.push('\n');
        }
        if all_prefixed {
            replaced.push_str(line.strip_prefix(prefix).unwrap_or(line));
        } else {
            replaced.push_str(prefix);
            replaced.push_str(line);
        }
    }

    let mut out = String::with_capacity(content.len() + replaced.len());
    out.push_str(&content[..block_start]);
    out.push_str(&replaced);
    out.push_str(&content[block_end..]);
    let new_sel = if sel.is_empty() {
        let p = block_start + replaced.len();
        p..p
    } else {
        block_start..(block_start + replaced.len())
    };
    (out, new_sel)
}

fn apply_ordered_list(content: &str, sel: Range<usize>) -> (String, Range<usize>) {
    let block_start = line_start_offset(content, sel.start);
    let effective_end = if sel.end > sel.start && content.as_bytes().get(sel.end - 1) == Some(&b'\n') {
        sel.end - 1
    } else {
        sel.end
    };
    let block_end = line_end_offset(content, effective_end);
    let slice = &content[block_start..block_end];

    let mut replaced = String::with_capacity(slice.len() + 16);
    for (idx, line) in slice.split('\n').enumerate() {
        if idx > 0 {
            replaced.push('\n');
        }
        replaced.push_str(&format!("{}. {line}", idx + 1));
    }

    let mut out = String::with_capacity(content.len() + replaced.len());
    out.push_str(&content[..block_start]);
    out.push_str(&replaced);
    out.push_str(&content[block_end..]);
    let new_sel = if sel.is_empty() {
        let p = block_start + replaced.len();
        p..p
    } else {
        block_start..(block_start + replaced.len())
    };
    (out, new_sel)
}

fn block_leading_newlines(content: &str, pos: usize) -> &'static str {
    let before = &content[..pos];
    if before.is_empty() || before.ends_with("\n\n") {
        ""
    } else if before.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}

fn block_trailing_newline(content: &str, pos: usize) -> &'static str {
    let after = &content[pos..];
    if after.is_empty() || after.starts_with('\n') {
        ""
    } else {
        "\n"
    }
}

fn is_cursor_inside_math(content: &str, cursor: usize) -> bool {
    let before = &content[..clamp_char_boundary(content, cursor)];
    // Check display math $$ parity
    let mut in_display = false;
    for line in before.lines() {
        if line.trim() == "$$" {
            in_display = !in_display;
        }
    }
    if in_display {
        return true;
    }
    // Check inline $ parity on current line
    let line_start = line_start_offset(content, cursor);
    let line_prefix = &content[line_start..cursor];
    let dollar_count = line_prefix.bytes().filter(|&b| b == b'$').count();
    dollar_count % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_bold_wrap_and_unwrap() {
        let (out, sel) = compute_format_edit("hello world", 6..11, &FormatAction::Bold);
        assert_eq!(out, "hello **world**");
        assert_eq!(&out[sel.clone()], "world");

        let (unwrapped, sel2) = compute_format_edit(&out, sel, &FormatAction::Bold);
        assert_eq!(unwrapped, "hello world");
        assert_eq!(&unwrapped[sel2], "world");
    }

    #[test]
    fn inserts_placeholder_when_no_selection() {
        let (out, sel) = compute_format_edit("hello ", 6..6, &FormatAction::Italic);
        assert_eq!(out, "hello *italic text*");
        assert_eq!(&out[sel], "italic text");
    }

    #[test]
    fn toggles_headings_and_switches_levels() {
        let (h2, _) = compute_format_edit("Title", 0..0, &FormatAction::Heading(2));
        assert_eq!(h2, "## Title");
        let (h1, _) = compute_format_edit(&h2, 3..3, &FormatAction::Heading(1));
        assert_eq!(h1, "# Title");
        let (plain, _) = compute_format_edit(&h1, 2..2, &FormatAction::Heading(1));
        assert_eq!(plain, "Title");
    }

    #[test]
    fn generates_gfm_table_with_alignment() {
        let (out, sel) = compute_format_edit(
            "",
            0..0,
            &FormatAction::Table {
                cols: 2,
                rows: 2,
                align: TableAlign::Center,
            },
        );
        assert!(out.contains("| Column 1 | Column 2 |"));
        assert!(out.contains("| :---: | :---: |"));
        assert!(out.contains("| R2C1 | R2C2 |"));
        assert_eq!(&out[sel], "Column 1");
    }

    #[test]
    fn latex_snippet_wraps_outside_math_and_inserts_raw_inside_math() {
        let (wrapped, _) =
            compute_format_edit("Value: ", 7..7, &FormatAction::InsertLatex(r"\frac{a}{b}"));
        assert_eq!(wrapped, r"Value: $\frac{a}{b}$");

        let (raw, _) = compute_format_edit(
            "Value: $x + $",
            12..12,
            &FormatAction::InsertLatex(r"\alpha"),
        );
        assert_eq!(raw, r"Value: $x + \alpha$");
    }

    #[test]
    fn syntax_runs_cover_exact_line_length() {
        let theme = Theme::dark();
        let samples = [
            "",
            "# Heading Title",
            "- [x] Task with **bold**, `code`, $E=mc^2$, and [link](https://example.com)",
            "| A | B |",
            "> Quoted text",
        ];
        for s in samples {
            let runs = build_source_line_runs(s, false, false, theme);
            let total: usize = runs.iter().map(|r| r.len).sum();
            assert_eq!(total, s.len(), "run length mismatch for: {s:?}");
        }
    }
}
