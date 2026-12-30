---
title: Organising the library
tags: [manual, wiki]
lang: en-GB
---

# Organising the library

*Part of the [[Feuillet manual]]. Next: [[Finding things]].*

The library is an ordinary folder of your computer. `Ctrl+Shift+E` shows its documents in the sidebar, and what you do there is done to the files.

![The Folder tab of the sidebar](attachments/library.png){width=80%}

## Folders

Folders help to keep subjects apart, but links don't depend on them: this manual is in a folder of its own, and still links to [[A tour of Feuillet]], outside it.

To make a folder, move a document to it: run *Move the document or folder to another folder…* and type a new name. Folders with no document in them are not shown.

## Rename and move

- `F2` renames the open document, or the row chosen in the sidebar.
- To move a document or a folder, drag it to another folder, or use its menu (right click).
- `Delete`, in the sidebar, sends it to your system's trash.

If other pages link to what you renamed or moved, Feuillet asks: *Update the links* or *Leave them*. Only the names in the links change. The pictures, and the earlier versions, follow the document.

> [!warning] Rename in Feuillet
> If you rename a file with another program, the links to it are not updated, and its version history starts again.

## Templates

A template is an ordinary document in the folder *Templates* of the library. *Save a copy as a template*, in the palette, puts one there, and *New document from a template…* makes a document from it, after asking for its name.

In a template, `{{title}}`, `{{date}}` and `{{time}}` stand for the name of the new document, the day (`2026-12-30`) and the time. They work in the properties too.

## Favourites and recent documents

*Add the document to favourites or remove it* puts a page at the top of the sidebar, a good place for the start page of a wiki. The documents opened last are listed below the favourites.

## Several libraries

One library is shown at a time. `Ctrl+O` opens another; those used before are in the menu under the library's name, and in the palette. Links and search stay inside one library.

## Other programs

The files are plain Markdown, so other editors can open them, and Git or a synchronised folder can keep them. The links are written as in Obsidian. See [[Saving and earlier versions#Changes by other programs]].
