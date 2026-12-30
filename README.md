# Feuillet [kbarni.github.io/Feuillet](https://kbarni.github.io/Feuillet/)

A quiet word processor for your computer. You write in blocks, as in an online document editor, and every document
is a plain Markdown file in a folder of yours. No account, no server, no telemetry.

![Feuillet with a document that has a callout, a checklist, a formula, a table and a figure](docs/screenshot.png)

The document above is in [docs/sample](docs/sample): open that folder in Feuillet to try things out. It also has a whole scientific article, with its equations, figures and tables: *The probable error of a mean*, by Student (1908). The [user manual](docs/sample/Manual/Feuillet%20manual.md) is there too, made as a wiki of linked pages.

**Feuillet** began as a hobby project, built mainly to serve my own professional writing needs. Rather than cloning 
an existing app, it's designed around my 20+ years of experience in research and higher education. It is well suited 
to long-form, academic, and scientific writing, as well as simple note-taking and wiki building.

## What it does

**Writing**
- Headings, lists, checklists, quotes, callouts and toggles, from the `/` menu, the toolbar on selected text, or
  Markdown shortcuts such as `# ` and `- `.
- Every command is in the palette (`Ctrl+P`) with its shortcut; everything works from the keyboard.
- Mind map (`Ctrl+M`): the headings and lists of a document as a map, to put ideas in order before writing. It is the
  same Markdown file, so the map is already the outline of the text.
- Focus mode (`F8`), typewriter mode (`Shift+F8`), zoom (`Ctrl++`, `Ctrl+-`), word goals for a document or for each day, six themes.
- Notes to self in the text (`Ctrl+Shift+N`), which are never exported.
- A book layout (`layout: book`) for novels and stories: indented paragraphs, scene breaks, chapters on new pages, a title page and a table of contents, in every export.
- A manuscript layout (`layout: manuscript`), as publishers ask for: double spacing, with the author, the title and the number on each page.
- A book in several files: a line `![[Chapter 1]]` stands for that document in exports.
- Spelling with your system's Hunspell dictionaries, and typography while you type: the quotes of each
  language, French spaces and dashes, arrows if you want them.
- Grammar in English documents, checked on your computer with the rules of [Harper](https://github.com/Automattic/harper).
  `F7` goes to the next mistake and `Ctrl+.` corrects it.
- An interface in English, French, German, Spanish, Italian, Dutch and Brazilian Portuguese: your system's language,
  or the one you choose in the settings.

**Science**
- Formulas in LaTeX, tables (with merged cells), pictures with captions, code with syntax colours, footnotes.
- Numbered figures, tables and equations, with references that follow them (`@fig:growth` shows as “Fig. 1”).
- Citations from a BibTeX file, completed as you type and set in a CSL style, in the editor and when you export.

**Your files**
- One folder is your library, with links between documents (`[[Field notes]]`), backlinks, and search everywhere.
- Documents and folders can be renamed, moved (also by dragging them in the sidebar) and sent to the trash. The moved
  documents keep their pictures, links and earlier versions, and Feuillet offers to update the links to them.
- Saved as you type, never leaving half a file. Earlier versions are kept, and can be compared and restored.
- When another program changes the open document, its changes are merged with yours. If you both changed the same
  paragraph, Feuillet shows the differences and asks.
- Import from Word, ODT and HTML; export to Word, PDF, ODT, HTML, EPUB and LaTeX.

**A writing assistant, if you want one.** It is off until you set up a server with an OpenAI-compatible API, on your
computer or elsewhere. It corrects, reformulates, develops an idea, translates to the language you name, makes the
change you describe in your own words, answers questions about the document, or gives feedback on it. It changes
nothing before you accept, all of its suggestions or only those you choose.

## Install

Packages for Linux (Debian/Ubuntu, AppImage, Flatpak), Windows and macOS are on the
[releases page](https://github.com/kbarni/Feuillet/releases). They aren't signed, so Windows and macOS warn at the
first start: [what to do](packaging/README.md#not-signed-yet). A release can be behind what this page describes.

To build it yourself, with Rust 1.99 or later:

```sh
git clone https://github.com/kbarni/Feuillet.git
cd Feuillet
cargo run --release -p feuillet-gui -- docs/sample
```

## Three programs

| Program | What it is |
|---|---|
| `feuillet` | The desktop app |
| `feuillet-tui` | The same editor in a terminal, also over SSH; pictures are shown as frames in their proportions |
| `feuillet-cli` | Reads, edits and exports documents from scripts, and serves a library to AI agents over MCP; read-only for them unless you start it with `--allow-write` |

```sh
feuillet ~/Notes
feuillet-tui ~/Notes
feuillet-cli --library ~/Notes list
```

Every package has all three. The AppImage starts the desktop app; add `--tui` or `--cli` as its first option for the
others. [How to start them on each system](packaging/README.md#packages-and-releases).

## Your privacy

Feuillet uses the network only to show pictures that a document takes from the web, for links you follow, to ask GitHub at
startup whether there is a new version (you can turn this off in the settings), and for the writing assistant once you have
set it up. [PRIVACY.md](PRIVACY.md) says what is stored, where, and how to delete it.

## Working on Feuillet

The code is a Cargo workspace: the document model in `crates/core`, Markdown in `crates/md`, files in `crates/store`,
and the three programs in `crates/gui`, `crates/tui` and `crates/cli`. [CLAUDE.md](CLAUDE.md) has the rules every change
follows, for people and AI agents alike, and [packaging/README.md](packaging/README.md) explains how releases are made.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Licence

[GPL-3.0-or-later](LICENSE). Fonts, icons and adapted code are listed in [ATTRIBUTION.md](ATTRIBUTION.md).
