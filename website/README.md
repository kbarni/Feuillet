# The website

Two pages, the presentation and the manual, built with [Hugo](https://gohugo.io) (0.173 or later, no theme and no
other tool). `.github/workflows/website.yml` publishes it on GitHub Pages when `main` changes.

```sh
hugo server --source website
```

| To change | Edit |
|---|---|
| The main page | `content/en/_index.md`; its first `---` is where the mustard cover ends |
| The manual | `content/en/manual.md`; when the app changes, `docs/sample/Manual` too |
| The other languages | the same files in `content/fr` and `content/de`: change them together. Commands are named as in the app (`crates/core/src/i18n/*.po`) |
| Words of the menus and buttons | `i18n/en.yaml`, `fr.yaml` and `de.yaml` |
| The download links | nothing at a release: they lead to the latest one, whose packages always have the same names |

## Design

The site follows the app: quiet pages, a key for everything, plain files.

- **Two colours come from the icon.** Mustard is the cover, the keys and the frame of the chosen theme; black is its ink. The rest is
  the app's theme (`crates/gui/src/theme/colours.rs`, copied in `assets/css/site.css`).
- **Two typefaces, as in the app.** What is written is in Source Serif, large titles in its light display cut; what is
  operated (menus, buttons, keys) is in Inter.
- **One vertical axis**, `--axis`, below the cover. Text and pictures are right of it. Left of it is the margin: the keys of a section
  (`## Title {#id key="Ctrl P"}`), those a film is pressing, or the manual's contents.
- **Each page is one Markdown file**, and `Ctrl+/` shows it. Don't add what Markdown can't say.
- No cards, shadows, or movement other than the films.
- **The uses come first**, after the cover and a few words on the project: a list marked `{.uses}` in `_index.md`. Each
  item is a film, a title, a line and about six features. They are slides, turned by their titles or
  sideways, and by themselves every few seconds, unless the pointer is over them or a film is paused.

## Pictures and films

They are the real app, driven by a program, so they can be made again when it changes:

```sh
cargo run --release -p feuillet-gui --example site_shots -- website/assets/shots/en
```

A name after the folder makes only that one (`palette`, or `write-dark` for one theme). Only `terminal.webp` is made
by hand. `![What it shows](palette)` puts a picture or a film
in a page, in the light and the dark theme; `![…](themes)` is the choice of themes.

## Adding a language

1. In `hugo.yaml`, copy the `en` block under `languages` with the new code, label, locale, `contentDir` and `weight`.
2. Copy `content/en` to `content/es` (for Spanish) and translate it. Leave the `{#…}` of the headings as they are: links use them.
3. Copy `i18n/en.yaml` to `i18n/es.yaml` and translate it.
4. If you like, make the pictures in that language: `FEUILLET_SHOT_LANGUAGE=es`, with `website/assets/shots/es` as the
   folder. Without them, the English ones are shown.

The language menu appears by itself as soon as there are two.
