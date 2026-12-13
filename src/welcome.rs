pub const WELCOME_MARKDOWN: &str = r#"# SimpleMD

A fast, GPU-accelerated Markdown viewer and editor written in Rust with [Zed's GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui).

> Drop any `.md` file directly onto this window, click **Open** or **New** in the toolbar, click **Edit** (`Ctrl+U`) to edit in Source mode, or pass a file path from the command line:
> `simplemd path/to/README.md`

---

## Quick Controls

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+N` | Create a new Markdown document |
| `Ctrl+O` | Open a Markdown file |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / Save As |
| `Ctrl+R` / `F5` | Reload the current file from disk |
| `Ctrl+U` / `Ctrl+Shift+U` | Toggle Preview / Edit / Live Split |
| `Ctrl+F` / `Ctrl+H` | Find / Find & Replace (plain, whole-word, or regex) |
| `Ctrl+B` / `Ctrl+Shift+B` | Bold (in Editor) / Toggle Outline sidebar |
| `Ctrl+I` / `Ctrl+E` / `Ctrl+K` | Italic / Inline Code / Link (in Editor) |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo (in Editor) |
| `Ctrl+T` | Switch Dark / Light theme |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in, zoom out, or reset zoom |

---

## Supported Markdown Features

SimpleMD supports **CommonMark**, **GitHub Flavored Markdown (GFM)**, and **LaTeX math**:

- **Bold**, *italic*, ***bold italic***, ~~strikethrough~~, `inline code`, and inline math like $E = mc^2$ or $\alpha + \beta \leq \infty$
- Clickable links: external URLs open in your browser, `#section` links jump smoothly, and relative `.md` links open right inside SimpleMD (with Back/Forward navigation!)
- Full **Source Mode Editing** with syntax highlighting, line numbers, Undo/Redo, common & auxiliary formatting buttons, a **Table Builder**, and an interactive **LaTeX Quick Reference** panel
- Nested lists & task lists:
  - [x] GPU-accelerated rendering via GPUI
  - [x] Collapsible Table of Contents outline (works in Preview & Editor!)
  - [x] Fenced code blocks & display math with one-click Copy
  - [x] Save / Save As with unsaved-changes protection
  - [ ] Switch to **Edit** (`Ctrl+U`) or open one of your own `.md` files to try it out!

### LaTeX Math

$$\sum_{i=1}^{n} x_i = \frac{n(n+1)}{2}$$

### Code Blocks

```rust
use gpui::*;

fn main() {
    Application::new().run(|cx: &mut App| {
        cx.open_window(WindowOptions::default(), |_, cx| {
            cx.new(|_| "Hello from GPUI!")
        })
        .unwrap();
    });
}
```

### Blockquotes & Typography

> "Simplicity is prerequisite for reliability."
>
> — Edsger W. Dijkstra

### Jump Around

Try clicking [Quick Controls](#quick-controls) or using the **Outline** sidebar on the left to jump straight to any heading.
"#;
