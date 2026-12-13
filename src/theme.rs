use gpui::{Hsla, rgb, rgba};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub bg: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub surface_active: Hsla,
    pub sidebar_bg: Hsla,
    pub code_bg: Hsla,
    pub inline_code_bg: Hsla,
    pub quote_bg: Hsla,
    pub table_header_bg: Hsla,
    pub table_alt_row_bg: Hsla,
    pub border: Hsla,
    pub border_subtle: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub heading: Hsla,
    pub accent: Hsla,
    pub link: Hsla,
    pub inline_code_text: Hsla,
    pub quote_bar: Hsla,
    pub checkbox_done: Hsla,
    pub error_bg: Hsla,
    pub error_text: Hsla,
    pub badge_bg: Hsla,
    pub selection_bg: Hsla,
    pub cursor: Hsla,
    pub active_line_bg: Hsla,
    pub math_bg: Hsla,
    pub math_text: Hsla,
    pub syntax_marker: Hsla,
    pub dirty_dot: Hsla,
    pub warning_bg: Hsla,
    pub warning_text: Hsla,
    pub search_match_bg: Hsla,
    pub search_active_bg: Hsla,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            bg: rgb(0x1b1e26).into(),
            surface: rgb(0x232732).into(),
            surface_hover: rgb(0x2d3240).into(),
            surface_active: rgb(0x363c4d).into(),
            sidebar_bg: rgb(0x161920).into(),
            code_bg: rgb(0x14171f).into(),
            inline_code_bg: rgba(0x3b4252aa).into(),
            quote_bg: rgba(0x252a3688).into(),
            table_header_bg: rgb(0x252a36).into(),
            table_alt_row_bg: rgba(0x23273266).into(),
            border: rgb(0x323846).into(),
            border_subtle: rgb(0x282d3a).into(),
            text: rgb(0xd8dee9).into(),
            text_muted: rgb(0x8892a6).into(),
            heading: rgb(0xf0f4fc).into(),
            accent: rgb(0x61afef).into(),
            link: rgb(0x74b9ff).into(),
            inline_code_text: rgb(0xe5c07b).into(),
            quote_bar: rgb(0x61afef).into(),
            checkbox_done: rgb(0x98c379).into(),
            error_bg: rgb(0x3c2026).into(),
            error_text: rgb(0xf78c8c).into(),
            badge_bg: rgb(0x2c3240).into(),
            selection_bg: rgba(0x61afef44).into(),
            cursor: rgb(0x61afef).into(),
            active_line_bg: rgba(0x2c324055).into(),
            math_bg: rgba(0x2a274088).into(),
            math_text: rgb(0xc694ff).into(),
            syntax_marker: rgb(0x7c869c).into(),
            dirty_dot: rgb(0xe5c07b).into(),
            warning_bg: rgb(0x352c1d).into(),
            warning_text: rgb(0xf0c674).into(),
            search_match_bg: rgba(0xe5c07b44).into(),
            search_active_bg: rgba(0xf0a04088).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: rgb(0xfafbfc).into(),
            surface: rgb(0xf0f2f5).into(),
            surface_hover: rgb(0xe4e7ec).into(),
            surface_active: rgb(0xd8dde6).into(),
            sidebar_bg: rgb(0xf3f5f8).into(),
            code_bg: rgb(0xf3f4f6).into(),
            inline_code_bg: rgba(0xe2e6edcc).into(),
            quote_bg: rgba(0xf0f4f8aa).into(),
            table_header_bg: rgb(0xedf0f4).into(),
            table_alt_row_bg: rgba(0xf4f6f9aa).into(),
            border: rgb(0xd4dae3).into(),
            border_subtle: rgb(0xe5e9f0).into(),
            text: rgb(0x24292f).into(),
            text_muted: rgb(0x636c76).into(),
            heading: rgb(0x11151c).into(),
            accent: rgb(0x0969da).into(),
            link: rgb(0x0969da).into(),
            inline_code_text: rgb(0xb3385d).into(),
            quote_bar: rgb(0x0969da).into(),
            checkbox_done: rgb(0x1a7f37).into(),
            error_bg: rgb(0xfde8e8).into(),
            error_text: rgb(0xb91c1c).into(),
            badge_bg: rgb(0xe7ebf1).into(),
            selection_bg: rgba(0x0969da33).into(),
            cursor: rgb(0x0969da).into(),
            active_line_bg: rgba(0xe4e8f088).into(),
            math_bg: rgba(0xf2ecfecc).into(),
            math_text: rgb(0x6f42c1).into(),
            syntax_marker: rgb(0x7c8594).into(),
            dirty_dot: rgb(0xd97706).into(),
            warning_bg: rgb(0xfef3c7).into(),
            warning_text: rgb(0x92400e).into(),
            search_match_bg: rgba(0xf59e0b44).into(),
            search_active_bg: rgba(0xf9731688).into(),
        }
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }
}
