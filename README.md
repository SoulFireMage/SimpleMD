# SimpleMD

A fast, lightweight, GPU-accelerated Markdown viewer & editor built in Rust using [Zed's GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) and [`pulldown-cmark`](https://github.com/pulldown-cmark/pulldown-cmark).

## Features

- **CommonMark + GFM + LaTeX Math**: Headings, paragraphs, **bold**, *italic*, ~~strikethrough~~, `inline code`, fenced code blocks (with one-click Copy), inline `$...$` and display `$$...$$` LaTeX math rendering, nested blockquotes, ordered/unordered lists, task lists (`[x]` / `[ ]`), tables with column alignment, horizontal rules, and local images.
- **Source Mode Editing & Live Split**: Full multi-line GPU-accelerated editor (`Ctrl+U`) and optional side-by-side Live Split Edit/Preview (`Ctrl+Shift+U`) with line numbers, soft wrapping, Markdown syntax highlighting, Undo/Redo (`Ctrl+Z` / `Ctrl+Y`), smart Enter auto-indent, Tab/Shift+Tab indentation, right-click context menus (Cut/Copy/Paste/Select Word/Line/All in Edit; Copy Block/Markdown in Preview), and **Find / Find & Replace** (`Ctrl+F` / `Ctrl+H`) with Case Sensitivity, Whole Word, and Regex (`$1`, `$2` capture groups).
- **Formatting Toolbar + Table Builder + LaTeX Reference**:
  - **Common**: H1–H3, Bold, Italic, Strikethrough, Inline Code, Link, Bullet List, Numbered List, Blockquote.
  - **Auxiliary**: Task List, Fenced Code Block, interactive **Table Builder** (presets + custom columns/rows/alignment), interactive **LaTeX Quick Reference** drawer (click any structure or Greek/math symbol to insert), Image, Callout Note, and Horizontal Rule.
- **New, Save & Save As**: `Ctrl+N`, `Ctrl+S`, and `Ctrl+Shift+S` with native Save dialog, line-ending preservation, modified indicator, and unsaved-changes confirmation before discarding edits.
- **ASD-STE100 Conversion & Settings**: Configure DPAPI-encrypted API keys and model selections for **OpenRouter** (with Model Family → Model Name filtering and live catalog refresh), **Claude**, **OpenAI**, and **Gemini**. Once a key is saved and your document is saved on disk, click **Create ASD-STE100 Version** to stream the Simplified Technical English rewrite side-by-side in both Preview and Edit modes and save it as `[original-filename]-STE.md`.
- **Sales Article Mode (TaleFlare CLI)**: Integrates with `tf.exe article oneshot` (configured under **Settings → TaleFlare**, defaulting to `C:\storymaker\target\release\tf.exe`) with Classic/Planned routes, optional writer/planner model overrides, optional Brief fields (Audience, Goal/CTA, Tone, Facts sheet), live stderr progress, Claims Guard `review_reasons` warnings, cost/word summary, and side-by-side Save as `[original-filename]-Sales.md`.
- **Interactive Links**: External URLs open in your browser, `#heading` anchors jump smoothly within the document, and relative `.md` links navigate right inside SimpleMD with **Back / Forward** history.
- **Collapsible Outline**: Click any heading in the left sidebar to jump directly to that section (in both Preview and Source Editor).
- **Dark & Light Themes**: Instant theme switching (`Ctrl+T`).
- **Drag & Drop + File Picker**: Open files via `Ctrl+O`, drag-and-drop onto the window, or pass a path on the command line.

## Usage

```powershell
# Launch with the built-in welcome guide
cargo run --release

# Open a specific Markdown file
cargo run --release -- README.md
```

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+N` | New Markdown document |
| `Ctrl+O` | Open Markdown file |
| `Ctrl+S` | Save current file |
| `Ctrl+Shift+S` | Save As |
| `Ctrl+R` / `F5` | Reload current file |
| `Ctrl+U` / `Ctrl+Shift+U` | Toggle Preview / Edit / Live Split |
| `Ctrl+F` / `Ctrl+H` | Find / Find & Replace (with Regex, Case, Whole Word) |
| `F3` / `Shift+F3` | Next / Previous search match |
| `Ctrl+B` / `Ctrl+Shift+B` | Bold (in Editor) / Toggle Outline sidebar |
| `Ctrl+I` / `Ctrl+E` / `Ctrl+K` | Italic / Inline Code / Link (in Editor) |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo (in Editor) |
| `Ctrl+T` | Switch Dark / Light theme |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Alt+Left` / `Alt+Right` | Navigate Back / Forward |
