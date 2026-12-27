---
title: Feuillet
description: A quiet word processor for your computer. You write in blocks, and every document is a plain Markdown file in a folder of yours.
---

# A quiet word processor for your computer

You write in blocks, with no syntax in the way. Every document is a plain Markdown file in a folder of yours. No account, no server, no telemetry.

[Download](#download) [Read the manual](manual/) [♥ Support this project](https://ko-fi.com/kbarni)

![A document in Feuillet: a title, a callout, a checklist and a formula, with the other documents of the folder beside it.](theme)

---

## Open it, and write {#short}

- ![A new page with a title and a sentence. A slash has opened the menu of blocks.](card-page) **Nothing in the way** Just you and the page. Press `/` when you need more than words.
- ![The same document as the plain Markdown text of its file.](card-file) **Yours to keep** Plain files in your own folder, which open with or without Feuillet.
- ![A mind map: Leaves, with three ideas under it.](card-map) **From idea to outline** Sketch a mind map; one key turns it into the plan of your text.
- ![A formula in a text, and a citation of Student (1908).](card-science) **From notes to thesis** Linked notes, formulas, citations and numbered figures, all in one place.
- ![The palette lists the six formats to export to.](card-export) **Ready to hand in** Send it as Word, PDF, ODT, EPUB, LaTeX or a web page.
- ![An earlier version, with what was removed and added since then marked in red and green.](card-history) **Nothing to lose** It saves as you type, and yesterday's version is still there.
- ![The settings of the writing assistant: off until you give a server.](card-assistant) **Nobody watching** It works offline, without an account. AI helps only if you invite it.
- ![The menu to choose the language of the interface.](card-languages) **Speaks your language** Menus in seven languages, and spelling checked as you write.
{.closeups}

It is free, and runs on Linux, Windows and macOS, even in a terminal. [Get Feuillet](#download)

![A page written in Feuillet: a title, bold and highlighted words, a callout from the slash menu, a checklist and a formula. Then focus mode dims everything but the last paragraph.](write)

## Everything has a key {#keys key="Ctrl P"}

Press `Ctrl+P` and type a few letters: every command and every document is there, with its shortcut beside it. Type `/` for a menu of what a page can hold. If you know Markdown, type that; it turns into what it means as you go.

![The palette, filtered by the word export, lists the six export formats.](palette)

## Made for long and careful texts {#science key="@"}

Formulas are drawn as you type them in LaTeX. Tables have captions and merged cells. Figures, tables and equations number themselves, and the references to them follow. Citations come from your BibTeX file, in the style of your journal.

![An equation typed in LaTeX appears as a formula. Typing @stu offers the article by Student, and the citation reads Student (1908).](science)

## Think in a map, write on the page {#map key="Ctrl M"}

`Ctrl+M` turns the headings and lists of a document into a mind map. Put your ideas down with `Enter` and `Tab`, move whole branches, and press `Ctrl+M` again: the map is the outline of your text. There is nothing to convert, as both are the same file.

![A mind map is typed idea by idea, and one idea is moved to the top. Then the same document is shown as a page, with the ideas as its headings.](map)

## Notes that know each other {#wiki key="[["}

Two brackets link one document to another. Follow the link, and see from the other side which pages lead there. Rename or move a document, and Feuillet offers to update the links to it.

![Two brackets open a list of documents. The link is followed, the sidebar shows the pages that link back, and the palette opens a third document.](wiki)

## Your words, in a plain file {#files key="Ctrl /"}

What you write is kept as Markdown, a text format that any editor can open, in a folder that Git or a synchronised drive can keep. Its pictures are in a folder next to it.

This page is made the same way. [See its Markdown](#source), then come back.

## Go back to any day {#history key="Ctrl Shift Y"}

Feuillet saves as you type, and never leaves half a file. Earlier versions stay on your computer, to compare and restore. If another program changes the document you have open, its changes are merged with yours.

![The version history shows what was added and removed since yesterday.](history)

## Six themes {#themes key="Ctrl ,"}

Choose one, and this site takes it too.

![Feuillet in the chosen theme](themes)

## Download Feuillet VERSION {#download}

| System  | Package | Runs on |
|:--------|:--------|:--------|
| Linux   | [Debian and Ubuntu](https://github.com/kbarni/Feuillet/releases/download/vVERSION/feuillet_VERSION-1_amd64.deb) | Ubuntu 24.04, Debian 13 or later |
|         | [AppImage](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-x86_64.AppImage) | The same, or Fedora 40; nothing to install |
|         | [Flatpak](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-x86_64.flatpak) | Any distribution |
| Windows | [Installer](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-x86_64-setup.exe) | Windows 10 and 11 |
| macOS   | [Disk image](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-universal.dmg) | macOS 11 or later, Apple silicon and Intel |

Linux and Windows need a 64-bit (x86) processor. Each package also has the terminal editor and the command-line tool. [All releases and checksums](https://github.com/kbarni/Feuillet/releases)

The packages carry no paid certificate, so two systems stop the first start. On Windows, choose *More info*, then *Run anyway*. On macOS, open *System Settings*, then *Privacy & Security*, and choose *Open Anyway*.

## Who makes it {#author}

Feuillet began as a hobby project, built for its author's own professional writing after more than twenty years in research and higher education. It is free software: [the code](https://github.com/kbarni/Feuillet) is open, under the GPL.
