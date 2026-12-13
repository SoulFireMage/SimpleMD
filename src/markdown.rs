use crate::math::format_latex_math;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub math: bool,
    pub link_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyledSpan {
    pub range: Range<usize>,
    pub style: SpanStyle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRange {
    pub range: Range<usize>,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RichText {
    pub text: String,
    pub spans: Vec<StyledSpan>,
    pub links: Vec<LinkRange>,
}

impl RichText {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn push_text(&mut self, s: &str, style: &SpanStyle) {
        if s.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(s);
        let end = self.text.len();

        if let Some(last) = self.spans.last_mut()
            && last.style == *style
            && last.range.end == start
        {
            last.range.end = end;
            return;
        }

        self.spans.push(StyledSpan {
            range: start..end,
            style: style.clone(),
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlignment {
    None,
    Left,
    Center,
    Right,
}

impl From<Alignment> for TableAlignment {
    fn from(value: Alignment) -> Self {
        match value {
            Alignment::None => Self::None,
            Alignment::Left => Self::Left,
            Alignment::Center => Self::Center,
            Alignment::Right => Self::Right,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableData {
    pub alignments: Vec<TableAlignment>,
    pub headers: Vec<RichText>,
    pub rows: Vec<Vec<RichText>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItemData {
    pub checked: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        text: RichText,
        slug: String,
        source_offset: usize,
    },
    Paragraph(RichText),
    CodeBlock {
        language: String,
        code: String,
    },
    MathBlock {
        raw: String,
        formatted: String,
    },
    BlockQuote(Vec<Block>),
    List {
        ordered_start: Option<u64>,
        items: Vec<ListItemData>,
    },
    Table(TableData),
    Image {
        url: String,
        alt: String,
    },
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocEntry {
    pub level: u8,
    pub title: String,
    pub slug: String,
    pub block_index: usize,
    pub source_offset: usize,
}

#[derive(Clone, Debug, Default)]
pub struct DocumentStats {
    pub words: usize,
    pub lines: usize,
    pub headings: usize,
    pub read_minutes: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub toc: Vec<TocEntry>,
    pub stats: DocumentStats,
}

enum Container {
    Root(Vec<Block>),
    Heading {
        level: u8,
        text: RichText,
        source_offset: usize,
    },
    Paragraph {
        text: RichText,
        standalone_image: Option<(String, String)>,
        standalone_math: Option<String>,
        has_non_image_content: bool,
    },
    CodeBlock {
        language: String,
        code: String,
    },
    BlockQuote(Vec<Block>),
    List {
        ordered_start: Option<u64>,
        items: Vec<ListItemData>,
    },
    ListItem {
        checked: Option<bool>,
        blocks: Vec<Block>,
        inline_buf: RichText,
    },
    Table {
        alignments: Vec<TableAlignment>,
        headers: Vec<RichText>,
        rows: Vec<Vec<RichText>>,
        in_head: bool,
        current_row: Vec<RichText>,
    },
    TableCell(RichText),
    Image {
        url: String,
        alt: String,
    },
}

pub fn parse_markdown(input: &str) -> Document {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_MATH);

    let parser = Parser::new_ext(input, options).into_offset_iter();
    let mut stack: Vec<Container> = vec![Container::Root(Vec::new())];
    let mut style = SpanStyle::default();
    let mut active_link: Option<(String, usize)> = None;

    for (event, range) in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    stack.push(Container::Heading {
                        level: heading_level_to_u8(level),
                        text: RichText::default(),
                        source_offset: range.start,
                    });
                }
                Tag::Paragraph => {
                    flush_list_item_inline(&mut stack);
                    stack.push(Container::Paragraph {
                        text: RichText::default(),
                        standalone_image: None,
                        standalone_math: None,
                        has_non_image_content: false,
                    });
                }
                Tag::CodeBlock(kind) => {
                    flush_list_item_inline(&mut stack);
                    let language = match kind {
                        CodeBlockKind::Fenced(lang) => {
                            lang.split_whitespace().next().unwrap_or("").to_string()
                        }
                        CodeBlockKind::Indented => String::new(),
                    };
                    stack.push(Container::CodeBlock {
                        language,
                        code: String::new(),
                    });
                }
                Tag::BlockQuote(_) => {
                    flush_list_item_inline(&mut stack);
                    stack.push(Container::BlockQuote(Vec::new()));
                }
                Tag::List(start) => {
                    flush_list_item_inline(&mut stack);
                    stack.push(Container::List {
                        ordered_start: start,
                        items: Vec::new(),
                    });
                }
                Tag::Item => {
                    stack.push(Container::ListItem {
                        checked: None,
                        blocks: Vec::new(),
                        inline_buf: RichText::default(),
                    });
                }
                Tag::Table(alignments) => {
                    flush_list_item_inline(&mut stack);
                    stack.push(Container::Table {
                        alignments: alignments.into_iter().map(TableAlignment::from).collect(),
                        headers: Vec::new(),
                        rows: Vec::new(),
                        in_head: false,
                        current_row: Vec::new(),
                    });
                }
                Tag::TableHead => {
                    if let Some(Container::Table {
                        in_head,
                        current_row,
                        ..
                    }) = stack.last_mut()
                    {
                        *in_head = true;
                        current_row.clear();
                    }
                }
                Tag::TableRow => {
                    if let Some(Container::Table { current_row, .. }) = stack.last_mut() {
                        current_row.clear();
                    }
                }
                Tag::TableCell => {
                    stack.push(Container::TableCell(RichText::default()));
                }
                Tag::Strong => style.bold = true,
                Tag::Emphasis => style.italic = true,
                Tag::Strikethrough => style.strikethrough = true,
                Tag::Link { dest_url, .. } => {
                    if let Some(rt) = current_rich_text_mut(&mut stack) {
                        let start = rt.text.len();
                        let link_idx = rt.links.len();
                        style.link_index = Some(link_idx);
                        active_link = Some((dest_url.to_string(), start));
                    }
                }
                Tag::Image { dest_url, .. } => {
                    stack.push(Container::Image {
                        url: dest_url.to_string(),
                        alt: String::new(),
                    });
                }
                _ => {}
            },
            Event::End(tag_end) => match tag_end {
                TagEnd::Heading(_) => {
                    if let Some(Container::Heading {
                        level,
                        text,
                        source_offset,
                    }) = stack.pop()
                    {
                        let slug = slugify(&text.text);
                        push_block(
                            &mut stack,
                            Block::Heading {
                                level,
                                text,
                                slug,
                                source_offset,
                            },
                        );
                    }
                }
                TagEnd::Paragraph => {
                    if let Some(Container::Paragraph {
                        text,
                        standalone_image,
                        standalone_math,
                        has_non_image_content,
                    }) = stack.pop()
                    {
                        if let Some((url, alt)) = standalone_image
                            && !has_non_image_content
                        {
                            push_block(&mut stack, Block::Image { url, alt });
                        } else if let Some(raw) = standalone_math
                            && !has_non_image_content
                        {
                            let formatted = format_latex_math(&raw);
                            push_block(&mut stack, Block::MathBlock { raw, formatted });
                        } else if !text.is_empty() {
                            push_block(&mut stack, Block::Paragraph(text));
                        }
                    }
                }
                TagEnd::CodeBlock => {
                    if let Some(Container::CodeBlock { language, mut code }) = stack.pop() {
                        if code.ends_with('\n') {
                            code.pop();
                        }
                        push_block(&mut stack, Block::CodeBlock { language, code });
                    }
                }
                TagEnd::BlockQuote(_) => {
                    if let Some(Container::BlockQuote(blocks)) = stack.pop() {
                        push_block(&mut stack, Block::BlockQuote(blocks));
                    }
                }
                TagEnd::List(_) => {
                    if let Some(Container::List {
                        ordered_start,
                        items,
                    }) = stack.pop()
                    {
                        push_block(
                            &mut stack,
                            Block::List {
                                ordered_start,
                                items,
                            },
                        );
                    }
                }
                TagEnd::Item => {
                    if let Some(Container::ListItem {
                        checked,
                        mut blocks,
                        inline_buf,
                    }) = stack.pop()
                    {
                        if !inline_buf.is_empty() {
                            blocks.push(Block::Paragraph(inline_buf));
                        }
                        if let Some(Container::List { items, .. }) = stack.last_mut() {
                            items.push(ListItemData { checked, blocks });
                        }
                    }
                }
                TagEnd::Table => {
                    if let Some(Container::Table {
                        alignments,
                        headers,
                        rows,
                        ..
                    }) = stack.pop()
                    {
                        push_block(
                            &mut stack,
                            Block::Table(TableData {
                                alignments,
                                headers,
                                rows,
                            }),
                        );
                    }
                }
                TagEnd::TableHead => {
                    if let Some(Container::Table {
                        in_head,
                        headers,
                        current_row,
                        ..
                    }) = stack.last_mut()
                    {
                        *in_head = false;
                        if !current_row.is_empty() {
                            *headers = std::mem::take(current_row);
                        }
                    }
                }
                TagEnd::TableRow => {
                    if let Some(Container::Table {
                        in_head,
                        headers,
                        rows,
                        current_row,
                        ..
                    }) = stack.last_mut()
                    {
                        let row = std::mem::take(current_row);
                        if *in_head {
                            *headers = row;
                        } else {
                            rows.push(row);
                        }
                    }
                }
                TagEnd::TableCell => {
                    if let Some(Container::TableCell(cell)) = stack.pop()
                        && let Some(Container::Table { current_row, .. }) = stack.last_mut()
                    {
                        current_row.push(cell);
                    }
                }
                TagEnd::Strong => style.bold = false,
                TagEnd::Emphasis => style.italic = false,
                TagEnd::Strikethrough => style.strikethrough = false,
                TagEnd::Link => {
                    if let Some((url, start)) = active_link.take()
                        && let Some(rt) = current_rich_text_mut(&mut stack)
                    {
                        let end = rt.text.len();
                        if end > start {
                            rt.links.push(LinkRange {
                                range: start..end,
                                url,
                            });
                        }
                    }
                    style.link_index = None;
                }
                TagEnd::Image => {
                    if let Some(Container::Image { url, alt }) = stack.pop() {
                        match stack.last_mut() {
                            Some(Container::Paragraph {
                                standalone_image,
                                standalone_math,
                                has_non_image_content,
                                text,
                            }) if !*has_non_image_content
                                && standalone_image.is_none()
                                && standalone_math.is_none() =>
                            {
                                *standalone_image = Some((url, alt));
                                let _ = text;
                            }
                            _ => {
                                if let Some(rt) = current_rich_text_mut(&mut stack) {
                                    let label = if alt.is_empty() {
                                        format!("[image: {url}]")
                                    } else {
                                        format!("[{alt}]")
                                    };
                                    rt.push_text(&label, &style);
                                }
                            }
                        }
                    }
                }
                _ => {}
            },
            Event::Text(text) => match stack.last_mut() {
                Some(Container::CodeBlock { code, .. }) => code.push_str(&text),
                Some(Container::Image { alt, .. }) => alt.push_str(&text),
                _ => {
                    mark_paragraph_non_image(&mut stack, !text.trim().is_empty());
                    if let Some(rt) = current_rich_text_mut(&mut stack) {
                        rt.push_text(&text, &style);
                    }
                }
            },
            Event::Code(code) => match stack.last_mut() {
                Some(Container::Image { alt, .. }) => alt.push_str(&code),
                _ => {
                    mark_paragraph_non_image(&mut stack, true);
                    if let Some(rt) = current_rich_text_mut(&mut stack) {
                        let mut code_style = style.clone();
                        code_style.code = true;
                        rt.push_text(&format!(" {code} "), &code_style);
                    }
                }
            },
            Event::InlineMath(tex) => {
                mark_paragraph_non_image(&mut stack, true);
                if let Some(rt) = current_rich_text_mut(&mut stack) {
                    let mut math_style = style.clone();
                    math_style.math = true;
                    let pretty = format_latex_math(&tex);
                    rt.push_text(&format!(" {pretty} "), &math_style);
                }
            }
            Event::DisplayMath(tex) => {
                let raw = tex.trim().to_string();
                match stack.last_mut() {
                    Some(Container::Paragraph {
                        standalone_image,
                        standalone_math,
                        has_non_image_content,
                        ..
                    }) if !*has_non_image_content
                        && standalone_image.is_none()
                        && standalone_math.is_none() =>
                    {
                        *standalone_math = Some(raw);
                    }
                    _ => {
                        let formatted = format_latex_math(&raw);
                        if matches!(stack.last(), Some(Container::Paragraph { .. })) {
                            mark_paragraph_non_image(&mut stack, true);
                            if let Some(rt) = current_rich_text_mut(&mut stack) {
                                let mut math_style = style.clone();
                                math_style.math = true;
                                rt.push_text(&format!(" {formatted} "), &math_style);
                            }
                        } else {
                            flush_list_item_inline(&mut stack);
                            push_block(&mut stack, Block::MathBlock { raw, formatted });
                        }
                    }
                }
            }
            Event::SoftBreak => match stack.last_mut() {
                Some(Container::CodeBlock { code, .. }) => code.push('\n'),
                Some(Container::Image { alt, .. }) => alt.push(' '),
                _ => {
                    if let Some(rt) = current_rich_text_mut(&mut stack) {
                        rt.push_text(" ", &style);
                    }
                }
            },
            Event::HardBreak => match stack.last_mut() {
                Some(Container::CodeBlock { code, .. }) => code.push('\n'),
                _ => {
                    if let Some(rt) = current_rich_text_mut(&mut stack) {
                        rt.push_text("\n", &style);
                    }
                }
            },
            Event::Rule => {
                flush_list_item_inline(&mut stack);
                push_block(&mut stack, Block::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(Container::ListItem {
                    checked: item_checked,
                    ..
                }) = stack.last_mut()
                {
                    *item_checked = Some(checked);
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                let trimmed = html.trim();
                if trimmed == "<br>" || trimmed == "<br/>" || trimmed == "<br />" {
                    if let Some(rt) = current_rich_text_mut(&mut stack) {
                        rt.push_text("\n", &style);
                    }
                }
            }
            _ => {}
        }
    }

    let blocks = match stack.into_iter().next() {
        Some(Container::Root(blocks)) => blocks,
        _ => Vec::new(),
    };

    let mut toc = Vec::new();
    for (block_index, block) in blocks.iter().enumerate() {
        if let Block::Heading {
            level,
            text,
            slug,
            source_offset,
        } = block
        {
            toc.push(TocEntry {
                level: *level,
                title: text.text.clone(),
                slug: slug.clone(),
                block_index,
                source_offset: *source_offset,
            });
        }
    }

    let words = input.split_whitespace().count();
    let lines = input.lines().count();
    let headings = toc.len();
    let read_minutes = (words / 220).max(usize::from(words > 0));

    Document {
        blocks,
        toc,
        stats: DocumentStats {
            words,
            lines,
            headings,
            read_minutes,
        },
    }
}

fn heading_level_to_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn current_rich_text_mut(stack: &mut [Container]) -> Option<&mut RichText> {
    match stack.last_mut()? {
        Container::Heading { text, .. } => Some(text),
        Container::Paragraph { text, .. } => Some(text),
        Container::TableCell(text) => Some(text),
        Container::ListItem { inline_buf, .. } => Some(inline_buf),
        _ => None,
    }
}

fn mark_paragraph_non_image(stack: &mut [Container], non_empty: bool) {
    if !non_empty {
        return;
    }
    if let Some(Container::Paragraph {
        has_non_image_content,
        standalone_image,
        standalone_math,
        text,
    }) = stack.last_mut()
    {
        *has_non_image_content = true;
        if let Some((url, alt)) = standalone_image.take() {
            let label = if alt.is_empty() {
                format!("[image: {url}]")
            } else {
                format!("[{alt}]")
            };
            text.push_text(&label, &SpanStyle::default());
        }
        if let Some(raw) = standalone_math.take() {
            let mut math_style = SpanStyle::default();
            math_style.math = true;
            let formatted = format_latex_math(&raw);
            text.push_text(&format!(" {formatted} "), &math_style);
        }
    }
}

fn flush_list_item_inline(stack: &mut [Container]) {
    if let Some(Container::ListItem {
        blocks, inline_buf, ..
    }) = stack.last_mut()
        && !inline_buf.is_empty()
    {
        blocks.push(Block::Paragraph(std::mem::take(inline_buf)));
    }
}

fn push_block(stack: &mut [Container], block: Block) {
    match stack.last_mut() {
        Some(Container::Root(blocks)) => blocks.push(block),
        Some(Container::BlockQuote(blocks)) => blocks.push(block),
        Some(Container::ListItem { blocks, .. }) => blocks.push(block),
        _ => {}
    }
}

pub fn slugify(title: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in title.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                slug.push(lower);
            }
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_toc_and_slugs() {
        let md = "# Hello World\n\nSome text.\n\n## Sub Section 2!\n";
        let doc = parse_markdown(md);
        assert_eq!(doc.toc.len(), 2);
        assert_eq!(doc.toc[0].level, 1);
        assert_eq!(doc.toc[0].title, "Hello World");
        assert_eq!(doc.toc[0].slug, "hello-world");
        assert_eq!(doc.toc[0].block_index, 0);
        assert_eq!(doc.toc[1].level, 2);
        assert_eq!(doc.toc[1].slug, "sub-section-2");
        assert_eq!(doc.toc[1].block_index, 2);
    }

    #[test]
    fn parses_inline_formatting_and_links() {
        let md = "Hello **bold** and *italic* and `code` and [Zed](https://zed.dev).";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 1);
        let Block::Paragraph(rt) = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(rt.links.len(), 1);
        assert_eq!(rt.links[0].url, "https://zed.dev");
        assert_eq!(&rt.text[rt.links[0].range.clone()], "Zed");
        assert!(rt.spans.iter().any(|s| s.style.bold));
        assert!(rt.spans.iter().any(|s| s.style.italic));
        assert!(rt.spans.iter().any(|s| s.style.code));
    }

    #[test]
    fn parses_gfm_table_and_task_list() {
        let md = "| A | B |\n| :--- | ---: |\n| 1 | 2 |\n\n- [x] Done\n- [ ] Todo\n";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 2);

        let Block::Table(table) = &doc.blocks[0] else {
            panic!("expected table");
        };
        assert_eq!(table.headers.len(), 2);
        assert_eq!(table.headers[0].text, "A");
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.alignments, vec![TableAlignment::Left, TableAlignment::Right]);

        let Block::List { items, .. } = &doc.blocks[1] else {
            panic!("expected list");
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].checked, Some(true));
        assert_eq!(items[1].checked, Some(false));
    }

    #[test]
    fn parses_code_block_and_blockquote() {
        let md = "> Quoted **line**\n\n```rust\nfn main() {}\n```\n";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(&doc.blocks[0], Block::BlockQuote(b) if b.len() == 1));
        assert!(
            matches!(&doc.blocks[1], Block::CodeBlock { language, code } if language == "rust" && code == "fn main() {}")
        );
    }

    #[test]
    fn parses_inline_and_display_math() {
        let md = "Energy is $E = mc^2$.\n\n$$\\int_0^1 x^2 dx$$\n";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 2);
        let Block::Paragraph(rt) = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        assert!(rt.spans.iter().any(|s| s.style.math));
        assert!(rt.text.contains("E = mc²"));

        let Block::MathBlock { raw, formatted } = &doc.blocks[1] else {
            panic!("expected math block");
        };
        assert!(raw.contains("\\int"));
        assert!(formatted.contains('∫'));
    }
}
