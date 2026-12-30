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
> An export holds one document. Its links to other pages of the wiki come out as plain text.

## Print

*Print…*, in the palette, prints the document as its PDF export looks. On Linux your desktop's print window opens; on Windows and macOS the PDF opens in your viewer, and you print it from there.

## Books and stories

*Lay out exports as a book, or as a report again*, in the palette, is for novels and stories. Paragraphs have an indented first line and no space between them, a divider (`---`) becomes a centred `* * *`, and each heading of level 1 starts a chapter on a new page. The page in Feuillet stays the same. The choice is the property `layout: book` of the document, so it goes with the file.

In Word and LibreOffice, change the styles *Book Text*, *Book First Paragraph*, *Book Scene Break* and *Heading 1* to restyle the whole book at once.

## Import

*Import a document (.docx, .odt, .html)…* makes a new Markdown document in the library, with its pictures in `attachments`. The original is not changed. Feuillet tells you what it could not bring in.
