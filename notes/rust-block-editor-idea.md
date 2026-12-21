# Rust block editor: a local, Docs-like word processor

*Working name: **Feuillet** (French for "leaf" or "sheet"). Brainstorm, 2026-12-21.*

A desktop text editor that feels like **Docs** from La Suite numérique: blocks, a `/` menu, a toolbar that
appears when you select text, no visible syntax. It is written in Rust, works on local Markdown files and has
no collaborative editing. It covers three uses: everyday writing, scientific writing (tables, formulas,
figures, citations) and light productivity (checklists, links between notes). Simplicity comes first.

---

## 1. Vision and principles

1. **As simple as Docs.** A blank page and a blinking cursor. Everything else is one keystroke away (`/`,
   select text, `Ctrl+K`) and invisible until you ask for it.
2. **Your files are plain Markdown.** One document = one `.md` file in an ordinary folder. They open in
   Obsidian, Opensidian, any text editor, Pandoc and Git, and sync through Nextcloud. No database, no account.
3. **Desktop-first, native, fast.** egui, a single binary (about 13 MB with the OpenGL renderer and screen
   reader support, measured in M0) that starts in well under a second and
   keeps up when typing in a 100-page document. A terminal mode (ratatui) comes later, sharing the same core.
4. **Offline and private.** No telemetry and no network, except optional update checks.
5. **No collaboration engine.** No CRDT, no server. This is the biggest simplification compared with Docs.
6. **The file holds the whole document.** Anything that changes the document is in the `.md` file. UI state
   (folded blocks, scroll position, cursor) goes in a disposable cache.

## 2. Features

Priority: **P1** = first usable version, **P2** = soon after, **P3** = later or optional.

### 2.1 Everyday writing

| Feature | Notes | Prio |
|---|---|---|
| Block types: paragraph, headings H1–H3, bulleted and numbered lists, quote, divider | H4–H6 kept on import, not offered in the menu | P1 |
| Inline: bold, italic, underline, strikethrough, inline code, link, highlight | `Ctrl+B/I/U/K`, `==highlight==` | P1 |
| `/` menu | Fuzzy search, insert or convert a block, keyboard only | P1 |
| Toolbar on selection | Bold, italic, link, highlight, code, turn into… | P1 |
| Markdown shortcuts | `# ` → heading, `- ` → list, `[] ` → checklist, `> ` → quote, `**x**` → bold, `---` → divider | P1 |
| Drag handle per block | Drag to move (the selected blocks, when the handle's block is one of them); click for the block menu (delete, duplicate, turn into, copy link). Same actions as commands: `Alt+↑/↓`, `Ctrl+Shift+D`, `Ctrl+Shift+K` (M2: built, except "copy link", which waits for block links) | P1 |
| Undo/redo | Typing grouped into bursts; each structural edit is its own step | P1 |
| Callouts | `> [!note]`, `[!tip]`, `[!warning]`… with icon and colour | P2 |
| Toggle blocks | Collapsible callout `> [!note]- Title` | P2 |
| Text colour and background | Small palette only, to stay simple; saved as attributes | P3 |

### 2.2 Scientific writing

| Feature | Notes | Prio |
|---|---|---|
| Inline math `$…$` and display math `$$…$$` | Rendered when the cursor leaves; LaTeX source with a live preview while editing | P2 |
| Equation labels and numbering | `$$…$$ {#eq:energy}`, numbered automatically, referenced with `@eq:energy` | P2 |
| Tables | Grid editing, `Tab`/`Shift+Tab` between cells, add/delete/move rows and columns, sort, align, header row | P2 |
| Advanced tables | Column widths, merged cells, cells with several lines, caption and label `{#tbl:x}` | P3 |
| Images | Drag and drop or paste; copied into `attachments/`; width, alignment, caption, label `{#fig:x}` | P2 |
| Code blocks | Syntax highlighting, language picker, copy button | P2 |
| Footnotes | `[^1]`, edited in a popover, listed at the end | P2 |
| Cross-references | `@fig:`, `@tbl:`, `@eq:`, `@sec:` with autocomplete; rendered as "Fig. 2" | P3 |
| Citations | `[@smith2020]` from a BibTeX file or Zotero export, bibliography generated in a CSL style | P3 |
| Outline sidebar | Headings list, click to jump, drag to reorder sections (built in M2: `Ctrl+Shift+O`; a section moves by drag or `Alt+↑/↓` on its heading, and `Alt+Shift+↑/↓` from the text moves the caret's section past its siblings) | P1 |
| Word and character counts | Live, for the whole document or the selection | P1 |

### 2.3 Productivity

| Feature | Notes | Prio |
|---|---|---|
| Checklists | `- [ ]` / `- [x]`, toggled by click or `Ctrl+Enter`, nested | P1 |
| Links between documents | `[[Other note]]` and `[[Other note#Heading]]` with autocomplete; follow with `Ctrl+click` | P2 |
| Backlinks | Panel listing every document that links to this one | P2 |
| Links to a block | Copy a block's link (`^block-id`, Obsidian syntax) | P3 |
| Command palette | `Ctrl+P`: open documents, run any command, fuzzy search (built at the start of M2: commands with their shortcuts, library documents, recent ones first) | P1 |
| Find and replace | `Ctrl+F` / `Ctrl+H` in the open document; case and accents ignored unless asked, whole words; replace one or all (one undo step), keeping the marks of the replaced text (built in M2) | P1 |
| Search everywhere | `Ctrl+Shift+F` across the library, results grouped by document | P2 |
| Open tasks view | Every unchecked `- [ ]` across the library, grouped by document | P3 |
| Due dates | `📅 2026-12-24` or `@2026-12-24` in a task (Obsidian Tasks syntax) | P3 |

### 2.4 Files and library

| Feature | Notes | Prio |
|---|---|---|
| Library = a folder | Sidebar with sub-folders, recent and favourite documents; several roots possible | P1 |
| Autosave | 500 ms after the last keystroke, crash-safe writes (temp file + fsync + rename) | P1 |
| External changes | Watch the files; reload silently when there are no local edits, otherwise show a merge prompt | P1 |

M1 state of the library (2026-12-21): the library is one folder, given on the command line
(`feuillet ~/Notes`) or remembered from the last run; a first start offers `Documents/Feuillet`, created only
when the user clicks. There is no folder picker yet (it needs a file-dialog dependency such as `rfd`, to be
decided), no recent or favourite list in the sidebar, and no delete or rename (trash comes with them). The
"merge prompt" is two choices for now (keep my version, use the one on disk); the automatic merge of §3.8 is
later. A reload from disk starts a new undo history.
| Snapshot history | Local snapshots every few minutes of editing; browse and restore, with a diff view | P2 |
| Trash | Deleted documents go to the system trash | P1 |
| Front matter | YAML properties (title, tags, date) shown as a small properties panel (built in M2, `Ctrl+Shift+I`: one-line values and lists as fields, everything else kept byte for byte and changed with "Edit as YAML"; a change rewrites only its own lines) | P2 |

### 2.5 Import and export

How a document maps to the other formats (built for DOCX in M4, `crates/interop`): blocks become paragraphs of
the matching style; a `Raw` block (table, code, math) goes through craft-markdown, so a table is a real table
in the file; a checklist item starts with ☐ or ☒ (and comes back as a checklist); links are blue and
underlined; title, author, tags, description and date of the front matter become the file's properties. On
import, code paragraphs become one fenced code block, tables become Markdown tables, a title paragraph that
repeats the file's title is dropped, and what has no place in Markdown (images until `attachments/` import
exists, equations kept as text, text boxes, comments) is counted and reported to the user. Export never
changes the document; import creates a new `.md` file and never overwrites one. Word gives each level of a
list one style, so a sub-list that switches between bullets and numbers gets its own list there.

| Format | Import | Export | Through |
|---|---|---|---|
| Markdown (other apps) | P1 | P1 | own parser |
| HTML | P2 (paste and file) | P2 | craft-html |
| DOCX | P2 (built in M4) | P2 (built in M4) | craft-docx via craft-flow |
| ODT | P3 | P3 | craft-odf |
| EPUB | P3 | P3 | craft-epub |
| PDF | – | P2 (built in M4) | typst (option A, decided 2026-12-21), see §5.6 |
| LaTeX | – | P3 | craft-latex, or Pandoc if installed |

## 3. Usability improvements over Docs

The best ideas from the other apps reviewed (Ariadne, Alcott, Opensidian/Obsidian, Typora), plus a few of
our own:

1. **Show a marker only when the cursor is on it.** Formatting is rendered without markers. When the cursor
   enters a bold word, a link or a formula, its source appears (`**`, `[…](…)`, `$…$`) and you can edit it
   directly. This combines Docs' clean page with Markdown's precision (as in Opensidian's Live Preview).
2. **Source view toggle** (`Ctrl+/`): the same document as raw Markdown with greyed-out markers (Ariadne
   style). For the rare case where you want to see exactly what's in the file.
3. **Math preview popover.** While typing LaTeX, a popover renders the formula live and suggests common
   commands (`\frac`, `\alpha`…). Errors are underlined instead of breaking the rendering.
4. **Smart paste.** HTML from a browser or Word becomes clean blocks (headings, lists, tables, links). A
   pasted URL over selected text becomes a link. A pasted image is saved into `attachments/`.
   `Ctrl+Shift+V` pastes plain text.
5. **Keyboard-first throughout.** Every command is in the palette, with its shortcut shown. `Alt+↑/↓` moves a
   block, `Ctrl+Alt+1..3` turns it into a heading, `Tab` nests.
6. **Focus and typewriter modes.** Dim everything but the current paragraph or sentence, and keep the cursor
   line vertically centred (Ariadne, iA Writer).
7. **Writing goals.** An optional word target per document, with progress in the status bar (Ariadne, Alcott).
8. **Calm external-change handling.** Instead of "file changed on disk, reload?", merge automatically when
   the edits don't overlap, and show a side-by-side only when they do.
9. **Spelling and grammar per document language** (`lang: fr` in the front matter). Wrong words are
   underlined, and suggestions appear on right-click or `Ctrl+.`.
10. **Typographic help for French.** Smart quotes (« » with non-breaking spaces), non-breaking space before
    `: ; ! ?`, `...` → `…`, `--` → `–`. Each one can be turned off.
11. **No modal dialogs where a popover will do.** Link editing, image properties and table properties are
    small popovers next to the element.

## 4. File format

### 4.1 Principle

The **in-memory model is richer than Markdown**. The file is **Markdown with Pandoc's extensions**, which
carry the extra data. A simple document stays plain Markdown. Attributes only appear when you set something
Markdown can't express.

### 4.2 Dialect

| Content | Syntax | Origin |
|---|---|---|
| Base | CommonMark + GFM (tables, task lists, strikethrough, autolinks) | GFM |
| Math | `$…$`, `$$…$$` | Pandoc / Obsidian |
| Attributes | `{#id .class key=value}` after headings, images, display math, tables, fenced blocks; `[text]{.class}` for inline spans | Pandoc |
| Image size and caption | `![Caption](attachments/x.png){#fig:x width=60% align=center}` | Pandoc |
| Table caption and label | `: Caption {#tbl:x colwidths="30,70"}` below the table | Pandoc (+ `colwidths`, ours) |
| Complex tables | Grid tables (merged cells, cells with several lines), written only when needed | Pandoc |
| Citations, cross-references | `[@key]`, `@fig:x` | Pandoc, pandoc-crossref |
| Footnotes | `[^1]` | GFM / Pandoc |
| Callouts, toggles | `> [!note] Title`, `> [!note]- Title` | Obsidian (GitHub alerts) |
| Highlight | `==text==` | Obsidian |
| Wiki links, block links | `[[Note#Heading]]`, `^block-id` | Obsidian |
| Properties | YAML front matter | everyone |
| Last resort | Inline HTML (e.g. text colour if no class fits) | CommonMark |

As a result, the files render reasonably in Obsidian, convert with Pandoc and Quarto (LaTeX, DOCX, PDF with
proper numbering), and stay readable in any text editor.

### 4.3 Writing the file

- Output is **canonical and stable**: the same document always gives the same bytes, so Git diffs and sync
  conflicts stay small.
- **Unknown syntax is kept as is.** Anything the parser doesn't understand becomes a "raw" block that is
  shown as source and written back unchanged. Opening and saving a file must never lose content.
- Attachments go in an `attachments/` folder next to the document (configurable) and are referenced by
  relative paths.
- **What the writer normalises** (decided in M1, 2026-12-21). A file that is already canonical round-trips
  byte for byte. Other files lose no content, but saving rewrites these forms, once:
  - setext headings become ATX (`# Title`), `*` and `+` bullets become `-`, numbered lists are renumbered
    from 1, and entities are decoded to characters (`&copy;` → `©`);
  - soft line breaks become spaces (a paragraph is one line), hard breaks are written `\` + newline;
  - emphasis is written `*…*`, bold `**…**`, strike `~~…~~`, highlight `==…==`, underline `<u>…</u>`;
    when Markdown can't express a mark combination, the writer falls back to HTML tags (`<strong>`, `<em>`…),
    and every inline output is checked by parsing it back;
  - empty paragraphs, quotes and bullet items are dropped (Markdown has no form for them), and a list item
    can nest at most one level deeper than the item above it;
  - a divider is `---`, except as the very first block of a file without front matter, where it is `***`
    (`---` there would open front matter).
- **What stays raw** (shown as source, written back unchanged): tables, code blocks, images, callouts,
  footnote definitions, link reference definitions, HTML blocks, lists that don't start at 1, list items
  holding more than one paragraph, and quotes holding anything but paragraphs. Inline syntax the model has
  no mark for (titled or reference links, autolinks, images, wiki links, footnote references, math, other
  HTML) is kept as text with a `Raw` mark, written back verbatim. Later milestones turn these into real
  blocks and marks one by one.

### 4.4 Example

```markdown
---
title: Vine water stress, 2026 season
lang: fr
bibliography: refs.bib
---

# Results

> [!note] Draft
> Figures still use the July data.

Stomatal conductance dropped after day 40 (@fig:gs), as predicted by @eq:model [@smith2020].

![Stomatal conductance per plot](attachments/gs.png){#fig:gs width=70%}

$$ g_s = g_0 + m \frac{A \cdot h}{c_s} $$ {#eq:model}

| Plot | Irrigation | Yield (t/ha) |
|------|:----------:|-------------:|
| A    | yes        | 8.2          |
| B    | no         | 6.9          |

: Yield per plot {#tbl:yield}

- [x] Collect July data
- [ ] Re-run the model with [[Calibration notes#2026]]
```

## 5. Architecture

### 5.1 Overview

```
┌──────────────────────── gui (egui) ─────────────────────────┐  ┌── tui (ratatui) ──┐
│ library sidebar · editor view · palette · popovers · panels │  │ later, same core  │
└──────────────────────────────┬──────────────────────────────┘  └─────────┬─────────┘
                               │ commands / document events                │
┌──────────────────────────────┴───────────────────────────────────────────┴─────────┐
│ core: Document (blocks with IDs) · Selection · Commands · Undo · Shortcuts · Typography │
└───────┬─────────────────┬──────────────────┬──────────────────┬────────────────────┘
        │                 │                  │                  │
     md (dialect)    interop (craft)     math (LaTeX)      proof (spelling)
        │                 │
     store: library, atomic save, watcher, snapshots, attachments, index (links, tasks, search)
```

### 5.2 Cargo workspace

```
feuillet/
├── Cargo.toml                 # workspace, shared lints, pinned deps
├── crates/
│   ├── core/                  # no I/O, no UI: unit-testable, could build for wasm
│   │   ├── model.rs           # Document, Block, BlockKind, Inline, Mark, attributes
│   │   ├── id.rs              # stable block IDs (u64, generated; ^id only if linked)
│   │   ├── selection.rs       # Caret/Range in (block_id, offset); ranges across blocks
│   │   ├── ops.rs             # primitive ops: insert/delete text, set marks, split, merge, set kind, move
│   │   ├── commands.rs        # user commands made of ops (toggle bold, indent, turn into table…)
│   │   ├── history.rs         # undo/redo, burst grouping (after Alcott's buffer.rs)
│   │   ├── input_rules.rs     # Markdown shortcuts, smart quotes, French typography
│   │   ├── keymap.rs          # shortcut → command table (M1: in gui/commands.rs, see below)
│   │   └── slash.rs           # / menu entries and matching
│   ├── md/                    # Markdown dialect ⇄ core::Document
│   │   ├── parse.rs           # comrak AST → model, plus passes for attributes, citations, callouts, ==, [[ ]]
│   │   ├── grid_tables.rs     # Pandoc grid tables (read and write)
│   │   ├── write.rs           # canonical writer
│   │   └── tests/             # round-trip corpus: parse → write → identical bytes
│   ├── math/                  # LaTeX → layout for display; LaTeX → MathML/OMML for export (craft-math)
│   ├── interop/               # core::Document ⇄ craft_flow::Flow; DOCX/ODT/HTML/EPUB/PDF
│   ├── proof/                 # wrapper around craft-proof (+ harper-core for English grammar?)
│   ├── store/                 # library tree, atomic save, watcher, snapshots, attachments
│   │   └── index.rs           # in-memory index: titles, links, backlinks, tasks, full-text
│   ├── gui/                   # egui app
│   │   ├── app.rs             # window, panels, routing
│   │   ├── editor/
│   │   │   ├── view.rs        # block list, virtualised scrolling, drag handles
│   │   │   ├── block_text.rs  # one rich-text field per block (layouter, after Ariadne)
│   │   │   ├── caret.rs       # hit-testing, caret and selection painting across blocks
│   │   │   ├── table.rs       # table grid widget
│   │   │   ├── math.rs        # rendered formula + source popover
│   │   │   └── image.rs       # image block, resize handles
│   │   ├── palette.rs, slash_menu.rs, toolbar.rs, popovers/
│   │   ├── sidebar.rs, outline.rs, backlinks.rs, history_view.rs
│   │   └── theme.rs           # light/dark, follows the system
│   └── tui/                   # ratatui front end (later)
└── assets/                    # fonts (Inter, a serif, JetBrains Mono, a math font), icons
```

The shortcut table lives in `gui/commands.rs` for now, because it uses egui's key types; it moves to
`core::keymap` with its own key type when the TUI needs it.

### 5.3 Document model (sketch)

```rust
pub struct Document { pub meta: FrontMatter, pub blocks: Vec<Block> }

pub struct Block { pub id: BlockId, pub kind: BlockKind, pub attrs: Attrs, pub children: Vec<Block> }

pub enum BlockKind {
    Paragraph(Text), Heading { level: u8, text: Text }, Quote(Vec<Block>),
    ListItem { ordered: bool, checked: Option<bool>, text: Text },
    Callout { kind: String, title: Text, folded: Option<bool> },
    Code { lang: String, source: String }, Math { tex: String },
    Table(Table), Image(Image), Divider, FootnoteDef { label: String },
    Raw(String),                                   // unknown syntax, kept as is
}

pub struct Text { pub runs: Vec<Inline> }          // like craft_flow::Inline::Text(String, Fmt)
pub enum Inline { Text(String, Marks), Math(String), Link { target: LinkTarget, text: Vec<Inline> },
                  Cite(Vec<CiteKey>), Ref(String), FootnoteRef(String), Image(Image) }
pub struct Attrs { pub id: Option<String>, pub classes: Vec<String>, pub kv: Vec<(String, String)> }
```

- **Decision (M1, 2026-12-21): the model is flat.** Blocks are a list, and nesting is an `indent: u8` on
  list items (quotes have one level). This is what the editor shows anyway (as Docs does), it keeps ops,
  undo and the selection simple, and the writer rebuilds the Markdown nesting from the indents. What the
  flat list can't represent (a list item with several paragraphs, a callout's content) stays a `Raw` block
  for now; callouts and toggles (M2) will revisit this, probably with a block range rather than a tree.
- Inline formatting is a list of **spans** (`start..end` in chars, a `Mark`) per block, kept normalised
  (sorted, merged, no overlapping links), rather than runs: ops shift spans when text is inserted or
  deleted, and every op has an exact inverse.
- Edits are **operations on the model**, never on the Markdown string. The Markdown is generated on save.

### 5.4 The editor widget (the hard part)

Each block is drawn by a rich-text field. A document-level layer owns the caret and selection:

- **Text layout:** the block's runs → an egui `LayoutJob` (fonts, sizes, colours, background), as in
  Ariadne's `editor/layouter.rs`. Markers are hidden except in the token under the cursor (§3.1).
- **Caret and selection** live in `core` as `(block_id, char_offset)`. The GUI hit-tests clicks against each
  block's galley and paints the selection itself. This allows selections across blocks (drag, `Shift+↓`,
  `Ctrl+A`), which per-block `TextEdit`s can't do.
- **Input:** egui text, IME and key events → `core::commands`. A custom widget is preferred over
  `egui::TextEdit`, so typing, IME (accents, dead keys on AZERTY) and clipboard are fully under our control.
  `TextEdit` with a layouter is the fallback for the first spike.
- **Long documents:** a virtualised block list (only visible blocks are laid out); galleys cached per block,
  invalidated by an edit revision number.
- **Fonts:** the system's default sans-serif (regular, bold, italic, bold italic) and monospace, found with
  `fontique`; no font file is bundled. egui's built-in fonts are the fallback, and italics are slanted by
  egui when the system has no italic face.
- **Clipboard (M1):** copying puts Markdown on the clipboard (plain text for part of one unformatted
  paragraph). Pasting text copied from Feuillet gives back the exact blocks; other text is read as Markdown,
  unless it is only plain paragraphs, which are inserted as typed. `Ctrl+Shift+V` pastes plain text. HTML
  and images on the clipboard (with `arboard`) come with smart paste (§3.4).
- **Accessibility:** the editor node is a multiline text input. The visible blocks, and the blocks holding
  the selection's ends, are child nodes with their role (paragraph, heading with level, list item with
  checked state, quote) and egui's text runs; the selection spanning blocks is set on the editor node.
  Blocks far off screen are not in the tree, like a virtualised list.
- Lesson from Opensidian: they dropped their own contenteditable engine for CodeMirror. We have no
  CodeMirror, so **M0 tests this layer first**, before anything else gets built on it.

### 5.5 Dependencies (candidates)

| Need | Crate | Remark |
|---|---|---|
| GUI | `eframe`/`egui` 0.38 (stock, not the storytold fork) | glow (OpenGL) renderer, not wgpu: 13 MB instead of 29 MB; `egui_extras` for images |
| Text shaping (if egui's falls short) | `cosmic-text` or `parley` | Only if needed for complex scripts or ligatures |
| Markdown | `comrak` | GFM, math, footnotes, wiki links, alerts; own passes for the rest |
| Fuzzy matching | `nucleo-matcher` (MPL-2.0) | Palette (M2, built): commands and library documents, case- and accent-insensitive. Link autocomplete later; the `/` menu's few entries use simple prefix matching in `core::slash` |
| System fonts | `fontique` | Finds the default sans-serif and monospace faces (also used by egui's system font provider) |
| Syntax highlighting | `syntect` (via `egui_extras`) | Code blocks |
| Math | to evaluate (§8): `typst` math layout, or LaTeX → MathML + own layout; `craft-math` for OMML/MathML export | |
| Citations | `hayagriva` | Pure Rust, BibTeX + CSL (used by typst) |
| Import/export | `craft-flow`, `craft-docx`, `craft-odf`, `craft-html`, `craft-epub`, `craft-latex` | Headless only; pin a commit |
| PDF | `typst` (A) or `krilla` (B) | See §5.6 |
| Proofing | `craft-proof` (+ `harper-core` for English grammar) | French needs craft-i18n data at build time or installed language packs |
| Saving | our own `store::save` | Decided in M1: temp file in the same folder, fsync, rename, fsync of the folder; standard library only (Opensidian's `vaultfs` needs `unsafe` libc calls, which the workspace forbids) |
| File watching | none (polling) | Decided in M1: the open file's (modification time, size) is checked every second and its content decides, as in Opensidian's `watcher.rs`; works the same on network and synced folders, with no extra dependency. `notify` stays an option for a large library index (M2) |
| Clipboard | `arboard` | Text, HTML and images |
| File dialogs | `rfd` (MIT) | Export and import (M4); XDG desktop portal on Linux, no async runtime |
| Paths | `directories` | Config and cache directories |

### 5.6 PDF and print

- **Option A, typst:** convert the document to typst markup and compile it in-process. Excellent
  typography, real math, numbered figures, a bibliography via hayagriva. Costs binary size and build time.
  This is the natural choice for scientific writing.
- **Option B, krilla:** lay out pages ourselves (Ariadne's approach). Lighter, but every typographic feature
  becomes our job.
- If Pandoc is installed, offer "Export via Pandoc…" as an extra for LaTeX and journal templates.

**Decision (2026-12-21): option A, typst** (`typst` 0.15, Apache-2.0, in `crates/interop/src/pdf.rs`). The
document goes through the same flow as DOCX and is written as typst markup in which every piece of text is a
string literal (`#"…"`), so document text can never act as typst code. The typst world is closed: the main
file and the document's images are its only files, there are no packages (nothing is downloaded), no clock
(the output is the same bytes for the same document), and the fonts are the system's, scanned on the first
export. No font is embedded in the binary: typst's bundled fonts are OFL, which rule 27 of `CLAUDE.md` doesn't
list, so the page asks for common serif families and typst falls back for missing glyphs. A4, 2.5 cm
margins, 11 pt, justified, page numbers; the front matter's `lang` sets hyphenation. Measured: about 0.6 s for
the first export (the font scan), a few ms after; 0.2 s for a 300-section document. Math typesetting comes
with the math milestone.

### 5.7 Where each part comes from

| Source | Licence | What we take |
|---|---|---|
| Docs / BlockNote | MIT / MPL-2.0 (ideas only) | The UX model: blocks, `/` menu, drag handles, selection toolbar, block menu |
| Ariadne | MIT | Markdown → `LayoutJob` layouter, floating markup bar, list continuation and Tab nesting, focus mode, word goals |
| Alcott | MIT | Undo with burst grouping, terminal styling (`md_style.rs`) for the later TUI, autosave debounce |
| craft-libs | MIT/Apache | Headless crates only: flow, docx, odf, html, epub, latex, math, proof, atomic |
| Opensidian | GPL-3.0-or-later | Code reuse allowed (the project is GPL): snapshot history, watcher reconciliation, library index, safe file operations; table operations (`mdtable.rs`) and callout parsing as references; Obsidian conventions |
| Obsidian | – (syntax only) | Callouts, `==`, `[[ ]]`, `^id`, task syntax |
| Pandoc / Quarto | – (syntax only) | Attributes, citations, cross-references, grid tables |

## 6. Milestones

Rough estimates for one experienced Rust developer working part-time.

| Milestone | Content | Done when | Estimate |
|---|---|---|---|
| **M0 Spike** | Block list in egui with a custom rich-text field; caret and selection across blocks; IME; 1,000-block document scrolls smoothly | Typing French text with accents across 3 blocks, selecting and deleting across them, all smooth | 3–4 weeks |
| **M1 Writing** | core model and ops, undo; md parse/write with round-trip tests; paragraphs, headings, lists, checklists, quotes, inline marks; `/` menu, toolbar, Markdown shortcuts; library sidebar, autosave, watcher | Used daily for notes instead of the current editor | 6–8 weeks |
| **M2 Productivity** | Palette, search everywhere, wiki links and backlinks, callouts and toggles, outline, front matter, drag handles, snapshots | Notes organised and linked without leaving the app | 4–6 weeks |
| **M3 Science** | Math (inline, display, labels), tables (grid editor), images with captions, footnotes, code highlighting, cross-references | A short paper written end to end | 6–8 weeks |
| **M4 Interop** | DOCX import/export, HTML paste, PDF export, citations; then ODT and EPUB | Paper exported to DOCX and PDF and sent to a co-author | 4–6 weeks |
| **M5 Polish** | Proofing, French typography, focus and typewriter modes, themes, accessibility (AccessKit), packaging (AppImage, Flatpak, .deb); TUI front end | Release 1.0 | 6+ weeks |

Total to a solid 1.0: **about 8–10 months part-time**. M1 alone gives a usable personal editor in about
3 months.

## 7. Testing strategy

- **Round-trip corpus** (`md/tests`): real documents (Obsidian vaults, Pandoc papers, the Ariadne and
  Opensidian test files where licences allow). `parse → write` must give identical bytes for canonical
  files and lose no content for others.
- **Property tests** (`proptest`) on `core`: random sequences of ops followed by undo-all must give back the
  original document; the selection must always stay valid.
- **Widget tests** with `egui_kittest`: type, select, use shortcuts, compare screenshots.
- **Performance budget in CI:** open a 100k-word document in under 300 ms; keystroke → frame in under 8 ms.

## 8. Risks and open questions

1. **The rich-text widget** (cursor, selection across blocks, IME, accessibility). This is the main risk,
   which is why M0 tackles it first. Fallback: per-block `TextEdit` with a layouter, accepting a weaker
   selection across blocks.
2. **Rendering math in egui.** Options to evaluate in M0/M3:
   - typst's math layout: best quality, heavy dependency
   - LaTeX → MathML (`pulldown-latex` or craft-math) plus our own box layout: lighter, more work
   - rasterise formulas to cached textures: simplest, blurry when zoomed

   Decision criterion: quality versus binary size and startup time.
3. **craft-libs stability.** Pre-1.0, git-only, built around a fork of egui. Use only headless crates, pin one
   commit, and keep `interop` as the only crate that depends on them, so they can be swapped out.
4. **Markdown dialect drift.** Pandoc and Obsidian disagree in places (e.g. `==`, callouts). Rule: write the
   syntax both understand when there is one; otherwise prefer Pandoc for scientific content and Obsidian
   for notes.
5. **Licence.** Decided 2026-12-21: **GPL-3.0-or-later**, so Opensidian's Rust code (watcher, snapshot
   history, index) can be reused instead of rewritten. Dependencies must be GPL-3.0-compatible; the MIT/Apache
   sources (Ariadne, Alcott, craft-libs, typst, hayagriva) all are.
6. **Scope creep.** Databases, kanban boards, canvases and plugins are **out of scope**. The test for any
   new feature: does it make writing simpler?
7. **Name.** "Feuillet" is a placeholder. Check that it's free on crates.io, Flathub and GitHub.

## 9. Related notes

- Desktop alternatives considered first: AppFlowy, AFFiNE, SiYuan, Anytype, Typora, MarkText, Nextcloud Text.
- Rust projects reviewed: [Ariadne](https://github.com/jennraeross/ariadne) (egui),
  [Alcott](https://github.com/jennraeross/alcott) (ratatui),
  [craft-libs](https://github.com/storytold/craft-libs),
  [Opensidian](https://github.com/jpzk/opensidian) (Tauri + CodeMirror, GPLv3).
- Docs source: [suitenumerique/docs](https://github.com/suitenumerique/docs) (built on BlockNote / Tiptap).
