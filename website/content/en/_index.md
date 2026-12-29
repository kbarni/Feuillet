---
title: Feuillet
description: A quiet word processor for your computer. You write in blocks, and every document is a plain Markdown file in a folder of yours.
---

# A quiet word processor for your computer

You write in blocks, with no syntax in the way. Every document is a plain Markdown file in a folder of yours. No account, no server, no telemetry.

[Download](#download) [Read the manual](manual/) [♥ Support this project](https://ko-fi.com/kbarni)

![A document in Feuillet: a title, a callout, a checklist and a formula, with the other documents of the folder beside it.](theme)

---

Feuillet started as a hobby project, for my own professional writing. It isn't a clone of another app: I shaped it from more than twenty years in research and higher education. The aim was a simple, intuitive word processor that gets out of the way and lets you concentrate on your text.

Think of it as a Markdown editor on steroids: at ease with long texts and academic writing, and just as good for simple notes or a wiki. It is free software: [the code](https://github.com/kbarni/Feuillet) is open, under the GPL.

## What will you write? {#uses}

- ![A story in Feuillet. Focus mode dims all but the paragraph being written, a note to self is added in it, and the quotation marks curl as they are typed.](prose)

  ### Stories and books {#prose}

  Only the sentence you are writing, and nothing to click.

  - Focus mode (`F8`) and typewriter mode
  - A word goal for the text, and one for the day
  - Notes to self, which are never exported
  - The right quotation marks for each language
  - A mind map for the plan
  - Export laid out as a book, to PDF, Word or EPUB

- ![An equation typed in LaTeX appears as a formula. Typing @stu offers the article by Student, and the citation reads Student (1908). A reference to the table gets its number.](science)

  ### Scientific writing {#science}

  For articles, theses and lecture notes.

  - Formulas in LaTeX, drawn as you type
  - Citations from your BibTeX file, in the style of your journal
  - Figures, tables and equations that number themselves, and references that follow
  - Tables with captions and merged cells
  - Footnotes, and code in colour
  - Export to LaTeX, PDF and Word

- ![Two brackets open a list of documents. The link is followed, the sidebar shows the pages that link back, and the palette opens a third document.](wiki)

  ### Notes and wiki {#wiki}

  A folder of notes that know each other.

  - Links between pages: type `[[`
  - Backlinks, to see which pages lead here
  - Links that follow when you rename or move a page
  - Search in the whole folder
  - Tags and other properties
  - Checklists, callouts and folding sections

- ![A table is chosen in the slash menu and filled with the keyboard. Then the palette lists the formats to export to.](report)

  ### Reports and everyday documents {#reports}

  Letters, minutes, coursework: what you would open a word processor for.

  - Opens Word, OpenDocument and web pages
  - Export to Word, OpenDocument and PDF
  - Tables, pictures and callouts from the `/` menu
  - Spelling checked as you write, and grammar in English
  - Earlier versions, to compare and restore
  - A writing assistant to correct or translate, off until you set it up
{.uses}

## Open it, and write {#short key="/"}

Type `/` when you need more than words: a menu lists all that a page can hold. If you know Markdown, type that; it turns into what it means as you go.

It is free, and runs on Linux, Windows and macOS, even in a terminal. It works offline, with menus in seven languages. [Get Feuillet](#download)

![A page written in Feuillet: a title, bold and highlighted words, a callout from the slash menu, a checklist and a formula. Then focus mode dims everything but the last paragraph.](write)

## Everything has a key {#keys key="Ctrl P"}

Press `Ctrl+P` and type a few letters: every command and every document is there, with its shortcut beside it.

![The palette, filtered by the word export, lists the six export formats.](palette)

## Think in a map, write on the page {#map key="Ctrl M"}

`Ctrl+M` turns the headings and lists of a document into a mind map. Put your ideas down with `Enter` and `Tab`, move whole branches, and press `Ctrl+M` again: the map is the outline of your text. There is nothing to convert, as both are the same file.

![A mind map is typed idea by idea, and one idea is moved to the top. Then the same document is shown as a page, with the ideas as its headings.](map)

## Your words, in a plain file {#files key="Ctrl /"}

What you write is kept as Markdown, a text format that any editor can open, in a folder that Git or a synchronised drive can keep. Its pictures are in a folder next to it.

This page is made the same way. [See its Markdown](#source), then come back.

## Go back to any day {#history key="Ctrl Shift Y"}

Feuillet saves as you type, and never leaves half a file. Earlier versions stay on your computer, to compare and restore. If another program changes the document you have open, its changes are merged with yours.

![The version history shows what was added and removed since yesterday.](history)

## Six themes {#themes key="Ctrl ,"}

Choose one, and this site takes it too.

![Feuillet in the chosen theme](themes)

## Download Feuillet {#download}

| System  | Package | Runs on |
|:--------|:--------|:--------|
| Linux   | [Debian and Ubuntu](https://github.com/kbarni/Feuillet/releases/latest/download/feuillet_amd64.deb) | Ubuntu 24.04, Debian 13 or later |
|         | [AppImage](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64.AppImage) | The same, or Fedora 40; nothing to install |
|         | [Flatpak](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64.flatpak) | Any distribution |
| Windows | [Installer](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64-setup.exe) | Windows 10 and 11 |
| macOS   | [Disk image](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-universal.dmg) | macOS 11 or later, Apple silicon and Intel |

Linux and Windows need a 64-bit (x86) processor. Each package also has the terminal editor and the command-line tool. [All releases and checksums](https://github.com/kbarni/Feuillet/releases)

The packages carry no paid certificate, so two systems stop the first start. On Windows, choose *More info*, then *Run anyway*. On macOS, open *System Settings*, then *Privacy & Security*, and choose *Open Anyway*.
