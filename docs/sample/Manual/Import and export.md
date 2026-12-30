---
title: Import and export
tags: [manual, files]
lang: en-GB
---

# Import and export

*Part of the [[Feuillet manual]]. Next: [[Writing assistant]].*

These commands are in the palette: press `Ctrl+P` and type *export* or *import*.

## Export

| Format                | Good for                          |
|:----------------------|:----------------------------------|
| PDF                   | Printing, and reading everywhere  |
| Word (`.docx`)        | Working with people who use Word  |
| OpenDocument (`.odt`) | LibreOffice                       |
| E-book (`.epub`)      | Reading on a phone or an e-reader |
| Web page (`.html`)    | A site or a message               |
| LaTeX (`.tex`)        | Journals that ask for it          |

Pictures are copied into the file, except in LaTeX, which refers to them. Tables and figures are numbered, and the citations are set in the document's style with the list of works. The document itself is not changed.

You can go on writing during an export: it contains the document as it was when you asked for it.

> [!note] Links to other pages
> An export holds one document, or several that you put together (see below). Links to other pages of the wiki come out as plain text.

## Print

*Print…*, in the palette, prints the document as its PDF export looks. On Linux your desktop's print window opens; on Windows and macOS the PDF opens in your viewer, and you print it from there.

## Books and stories

*Lay out exports as a book, or as a report again*, in the palette, is for novels and stories. Paragraphs have an indented first line and no space between them, a divider (`---`) becomes a centred `* * *`, and each heading of level 1 starts a chapter on a new page. The page in Feuillet stays the same. The choice is the property `layout: book` of the document, so it goes with the file.

A book with a `title` starts with a title page: the title, the `subtitle` and the `author`. The property `title-page: false` leaves it out. *Put a table of contents in exports as a book, or take it out*, in the palette, lists the headings of levels 1 and 2 after it; it is the property `toc: true`. Word asks to update the contents when it opens the file: answer yes, and the page numbers appear. LibreOffice shows them at once in an OpenDocument file; in a Word file, right-click the contents and choose *Update Index*.

In Word and LibreOffice, change the styles *Book Text*, *Book First Paragraph*, *Book Scene Break* and *Heading 1* to restyle the whole book at once.

## Manuscripts for publishers

*Lay out exports as a manuscript for publishers, or as a report again*, in the palette, gives the plain pages most publishers and magazines ask for: 12-point Times, double spacing, wide margins, and the author, the title and the page number at the top of each page. The first page has your name and address, about how many words the text has, the title and the author. Write the name and address in the property `contact`, one line each. A scene break is a centred `#`. The choice is the property `layout: manuscript`.

## A book in several files

Keep each chapter in a document of its own, and make one more for the book, with a line for each chapter:

```
![[Chapter 1]]

![[Chapter 2]]
```

Exports of the book, and *Print…*, have the text of each document in place of its line, with its pictures and footnotes. The chapters are read from their files, and none of the files changes. The properties are those of the book; those of the chapters are left out. Start each chapter with a heading of level 1. A chapter can be made of several files too. This works in every layout. Feuillet says so when it can't find a document.

## Import

*Import a document (.docx, .odt, .html)…* makes a new Markdown document in the library, with its pictures in `attachments`. The original is not changed. Feuillet tells you what it could not bring in.
