---
title: Writing in blocks
tags: [manual, writing]
lang: en-GB
---

# Writing in blocks

*Part of the [[Feuillet manual]]. Next: [[Formatting text]].*

A page is a stack of [[Glossary#^block|blocks]]: a paragraph, a heading, an item of a list, a table, a picture. You can change the kind of a block, or move it, without retyping it.

## Add a block

There are three ways, and all give the same result.

- Type `/` and choose from the menu. Go on typing to filter it: `/tab` finds *Table*.
- Type its Markdown shortcut at the start of a line.
- Run a command, such as *Turn into heading 1*, from the palette (`Ctrl+P`) or with its shortcut.

![The menu that opens when you type a slash](attachments/slash-menu.png){width=80%}

The shortcuts to type at the start of a line, each followed by a space:

| Type           | You get                 |
|:---------------|:------------------------|
| `#` `##` `###` | A heading, level 1 to 3 |
| `-`            | A bulleted list         |
| `1.`           | A numbered list         |
| `[]`           | A checklist             |
| `>`            | A quote                 |
| `[!tip]`       | A callout               |

Three more need no space: `---` makes a divider, and three backquotes or `$$`, then `Enter`, start a code block or a formula.

## Lists

- `Tab` puts an item one level deeper,
  - like this one,
- and `Shift+Tab` brings it back.

1. Numbered items count themselves.
2. Move one, and the numbers follow.

- [x] A checklist item is done with a click on its box,
- [ ] or with `Ctrl+Enter`.

> A quote stands apart from the text around it.

`Shift+Enter` starts a new line in the same block.

## Move and copy blocks

`Alt+↑` and `Alt+↓` move a block past its neighbours. With `Shift` as well, the whole section moves: the heading and all below it. `Ctrl+Shift+D` duplicates a block and `Ctrl+Shift+K` deletes it.

With the mouse, point at a block: six dots appear in the margin. Drag them to move the block, or click them for its menu, which has the same actions, *Turn into* and *Copy link to this block*.

> [!tip] Reorganise a long page from its outline
> `Ctrl+Shift+O` shows the headings. Drag one, or press `Alt+↑` on it, and its whole section moves. See [[Finding things#The outline]].

`Ctrl+Z` undoes and `Ctrl+Shift+Z` redoes, moves included.
