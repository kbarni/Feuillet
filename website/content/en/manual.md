---
title: The Feuillet manual
description: How to use Feuillet, from the first page to a wiki of your own.
---

Press `Ctrl+P` and type what you want to do: Feuillet lists the commands that fit, with their shortcuts. The rest of this page is for when you want to know more.

This manual describes Feuillet 1.7, with the names of the English interface. On a Mac, `Ctrl` is the Command key. The same text comes as a [wiki of linked pages](https://github.com/kbarni/Feuillet/tree/main/docs/sample), to open in Feuillet and practise on.

## Start {#part-start}

### First steps {#first-steps}

#### Choose a folder {#first-steps-choose-a-folder}

Feuillet keeps your documents as plain Markdown files in a folder of your choice, the [library](#glossary). There is no account and no server. Press `Ctrl+O` to choose the folder, or to change to another one. The folders you used before are in the menu under the library's name, at the top of the sidebar.

#### Write your first page {#first-steps-write-your-first-page}

1. Press `Ctrl+N`. A document named *Untitled* opens, at the top of the library.
2. Type `#` and a space, then a title, then `Enter`.
3. Write. Type `/` on a new line to see what else a page can hold.
4. Press `F2` to give the document its name.

You don't have to save: Feuillet does it half a second after your last keystroke, and the status bar at the bottom says *Saved*. More in [Saving and earlier versions](#saving-and-earlier-versions).

#### Find any command {#first-steps-find-any-command}

Press `Ctrl+P` and type a few letters of what you want. This is the [palette](#glossary): it lists every command, with its shortcut, and every document of the library. If you remember one shortcut, remember this one.

![The palette, filtered by a word](palette)

#### Know the window {#first-steps-know-the-window}

- **The sidebar**, on the left, has four tabs: *Folder*, *Outline*, *Search* and *Properties*. `F9` shows or hides it.
- **Round buttons**, at the bottom of the strip on the left, open the palette, the settings, this manual (`F1`) and *About Feuillet*. The manual opens as a folder of its own, a copy in which you can try things; to go back to yours, choose it in the palette (`Ctrl+P`).
- **The page** is in the middle.
- **The status bar**, at the bottom, tells whether the document is saved and counts its words and characters. With text selected, it counts the selection too. On the right are the document's language and the zoom.

#### Make it yours {#first-steps-make-it-yours}

`Ctrl+,` opens the settings: the theme, the fonts, the language of the interface, spelling, typography and the [Writing assistant](#writing-assistant). A change applies at once.

![The settings](settings)

## Write {#part-write}

### Writing in blocks {#writing-in-blocks}

A page is a stack of [blocks](#glossary): a paragraph, a heading, an item of a list, a table, a picture. You can change the kind of a block, or move it, without retyping it.

#### Add a block {#writing-in-blocks-add-a-block}

There are three ways, and all give the same result.

- Type `/` and choose from the menu. Go on typing to filter it: `/tab` finds *Table*.
- Type its Markdown shortcut at the start of a line.
- Run a command, such as *Turn into heading 1*, from the palette (`Ctrl+P`) or with its shortcut.

![The menu that opens when you type a slash](slash)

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

#### Lists {#writing-in-blocks-lists}

- `Tab` puts an item one level deeper,
  - like this one,
- and `Shift+Tab` brings it back.

1. Numbered items count themselves.
2. Move one, and the numbers follow.

- [x] A checklist item is done with a click on its box,
- [ ] or with `Ctrl+Enter`.

> A quote stands apart from the text around it.

`Shift+Enter` starts a new line in the same block.

#### Move and copy blocks {#writing-in-blocks-move-and-copy-blocks}

`Alt+↑` and `Alt+↓` move a block past its neighbours. With `Shift` as well, the whole section moves: the heading and all below it. `Ctrl+Shift+D` duplicates a block and `Ctrl+Shift+K` deletes it.

With the mouse, point at a block: six dots appear in the margin. Drag them to move the block, or click them for its menu, which has the same actions, *Turn into* and *Copy link to this block*.

> [!tip] Reorganise a long page from its outline
> `Ctrl+Shift+O` shows the headings. Drag one, or press `Alt+↑` on it, and its whole section moves. See [The outline](#finding-things-the-outline).

`Ctrl+Z` undoes and `Ctrl+Shift+Z` redoes, moves included.

### Mind map {#mind-map}

`Ctrl+M` shows the document as a map: the title on the left, its headings and lists branching to the right. Press `Ctrl+M` again, or `Esc`, for the page. Nothing is converted: the map and the page are two views of the same file, so a finished map is the outline of your text.

![A mind map, and the page it is](map)

#### Put your ideas down {#mind-map-put-your-ideas-down}

1. Create a document (`Ctrl+N`) and press `Ctrl+M`.
2. Type the main idea.
3. `Tab` adds an idea under it, `Enter` adds one beside it.

In an empty idea, `Tab` puts it under the one above and `Enter` moves it out. `Backspace` removes it.

#### Lists and checkboxes {#mind-map-lists-and-checkboxes}

Ideas are headings at first, and list items below the third level. `Ctrl+Shift+9` turns an idea into a checkbox, `Ctrl+Shift+8` into a list item; those you add after it are the same. `Ctrl+Alt+1` makes it a heading again.

#### Put them in order {#mind-map-put-them-in-order}

- Drag an idea onto another to put it there, with everything under it.
- `Alt+↑` and `Alt+↓` move it among its neighbours.
- `Alt+Shift+→` puts it under the idea above, `Alt+Shift+←` moves it out.

`Ctrl+Z` undoes any of these.

#### Then write {#mind-map-then-write}

The text you write under a heading shows as two grey lines on its card, and moves with it. Such a heading can't become a list item, which has no room for the text.

Drag the background to move around, and hold `Ctrl` with the wheel to zoom.

### Formatting text {#formatting-text}

Select some text and a toolbar appears above it. The keyboard does the same, as does typing the Markdown signs.

![The toolbar on selected text](toolbar)

| Result            | Shortcut       | Or type                  |
|:------------------|:---------------|:-------------------------|
| **Bold**          | `Ctrl+B`       | `**bold**`               |
| *Italic*          | `Ctrl+I`       | `*italic*`               |
| <u>Underline</u>  | `Ctrl+U`       |                          |
| ~~Strikethrough~~ | `Ctrl+Shift+X` | `~~struck~~`             |
| ==Highlight==     | `Ctrl+Shift+H` | `==highlighted==`        |
| `Code`            | `Ctrl+E`       | a backquote on each side |

The signs disappear as soon as the text is formatted.

#### Links to the web {#formatting-text-links-to-the-web}

Select text and press `Ctrl+K`, then give the address; or paste an address over the selected text; or type `[text](address)`. `Ctrl` and a click opens the link in your browser.

For links between your own documents, see [Links and wiki pages](#links-and-wiki-pages).

#### Paste {#formatting-text-paste}

Text copied from a web page or a word processor keeps its headings, lists, tables and links, as clean blocks. `Ctrl+Shift+V` pastes only the text.

#### Notes to self {#formatting-text-notes-to-self}

To write something that is not for the reader (a date to check, a scene to rewrite), press `Ctrl+Shift+N` or choose *Note to self* in the `/` menu. Type the note, then `Enter`. Put the caret on a note to change it.

Notes are shown on the page only: they are in no export and don't count as words. In the file they are comments, `<!-- check this date -->`: anyone you send the `.md` file to can read them.

#### See the Markdown {#formatting-text-see-the-markdown}

`Ctrl+/` shows the document as it is in the file, to read and copy. `Escape` returns to the page.

![The Markdown source of a page](source)

### Callouts and toggles {#callouts-and-toggles}

#### Callouts {#callouts-and-toggles-callouts}

A callout is a box that stands out from the text. Type `[!tip]` and a space at the start of a line, choose *Callout* in the `/` menu, or run *Put in a callout* on blocks you have selected.

> [!note] Note
> A remark beside the text.

> [!tip] Tip
> Something that saves time.

> [!warning] Warning
> Something to be careful about.

> [!question] Question
> Something still open.

There are ten kinds: note, info, tip, warning, danger, success, question, quote, example and abstract. *Change the kind of callout…*, in the palette, turns one into another.

A callout can hold several blocks:

> [!example] Before you share a page
> - [ ] The links lead somewhere
> - [ ] The pictures have captions
>
> The last paragraph is in the box too. *Take out of the callout* removes the box and keeps its content.

#### Toggles {#callouts-and-toggles-toggles}

A toggle is a callout that folds. Type `[!note]-` and a space, or choose *Toggle* in the `/` menu. `Ctrl+Shift+T`, or a click on its arrow, folds and unfolds it.

> [!question]- What is it good for? Unfold to read the answer
> Details that not every reader needs: a proof, a long list, the answer to an exercise.

Folding a toggle on screen doesn't change the file. In the file, a `-` after the kind means that the toggle opens folded, and a `+` that it opens unfolded.

### Tables and pictures {#tables-and-pictures}

#### Tables {#tables-and-pictures-tables}

Type `/table`. `Tab` goes to the next cell, and in the last one it adds a row. `Enter` goes down a row, and out of the table from the last one.

| Plot  | Leaves | Height (cm) |
|:------|-------:|------------:|
| North | 12     | 31.5        |
| South | 17     | 42.0        |

Point at a table and click the three dots above it, or run *Table options…*, to add, move or delete rows and columns, sort, align, or write the caption and label. `Alt+Shift+←` and `Alt+Shift+→` move a column. You can also paste cells copied from a spreadsheet.

#### Merged cells {#tables-and-pictures-merged-cells}

Select several cells and run *Merge the selected cells*; *Split the merged cell* undoes it.

#### Pictures {#tables-and-pictures-pictures}

Type `/image`, drop a file on the page, or paste a picture. Feuillet copies it to the folder `attachments`, next to the document.

Type the caption right under the picture. *Image properties…* sets its width, alignment and label.

#### Refer to them {#tables-and-pictures-refer-to-them}

Give a table or a picture a label and it gets a number. Then type `@` and choose it from the list: the page shows “Table 1” or “Fig. 2”. If you add a table before the others, every number follows. `Ctrl` and a click on a reference goes to its target.

### Formulas, code and citations {#formulas-code-and-citations}

#### Formulas {#formulas-code-and-citations-formulas}

Formulas are written in LaTeX. For one in the line, such as $s / \sqrt{n}$, press `Ctrl+Shift+M` or type it between two `$`. For one on its own line, choose *Formula* in the `/` menu.

$$ t = \frac{\bar{x} - \mu}{s / \sqrt{n}} $$

You see the source only while the caret is in the formula. Type `\` for a list of commands; a mistake is underlined and explained. *Equation label…* gives the formula a number, to refer to it in the text as “Eq. 1”.

#### Code {#formulas-code-and-citations-code}

Type three backquotes and `Enter`. *Change the language of the code…* sets the colours, and *Copy the code block* copies it.

```python
def t(mean, mu, s, n):
    """Student's t for one sample."""
    return (mean - mu) / (s / n ** 0.5)
```

`Ctrl+Enter` leaves the block.

#### Footnotes {#formulas-code-and-citations-footnotes}

Choose *Footnote* in the `/` menu. A click on its number opens the note for editing. *Delete unused footnotes* removes the notes that nothing refers to.

#### Citations {#formulas-code-and-citations-citations}

The sources are in a BibTeX file, in the library. *Insert citation…* asks for this file the first time, then lists its works; after that, typing `@` lists them too.

The file is named in the property `bibliography`, and the style in `csl`: `apa`, `ieee`, `nature`, `chicago-author-date` and many others are built in. See [Document properties](#document-properties). The list of the works cited is added when you [export](#import-and-export) the document.

### Spelling and typography {#spelling-and-typography}

#### Spelling and grammar {#spelling-and-typography-spelling-and-grammar}

Mistakes are underlined as you write. `F7` goes to the next one and `Ctrl+.` offers corrections, or adds the word to your dictionary.

Feuillet uses the Hunspell dictionaries installed on your computer. The words you added are in the settings (`Ctrl+,`), under *Spelling*, where you can remove them.

Grammar is checked in English documents only. All of this happens on your computer; nothing is sent.

> [!tip] Tell each document its language
> The property `lang` (`en`, `en-GB`, `fr`…) decides which dictionary is used. See [Properties Feuillet uses](#document-properties-properties-feuillet-uses). The language of the interface is a separate setting.

#### Typography {#spelling-and-typography-typography}

While you type, Feuillet puts the signs of good typography in place of those of the keyboard:

- `"word"` gets the quotation marks of the document's language: “word” in English, « mot » in French, „Wort“ in German, „szó” in Hungarian… The settings can also give every document the same style,
- the apostrophe becomes ’,
- if you turn it on, `->`, `<-`, `<->`, `=>` and `<=>` become the arrows →, ←, ↔, ⇒ and ⇔.

In a document in French, also:

- no-break spaces before `: ; ! ?` and inside « »,
- three dots become …, and two or three hyphens a dash.

Code, formulas and links are left alone.

Each rule can be turned off in the settings, under *Typography*. `Ctrl+Z` right after a change takes back only that change.

### Concentration and goals {#concentration-and-goals}

#### A quiet page {#concentration-and-goals-a-quiet-page}

- **Focus mode** (`F8`) dims everything but the block you are writing.
- **Typewriter mode** (`Shift+F8`) keeps the line you are writing in the middle of the window.
- **`F9`** hides the sidebar.
- **Zoom** (`Ctrl++`, `Ctrl+-`) shows the document larger or smaller, and `Ctrl+0` in its normal size. The status bar shows the zoom; click it to go back to 100 %. The file and its exports don't change.

![Focus mode: only the current block stands out](focus)

#### A goal for a document {#concentration-and-goals-a-goal-for-a-document}

*Set a word goal…*, in the palette, sets how many words the document should have. The status bar shows how far you are. The goal is the property `word-goal` of the document, so it goes with the file.

#### A goal for each day {#concentration-and-goals-a-goal-for-each-day}

*Set a daily goal…* counts the words you write today in all your documents, less those you delete. It is off until you set it, and Feuillet keeps no record of earlier days.

## Build a wiki {#part-build-a-wiki}

### Links and wiki pages {#links-and-wiki-pages}

A wiki is a set of pages that link to each other. In Feuillet, every document of the [library](#glossary) can be a page: there is nothing to turn on.

#### Link to a page {#links-and-wiki-pages-link-to-a-page}

Type `[[` and a list of the library's documents opens. Type a few letters, choose with the arrows, and press `Enter`.

| You type                         | It leads to                              |
|:---------------------------------|:-----------------------------------------|
| `[[Glossary]]`                   | a document                               |
| `[[Finding things#The outline]]` | a heading in a document                  |
| `[[Glossary#^backlink]]`         | one paragraph or list item               |
| `[[#Backlinks]]`                 | a heading of the same page                 |
| `[[Glossary\|the word list]]`    | a document, shown with words of your own |

After a document's name, type `#` to choose one of its headings.

#### Follow a link {#links-and-wiki-pages-follow-a-link}

Hold `Ctrl` and click, or put the caret on the link and press `Alt+Enter`. `Alt+←` goes back to where you were, `Alt+→` forward again. On a Mac, these are `Cmd+[` and `Cmd+]`.

#### Create a page from a link {#links-and-wiki-pages-create-a-page-from-a-link}

Write the link first, the page later. When no document has the name you type after `[[`, the list offers to create it. You can also leave the link as it is: it is drawn differently, because its target doesn't exist yet, and following it asks whether to create the document.

This is an easy way to grow a wiki: write a page, link the words that deserve one of their own, and fill those in when you have something to say.

#### Link to a paragraph {#links-and-wiki-pages-link-to-a-paragraph}

Put the caret in a paragraph or a list item and run *Copy link to this block*, from the palette or from the block's menu (the six dots). Paste the link anywhere.

Feuillet then adds a short name to the end of that block, such as `^a1b2c3`. It is hidden until the caret is on it, and left out of exports. You may also type one yourself.

#### Backlinks {#links-and-wiki-pages-backlinks}

`Ctrl+Shift+L` shows every document that links to the one you are reading, with the text around each link. They are below the outline, under *Linked from*. Click one to go there.

![The documents that link to the glossary](backlinks)

You never write backlinks: a link from one page is enough to find the way in both directions.

#### Names {#links-and-wiki-pages-names}

A link needs only the name of the document, in whatever folder it is and whatever its case. If two documents have the same name, the one in the same folder wins; to choose the other, write its folder too, as in `[[Manual/Glossary]]`.

When you rename or move a page, Feuillet offers to update the links to it: see [Rename and move](#organising-the-library-rename-and-move).

#### Shape your wiki {#links-and-wiki-pages-shape-your-wiki}

- Give it one page to start from.
- Keep each page to one subject, and give it a name you would type.
- Explain a term once, in one place, and link to it: that is what the [Glossary](#glossary) is for.
- End or begin each page with a link back to the start.
- Add the start page to your [favourites](#organising-the-library-favourites-and-recent-documents).

### Organising the library {#organising-the-library}

The library is an ordinary folder of your computer. `Ctrl+Shift+E` shows its documents in the sidebar, and what you do there is done to the files.

#### Folders {#organising-the-library-folders}

Folders help to keep subjects apart, but links don't depend on them: a link finds its document in any folder.

To make a folder, move a document to it: run *Move the document or folder to another folder…* and type a new name. Folders with no document in them are not shown.

#### Rename and move {#organising-the-library-rename-and-move}

- `F2` renames the open document, or the row chosen in the sidebar.
- To move a document or a folder, drag it to another folder, or use its menu (right click).
- `Delete`, in the sidebar, sends it to your system's trash.

If other pages link to what you renamed or moved, Feuillet asks: *Update the links* or *Leave them*. Only the names in the links change. The pictures, and the earlier versions, follow the document.

> [!warning] Rename in Feuillet
> If you rename a file with another program, the links to it are not updated, and its version history starts again.

#### Templates {#organising-the-library-templates}

A template is an ordinary document in the folder *Templates* of the library. *Save a copy as a template*, in the palette, puts one there, and *New document from a template…* makes a document from it, after asking for its name.

In a template, `{{title}}`, `{{date}}` and `{{time}}` stand for the name of the new document, the day (`2026-12-30`) and the time. They work in the properties too.

#### Favourites and recent documents {#organising-the-library-favourites-and-recent-documents}

*Add the document to favourites or remove it* puts a page at the top of the sidebar, a good place for the start page of a wiki. The documents opened last are listed below the favourites.

#### Several libraries {#organising-the-library-several-libraries}

One library is shown at a time. `Ctrl+O` opens another; those used before are in the menu under the library's name, and in the palette. Links and search stay inside one library.

#### Other programs {#organising-the-library-other-programs}

The files are plain Markdown, so other editors can open them, and Git or a synchronised folder can keep them. The links are written as in Obsidian. See [Changes by other programs](#saving-and-earlier-versions-changes-by-other-programs).

### Finding things {#finding-things}

| To find                    | Press          |
|:---------------------------|:---------------|
| A document or a command    | `Ctrl+P`       |
| A text in all documents    | `Ctrl+Shift+F` |
| A text in this document    | `Ctrl+F`       |
| A heading of this document | `Ctrl+Shift+O` |
| The pages that link here   | `Ctrl+Shift+L` |

#### A document {#finding-things-a-document}

Open the [palette](#glossary) with `Ctrl+P` and type part of its name. A few letters in the right order are enough. With nothing typed, it begins with the documents you opened last.

#### A text in the library {#finding-things-a-text-in-the-library}

`Ctrl+Shift+F` searches every document, and groups the results by document. Capitals and accents don't matter unless you tick *Match case and accents*: “eleve” finds “Élève”. *Whole words* leaves out parts of words.

![Searching the whole library](search)

To search one folder only, open its menu in the sidebar and choose *Search in this folder*.

#### A text in the document {#finding-things-a-text-in-the-document}

`Ctrl+F` finds, `F3` and `Shift+F3` go to the next and previous match. `Ctrl+H` replaces, one match or all of them; `Ctrl+Z` undoes a *Replace all* in one step.

#### The outline {#finding-things-the-outline}

`Ctrl+Shift+O` lists the headings of the document, and marks the section you are in. `Enter` or a click goes to a heading. Drag one to move its whole section, or press `Alt+↑` or `Alt+↓` on it.

### Document properties {#document-properties}

Properties are details about a document: its title, its tags, its language. `Ctrl+Shift+I` shows them in the sidebar, where you can change, add and remove them. They are written at the top of the file, so they go with it.

![The properties of a document](properties)

#### Properties Feuillet uses {#document-properties-properties-feuillet-uses}

| Property                  | What it does                                                                                           |
|:--------------------------|:-------------------------------------------------------------------------------------------------------|
| `title`, `author`, `tags` | Written into the files you export                                                                      |
| `description`, `date`     | Written into Word and OpenDocument files                                                               |
| `lang`                    | Chooses the spelling dictionary, the typography, and the words “Fig.” and “Table” in references |
| `bibliography`, `csl`     | The file of your sources, and the style of the citations                                               |
| `word-goal`               | The number of words to reach                                                                           |
| `layout`                  | `book` lays the exports out as a novel, `manuscript` as publishers ask for                             |
| `subtitle`                | A second line on the title page of a book or a manuscript                                              |
| `title-page`              | `false` leaves out the title page                                                                      |
| `toc`                     | `true` puts a table of contents in exports as a book                                                   |
| `contact`                 | The name and address at the top of a manuscript: text, or a list with one line each                    |

The `title` also helps to find a page: the list that opens after `[[` searches it, beside the file's name.

#### Properties of your own {#document-properties-properties-of-your-own}

Add any other you need, such as a `status`. Feuillet keeps them and does nothing with them. *Edit as YAML* shows them as they are in the file, for lists of lists and other forms that the fields can't show.

## Keep and share {#part-keep-and-share}

### Saving and earlier versions {#saving-and-earlier-versions}

#### Saving {#saving-and-earlier-versions-saving}

Feuillet saves half a second after your last keystroke. It writes the whole new file before it replaces the old one, so a crash never leaves half a document. Opening a document without editing it doesn't change its file.

A file marked read-only is never replaced: the status bar says that the document is not saved, and why. It is saved as soon as the file can be written again.

#### Version history {#saving-and-earlier-versions-version-history}

`Ctrl+Shift+Y` lists the earlier versions of the document. Choose one to see what changed since then, and *Restore this version* to go back to it. The present text is kept first, so you can change your mind.

![An earlier version compared with the document](history)

A version is kept when you open a document, about every five minutes while you edit, and when you leave it. With time they are thinned out:

| Age           | What is kept      |
|:--------------|:------------------|
| The last day  | every version     |
| The last week | one for each hour |
| Three months  | one for each day  |
| Older         | one for each week |

> [!note] Where the versions are
> On your computer only, outside your library, so they are not synchronised with it. They hold the text but not the pictures. *Delete this document's history…* removes those of the open document.

#### Changes by other programs {#saving-and-earlier-versions-changes-by-other-programs}

When another program changes the open document, Feuillet loads the change, and merges it with yours if you were editing. Only when both of you changed the same paragraph does it ask: *Show the differences*, *Keep my version* or *Use the version on disk*.

#### Your privacy {#saving-and-earlier-versions-your-privacy}

Feuillet has no account and collects nothing. It uses the network only to show the pictures that a document takes from the web, for the links you follow, and for the [Writing assistant](#writing-assistant) if you set it up. It also asks GitHub at startup whether there is a new version; you can turn that off in the settings, under *Interface*.

### Import and export {#import-and-export}

These commands are in the palette: press `Ctrl+P` and type *export* or *import*.

#### Export {#import-and-export-export}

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

#### Print {#import-and-export-print}

*Print…*, in the palette, prints the document as its PDF export looks. On Linux your desktop's print window opens; on Windows and macOS the PDF opens in your viewer, and you print it from there.

#### Books and stories {#import-and-export-books-and-stories}

*Lay out exports as a book, or as a report again*, in the palette, is for novels and stories. Paragraphs have an indented first line and no space between them, a divider (`---`) becomes a centred `* * *`, and each heading of level 1 starts a chapter on a new page. The page in Feuillet stays the same. The choice is the property `layout: book` of the document, so it goes with the file.

A book with a `title` starts with a title page: the title, the `subtitle` and the `author`. The property `title-page: false` leaves it out. *Put a table of contents in exports as a book, or take it out*, in the palette, lists the headings of levels 1 and 2 after it; it is the property `toc: true`. Word asks to update the contents when it opens the file: answer yes, and the page numbers appear. LibreOffice shows them at once in an OpenDocument file; in a Word file, right-click the contents and choose *Update Index*.

In Word and LibreOffice, change the styles *Book Text*, *Book First Paragraph*, *Book Scene Break* and *Heading 1* to restyle the whole book at once.

#### Manuscripts for publishers {#import-and-export-manuscripts}

*Lay out exports as a manuscript for publishers, or as a report again*, in the palette, gives the plain pages most publishers and magazines ask for: 12-point Times, double spacing, wide margins, and the author, the title and the page number at the top of each page. The first page has your name and address, about how many words the text has, the title and the author. Write the name and address in the property `contact`, one line each. A scene break is a centred `#`. The choice is the property `layout: manuscript`.

#### A book in several files {#import-and-export-several-files}

Keep each chapter in a document of its own, and make one more for the book, with a line for each chapter:

```
![[Chapter 1]]

![[Chapter 2]]
```

Exports of the book, and *Print…*, have the text of each document in place of its line, with its pictures and footnotes. The chapters are read from their files, and none of the files changes. The properties are those of the book; those of the chapters are left out. Start each chapter with a heading of level 1. A chapter can be made of several files too. This works in every layout. Feuillet says so when it can't find a document.

#### Import {#import-and-export-import}

*Import a document (.docx, .odt, .html)…* makes a new Markdown document in the library, with its pictures in `attachments`. The original is not changed. Feuillet tells you what it could not bring in.

### Writing assistant {#writing-assistant}

The assistant asks a language model to work on your text. It is **off** until you set it up, and you can write without it.

#### Set it up {#writing-assistant-set-it-up}

In the settings (`Ctrl+,`), under *Writing assistant*, give the address of a server with an OpenAI-compatible API and the name of a model. The server can run on your own computer, and then your text doesn't leave it. The key, if the server needs one, is kept in your system's keyring.

#### Use it {#writing-assistant-use-it}

Select some text, or put the caret in a paragraph, and run a command from the palette:

- *Correct grammar and spelling* (`Ctrl+Shift+G`)
- *Reformulate*, *Develop this idea* and *Translate…*
- *Ask for a change…* (`Ctrl+Shift+A`), in your own words: “make this a list”
- *Ask a question…* and *Give feedback on the document*, which only answer, in a panel beside the page

Nothing changes before you accept. You can take all the suggestions or only some, and undo them in one step.

> [!warning] What is sent
> The text the command needs goes to the server you chose, and to no other. Names of files, properties and your other documents are never sent. Before it sends a whole document, Feuillet asks. What the server does with the text depends on who runs it.

### Terminal and command line {#terminal-and-command-line}

Feuillet comes as three programs that work on the same files.

#### The desktop app {#terminal-and-command-line-the-desktop-app}

```bash
feuillet ~/Notes
```

This opens a library, or a single document. Without a folder, Feuillet opens the last one.

#### In a terminal {#terminal-and-command-line-in-a-terminal}

```bash
feuillet-tui ~/Notes
```

This is the same editor without a window, useful over SSH. It has the links, the search, the history and the palette. Pictures are shown as frames.

![The sample manual in a terminal](terminal)

Many terminals can't send `Ctrl` and `Shift` together. `Alt` and a letter then does the same, such as `Alt+F` to search the library and `Alt+L` for the backlinks. The palette shows the keys that work.

#### In scripts {#terminal-and-command-line-in-scripts}

```bash
feuillet-cli --library ~/Notes list
feuillet-cli --library ~/Notes search "vine"
feuillet-cli --library ~/Notes export "Field notes" notes.pdf
```

`feuillet-cli --help` lists all the commands.

#### For AI agents {#terminal-and-command-line-for-ai-agents}

`feuillet-cli mcp --library ~/Notes` serves one library to an AI agent, over MCP. The agent can only read, unless you add `--allow-write`; the text before each of its edits is kept in the [version history](#saving-and-earlier-versions-version-history).

> [!warning] Choose the folder with care
> An agent may send what it reads to its own provider. Give it a folder with only what you are willing to share.

## Look up {#part-look-up}

### Keyboard shortcuts {#keyboard-shortcuts}

The palette (`Ctrl+P`) shows the shortcut of every command that has one. On a Mac, `Ctrl` is the Command key.

#### Library and pages {#keyboard-shortcuts-library-and-pages}

| Shortcut        | Action                          |
|:----------------|:--------------------------------|
| `Ctrl+P`        | Palette: commands and documents |
| `Ctrl+N`        | New document                    |
| `Ctrl+O`        | Open another library folder     |
| `F2`            | Rename                          |
| `Alt+Enter`     | Follow the link at the caret    |
| `Alt+←` `Alt+→` | Go back, go forward             |
| `Ctrl+Shift+F`  | Search in the library           |

#### Sidebar and view {#keyboard-shortcuts-sidebar-and-view}

| Shortcut       | Action                   |
|:---------------|:-------------------------|
| `F9`           | Show or hide the sidebar |
| `F1`           | Open the manual          |
| `Ctrl+Shift+E` | Documents of the folder  |
| `Ctrl+Shift+O` | Outline                  |
| `Ctrl+Shift+L` | Backlinks                |
| `Ctrl+Shift+I` | Properties               |
| `Ctrl+Shift+Y` | Version history          |
| `F8`           | Focus mode               |
| `Shift+F8`     | Typewriter mode          |
| `Ctrl++`       | Larger text              |
| `Ctrl+-`       | Smaller text             |
| `Ctrl+0`       | Text at its normal size  |
| `Ctrl+M`       | Mind map                 |
| `Ctrl+/`       | Markdown source          |
| `Ctrl+,`       | Settings                 |

#### Text {#keyboard-shortcuts-text}

| Shortcut       | Action              |
|:---------------|:--------------------|
| `Ctrl+B`       | Bold                |
| `Ctrl+I`       | Italic              |
| `Ctrl+U`       | Underline           |
| `Ctrl+Shift+X` | Strikethrough       |
| `Ctrl+Shift+H` | Highlight           |
| `Ctrl+E`       | Code                |
| `Ctrl+K`       | Link to an address  |
| `Ctrl+Shift+M` | Formula in the line |
| `Ctrl+Shift+N` | Note to self        |
| `Ctrl+Shift+V` | Paste as plain text |

#### Blocks {#keyboard-shortcuts-blocks}

| Shortcut                    | Action                               |
|:----------------------------|:-------------------------------------|
| `Ctrl+Alt+1` to `3`         | Heading 1 to 3                       |
| `Ctrl+Alt+0`                | Plain text                           |
| `Ctrl+Shift+7`              | Numbered list                        |
| `Ctrl+Shift+8`              | Bulleted list                        |
| `Ctrl+Shift+9`              | Checklist                            |
| `Ctrl+Shift+.`              | Quote                                |
| `Ctrl+Enter`                | Tick or untick                       |
| `Tab` `Shift+Tab`           | Indent, outdent; next, previous cell |
| `Alt+↑` `Alt+↓`             | Move the block                       |
| `Alt+Shift+↑` `Alt+Shift+↓` | Move the section                     |
| `Ctrl+Shift+D`              | Duplicate                            |
| `Ctrl+Shift+K`              | Delete                               |
| `Ctrl+Shift+T`              | Fold or unfold a toggle              |

#### Mind map {#keyboard-shortcuts-mind-map}

| Shortcut                    | Action                                 |
|:----------------------------|:---------------------------------------|
| `Enter`                     | New idea beside this one               |
| `Tab`                       | New idea under this one                |
| Arrows                      | Next idea, from the edge of the text   |
| `Alt+↑` `Alt+↓`             | Move the idea                          |
| `Alt+Shift+→` `Alt+Shift+←` | Put under the idea above, move out     |
| `Ctrl+Shift+8` `9`          | Turn into a list item, into a checkbox |
| `Ctrl+Alt+1`                | Turn into a heading                    |
| `Ctrl+Enter`                | Tick or untick                         |
| `Ctrl+Shift+K`              | Delete the idea and what is under it   |
| `Shift+Tab` `Esc`           | Go to the buttons, go back to the page |

#### Find and correct {#keyboard-shortcuts-find-and-correct}

| Shortcut        | Action                                 |
|:----------------|:---------------------------------------|
| `Ctrl+F`        | Find in the document                   |
| `Ctrl+H`        | Find and replace                       |
| `F3` `Shift+F3` | Next match, previous match             |
| `F7`            | Next mistake                           |
| `Ctrl+.`        | Correct the mistake                    |
| `Ctrl+Shift+G`  | Correct with the writing assistant     |
| `Ctrl+Shift+A`  | Ask the writing assistant for a change |
| `Ctrl+Z`        | Undo                                   |
| `Ctrl+Shift+Z`  | Redo                                   |

> [!tip] French keyboards
> `Ctrl+;` also corrects, and `Ctrl+:` also shows the Markdown source, as those characters need `Shift` on an AZERTY keyboard.

### Glossary {#glossary}

The words this manual uses for the things of Feuillet.

- **Attachment**: a picture kept in the folder `attachments`, next to the document that shows it. See [Pictures](#tables-and-pictures-pictures).
- **Backlink**: a link seen from its target, that is, a page that links to this one. See [Backlinks](#links-and-wiki-pages-backlinks).
- **Block**: a piece of a page that can be moved and changed as a whole, such as a paragraph or a table. See [Writing in blocks](#writing-in-blocks).
- **Callout**: a box that stands out from the text. See [Callouts and toggles](#callouts-and-toggles).
- **Library**: the folder that holds your documents. See [Organising the library](#organising-the-library).
- **Markdown**: a way to write formatted text in a plain text file, which many programs can read. See [See the Markdown](#formatting-text-see-the-markdown).
- **Palette**: the list of all commands and documents, opened with `Ctrl+P`. See [Finding things](#finding-things).
- **Property**: a detail about a document, kept at the top of its file. See [Document properties](#document-properties).
- **Toggle**: a callout that folds. See [Toggles](#callouts-and-toggles-toggles).
- **Version**: the text of a document as it was at an earlier moment. See [Saving and earlier versions](#saving-and-earlier-versions).
