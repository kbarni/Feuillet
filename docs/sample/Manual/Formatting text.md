---
title: Formatting text
tags: [manual, writing]
lang: en-GB
---

# Formatting text

*Part of the [[Feuillet manual]]. Next: [[Callouts and toggles]].*

Select some text and a toolbar appears above it. The keyboard does the same, as does typing the Markdown signs.

![The toolbar on selected text](attachments/toolbar.png){width=80%}

| Result            | Shortcut       | Or type                  |
|:------------------|:---------------|:-------------------------|
| **Bold**          | `Ctrl+B`       | `**bold**`               |
| *Italic*          | `Ctrl+I`       | `*italic*`               |
| <u>Underline</u>  | `Ctrl+U`       |                          |
| ~~Strikethrough~~ | `Ctrl+Shift+X` | `~~struck~~`             |
| ==Highlight==     | `Ctrl+Shift+H` | `==highlighted==`        |
| `Code`            | `Ctrl+E`       | a backquote on each side |

The signs disappear as soon as the text is formatted.

## Links to the web

Select text and press `Ctrl+K`, then give the address; or paste an address over the selected text; or type `[text](address)`. Here is one, to [the Feuillet project](https://github.com/kbarni/Feuillet). `Ctrl` and a click opens it in your browser.

For links between your own documents, see [[Links and wiki pages]].

## Paste

Text copied from a web page or a word processor keeps its headings, lists, tables and links, as clean blocks. `Ctrl+Shift+V` pastes only the text.

## Notes to self

To write something that is not for the reader (a date to check, a scene to rewrite), press `Ctrl+Shift+N` or choose *Note to self* in the `/` menu. Type the note, then `Enter`. Put the caret on a note to change it.

Notes are shown on the page only: they are in no export and don't count as words. In the file they are comments, `<!-- check this date -->`: anyone you send the `.md` file to can read them.

## See the Markdown

`Ctrl+/` shows the document as it is in the file, to read and copy. `Escape` returns to the page.

![The Markdown source of a page](attachments/source.png){width=80%}
