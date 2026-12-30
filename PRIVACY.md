# Feuillet privacy policy

> This policy describes version 1.7.0 and the changes made since. Each change to what the app stores or sends updates this file in the same
> change (rules 21–26 in `CLAUDE.md`).

Feuillet is a desktop text editor that works on Markdown files in folders you choose. It runs entirely on
your computer, except for the optional writing assistant, which is off until you set up a server for it
([below](#writing-assistant)). It has no account, no server and no collaboration feature, and it does not collect telemetry,
usage statistics or crash reports.

## Your documents

Each document is a single `.md` file in a folder you chose. Everything that belongs to the document, including
its properties (front matter such as title, tags, language, bibliography and word goal), is written in that file.
Images you insert, paste or drop into a document are copied into an `attachments/` folder next to it, under
their own name (with a number when another file has it), and a pasted bitmap as `image.png`; an image already in
the document's folder is used where it is. Each copy is written under a hidden temporary name first, like a
save. Removing an image from a document, or undoing its insertion, leaves its file in `attachments/`. A link to
a block adds a short name (` ^abc123`) at the end of that block, in the document. Feuillet writes nothing else
into your folders. Opening a document doesn't change it: Feuillet saves a document only
after you edit it, half a second after your last keystroke. Each save first writes a hidden temporary file
(`.name.md.feuillet-….tmp`) in the same folder and then renames it over the document, so a crash never leaves
half a file; the temporary file exists only for that moment. If another program changes a document while
you have unsaved edits, Feuillet doesn't overwrite it: it asks which version to keep.

Exporting (for example to a Word document) writes only the file you name in the save dialog. Importing a
file reads it and creates a new `.md` document in your library folder (or next to the open document), under a
name no other file uses; the imported file itself is not changed. Its pictures are copied, as they are, to the
`attachments/` folder next to the new document, named after the imported file; pasting formatted text does the
same with the pictures it holds, as `image.png` (or the picture's own type). A web page's picture files are read
only from the folder the page is in, and not at all when pasting. A picture on the web stays a link: it is
loaded from its site when the document shows it, as any image on the web (below). One-dot pictures, which web
pages use to track their readers, are left out. Exported files carry the document's
title, author and tags from its properties (Word and OpenDocument files also its description and date), in
the format's own place for them: document properties, the web page's `<head>`, or the PDF information of a
LaTeX file; an e-book (EPUB) also records the date and time of the export, which the format requires.
Images the document shows are copied into the exported file (except LaTeX), as they are,
with any metadata they contain: images in the document's folder and in your library, images on the web, and an
image anywhere else only after you asked to see it (below). An image that can't be read appears as its
description. A bibliography and a citation style the document names (`bibliography:`, `csl:`) are read from the
document's folder and your library only, and the citation styles Feuillet offers are built in, so formatting citations downloads nothing.
They are read when you export, and also while the document is open, to show its citations; what is read from them is
kept in memory only. The open
and save dialogs are your system's (on Linux, through the desktop portal), so your desktop may remember
recently used folders.

A template is a document in a folder of your library, *Templates*, which Feuillet makes when you first keep a document as
a template. A document made from one is a new `.md` file at the top of the library, under the name you give; the day and
the time are written in it only where the template asks for them.

Printing makes the same PDF as the export. On Linux, Feuillet gives it to your desktop's print window (through the
desktop portal) and leaves no file of its own. On Windows and macOS, and where there is no such window, it leaves the PDF in the `print`
folder of its cache and opens it in your PDF viewer. That file holds the document's text and has its name; Feuillet deletes it the
next time you print or start Feuillet.

PDF export runs entirely inside Feuillet. It reads the fonts installed on your computer to typeset the page
and downloads nothing for it (no fonts, no packages). The PDF carries the document's title, author and tags
as its properties, and no creation date.

Formulas are drawn inside Feuillet too, on the page and in exports, with a math font built into the
application. When a formula holds a character that font lacks, Feuillet reads the fonts installed on your
computer to find it. Drawn formulas are kept in memory only.

To show a document's images, Feuillet reads image files in the document's folder and in your library folder,
and looks at the ones on screen again every few seconds to show their changes. An image anywhere else on your
computer (an absolute path, or one that leads out of these folders) is not looked for or read until you click
*Show it this time*, and that lasts until you close the document. Decoded images are kept in memory only.
*Open* and *Show in folder* in an image's properties hand its file or folder to your system's default program.

The terminal version draws a frame in the place of an image. It reads only the size of the images in these same
folders, and looks for changes of their files every few seconds; you can turn the frames off in its settings.

Spelling is checked inside Feuillet, with the Hunspell dictionaries installed on your computer and those you put
in the `dictionaries` folder inside the config folder. Feuillet reads them and never changes or downloads them.
The words of your documents are looked up in memory only. The words you add are kept in `dictionary.txt` until
you remove them in the settings; the words you ignore are forgotten when you quit.

Grammar is checked in documents in English only, also inside Feuillet, with the rules and the word list of
Harper, which are part of the program. Your text stays in memory, nothing is sent, and the remarks you ignore are
forgotten when you quit. You can turn it off in the settings.

Keep in mind:

- Pasted images keep any metadata they contain, such as camera details or GPS location in a photo.
- If your folder is synced (Nextcloud, Git, a cloud drive), the sync tool copies your documents and
  attachments. Feuillet's own data, described below, stays outside your folders and is not synced with them.
- Deleting a document in Feuillet moves it to your system's trash. It stays there until you empty the trash. A
  folder goes there with everything in it, also files that aren't documents, after Feuillet has asked you.
  Where there is no trash (some network drives), Feuillet says so and leaves the document in place.
- Renaming a document changes its file name. If other documents link to it, Feuillet asks before changing the
  name in those links; nothing else in those documents changes, and a version of each is kept first.

## What Feuillet keeps on your computer

Feuillet keeps a small amount of its own data, outside your document folders:

| Data | What it contains | Folder |
|---|---|---|
| Preferences | Your settings (the theme, the language of the interface if you chose one, whether the system's fonts are used, whether focus and typewriter modes are on, the zoom, the daily goal if you set one, whether spelling and grammar are checked and in which language, whether the terminal version draws frames for pictures, the typography rules turned on or off and the style of quotes if you chose one, whether new versions are looked for at startup), the writing assistant's server if you set one up (its address, the model, whether the model decides how much it reasons, and whether you agreed to send it whole documents), the library folder and the last 10 used, the last 20 documents opened and the favourites (their paths), in `prefs.txt` | config |
| Custom dictionary | Words you added to the spelling dictionary, in `dictionary.txt`, one per line | config |
| Writing assistant's key | The key of the server you set up, if you gave one | your system's keyring, not a file of Feuillet's |
| Window state | Which tab of the sidebar was shown, whether the sidebar was open, and its width, in `window.txt` (`terminal.txt` for the terminal version) | cache |
| Words written today | Today's date and one number: the words you wrote in all your documents, in `today.txt`. Written only while you have a daily goal, and replaced the next day you write: no record of earlier days and no document names | cache |
| Document to print | The PDF of the last document you printed, in the `print` folder, only where your PDF viewer does the printing. Deleted the next time you print or start Feuillet; on Linux, BSD and macOS readable by your user account only | cache |
| Manual | A copy of the user manual, made the first time you open it (`F1`), in the `Feuillet manual` folder, with the changes you make to its pages. A newer version of Feuillet replaces the pages; one you had changed goes to the version history first. It is not added to the folders and documents listed in the preferences | data |
| Version history | Earlier versions of the documents you open, as plain Markdown, and the path of each document, in the `history` folder | data |

The folders are normally:

| | Linux and BSD | macOS | Windows |
|---|---|---|---|
| config | `~/.config/feuillet` | `~/Library/Application Support/Feuillet` | `%APPDATA%\Feuillet\config` |
| cache | `~/.cache/feuillet` | `~/Library/Caches/Feuillet` | `%LOCALAPPDATA%\Feuillet\cache` |
| data | `~/.local/share/feuillet` | `~/Library/Application Support/Feuillet` | `%APPDATA%\Feuillet\data` |

On Linux, the `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_DATA_HOME` variables change these locations. A
Flatpak or other sandbox keeps them inside the sandbox's own folder (for Flatpak,
`~/.var/app/io.github.kbarni.Feuillet/`).

**The version history contains the text of your documents.** It is stored only on your computer. On Linux,
BSD and macOS its folders and files can be read by your user account only (and the
computer's administrators); on Windows they have the permissions of your user profile. The history is not encrypted.

**Links, backlinks and search** use an index of your library: the titles, headings, links and text of its
documents. Feuillet reads the documents when it starts, and again when they change, and keeps the index in
memory only: it is never written to disk and is gone when you quit. What you search for is not kept either.

### Version history

Feuillet keeps a version of a document, with its whole text including its properties but not its images:

- when you open it, if its text isn't already the last version kept;
- after about five minutes of editing, and when you leave it after editing (close the window or open another
  document);
- before you restore an earlier version;
- before a change made by another program replaces what you were editing, is merged with it (both versions are
  kept then), or your version replaces theirs;
- before `feuillet-cli` edits it, for you or for an AI agent.

An identical version is never kept twice in a row. Versions are thinned out when a new one is kept: all of them
for a day, then the last one of each hour for a week, of each day for three months, and of each week after
that. One document's versions take 50 MB at most; the oldest are deleted first. There is no other time limit: the
history of a document stays until you delete it, also after the document itself is deleted. It follows a
document renamed or moved in Feuillet, alone or with its folder; one moved or renamed by another program starts a new history.

Inside `history`, each document has a folder with a coded name (computed from its path). The file `path.txt`
in it says which document it belongs to.

## Deleting Feuillet's data

Quit Feuillet first.

- **Window state, words written today and the last document printed:** delete the cache folder. You lose only the sidebar's state and today's
  count. Taking the daily goal away stops the counting; the last day's number stays in `today.txt` until you delete it.
- **Version history of one document:** with the document open, run *Delete this document's history…* (from
  the command palette, or the button in *Version history*). This works while Feuillet runs. A new version is kept
  the next time you edit or open the document.
- **Version history of every document:** delete the `history` folder inside the data folder. Deleting a
  document does not delete its versions: for a document that is gone, delete the folder whose `path.txt` names
  it.
- **Writing assistant:** *Forget this server and its key*, in the settings, removes the server from the
  preferences and its key from the system's keyring. If you change the server's address instead, the key of the
  earlier one stays: delete the entries named *Feuillet* with your system's keyring application (*Passwords and
  Keys* on GNOME, *Keychain Access* on macOS, *Credential Manager* on Windows).
- **Preferences and dictionary:** delete the config folder. Feuillet starts as on first launch. On macOS this
  folder is also the data folder: delete only `prefs.txt` and `dictionary.txt` in it to keep the version history.
  Dictionaries you put in its `dictionaries` folder are deleted with it.

Deleting Feuillet's data never touches your documents, their attachments, or copies you have shared or
synced. Information written into a document, such as its properties, stays in the document.

## Network

Feuillet uses the network only for what a document shows, for what you ask for, and to look for a new version when
it starts, which you can turn off. It never sends your documents, their names or your settings. The one exception is the text you
give to the writing assistant.

- **Images on the web:** when you open a document that shows an image from a web address
  (`![](https://…)`), Feuillet fetches that image from its server, as a web browser does; exporting the
  document fetches those not loaded yet. The server sees your IP address, the address of the image, the time,
  and that the request comes from Feuillet. It can therefore tell that someone opened a document with that
  image: keep this in mind with documents you receive from others. Feuillet sends no cookies and nothing about
  the document. Fetched images are kept in memory until you quit, never on disk (an export contains them).
- **New versions:** each time the desktop app starts, it asks GitHub, where Feuillet is published, which version is the
  newest (one request to `api.github.com`). **This is on by default**, from the first start; turn it off in the
  settings, under *Interface*: *Check for updates at startup*. *Check for updates*, in the palette and in the *About*
  window, asks when you choose it, also when the check at startup is off. GitHub sees your IP address, the time, and
  that the request comes from Feuillet, under [its own privacy
  statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). The request doesn't
  say which version you have, and holds nothing about you, your settings or your documents. The answer is kept in memory
  only. Feuillet downloads and installs nothing: it shows a link to the new version's page.
- **Links:** clicking a web link opens it in your default browser, whose own privacy policy then applies.

### Writing assistant

The writing assistant is **off by default**. It makes no request until you have given the address of a server
and the name of a model in the settings. The server can run on your own computer (then nothing leaves it) or
belong to a provider you choose.

- **When:** only when you run one of its commands: *Correct grammar and spelling*, *Reformulate*, *Develop this
  idea*, *Translate*, *Ask for a change*, *Ask a question* or *Give feedback on the document*. One command is one request; if the server refuses what the
  request says about reasoning, the same request is sent to it again without that, twice at most. Setting up the server sends nothing.
- **What is sent:** the text selected, or the paragraph the cursor is in (for feedback, and for a question when
  nothing is selected, the text of the whole document); what you type as a request, a question or the language to translate to, and with a question that
  follows others, those questions and their answers; the document's language (`fr`); the name
  of the model; Feuillet's instructions to the model, and how much it should reason (unless you leave that to the
  model in the settings); and your key, if the server has one. In that text, the
  addresses of links, links to your other documents, formulas, citations, references, footnote marks and inline
  pictures are replaced by numbers. Tables, code blocks and Markdown that Feuillet can't represent are left out.
  The name of the document, its folder, its properties and your other documents are never sent. A name or an
  address written out in the text itself is part of the text, and is sent.
- **Whole documents:** before all the text of a document is sent, Feuillet asks, once for each server.
- **To whom:** only to that server. Use an `https://` address when you can: with `http://` to another computer, the
  text and your key travel unencrypted, and others on the network could read them. Feuillet accepts it, and warns
  you in the settings and before it sends a whole document. Feuillet doesn't
  follow it to another address. As with any request, the server sees your IP address, the time, and that the
  request comes from Feuillet. The window of the command shows the server's name.
- **What comes back:** the answer is shown to you and changes the document only where you accept it, whole or in part; feedback never
  changes it. It is kept in memory until you close its window or panel, or the document, and never on disk (in the terminal, closing the window of
  the feedback keeps it until you choose *Forget it* or close the document). *Cancel*, or Escape in the terminal, drops the answer; the connection closes when the server next sends something, or after five minutes without anything. Text already sent can't be called back.
- **The key** is optional: many servers of your own need none. It is kept in your system's keyring, under *Feuillet* and the server's address, and is sent to that
  server only. If the environment variable `FEUILLET_API_KEY` is set, Feuillet uses its key instead, for whichever
  server you have set up, and keeps no copy.

**What the server does with the text depends on who runs it.** A provider may keep it or use it, under its own
policy: read that before sending text that is private or belongs to someone else.

## Other programs

Feuillet makes its exports itself and passes your documents to no other program, except to print: your desktop's print window, or
your PDF viewer, receives the document as a PDF. A link or a file you open from a
document opens in the program your system has for it.

`feuillet-cli` lets scripts and AI agents use the library folder you give it, and nothing outside it: list and
search documents, read their text and properties, create, edit and export documents. Pictures on the web are
never fetched for an export. The one file it can write elsewhere is an export you ask for yourself in a shell.
As an MCP server (`feuillet-cli mcp`) it talks only to the program that started it, opens no port, and makes
no network request. An agent can change documents only if the server was started with `--allow-write`. Before
each edit, `feuillet-cli` keeps the text the document had in its version history (above), so you can go back;
it keeps no record of what was read. **An AI agent you connect may send what it reads to its own provider**,
including document names, text and properties. What happens to it there depends on that agent and provider, so
give it a folder that holds only what you are willing to share with them.

`feuillet-tui` is Feuillet in a terminal. It keeps the same data in the same places as the desktop app, and
nothing else. Its only network requests are those of the [writing assistant](#writing-assistant), under the same
rules and with the same server and key: images on the web are neither shown nor fetched, not even for an export. Following a web or mail link opens it in your default browser or mail program. Text you copy goes to your desktop's
clipboard; where there is none (over SSH, for example), it is sent to the terminal, which can put it on the
clipboard of the computer you are sitting at. The terminal receives everything shown on screen, and the
document's name as the window title.

If you print to a network printer, or send a document by email, the recipient or service
receives what you send. Its handling of that information is separate from Feuillet.

## Questions

Ask questions or report problems on the [Feuillet issue tracker](https://github.com/kbarni/Feuillet/issues).
Don't post private documents or file paths in a public issue without reviewing and redacting them first.
Report a security problem privately through [GitHub's private vulnerability
reporting](https://github.com/kbarni/Feuillet/security/advisories/new), not in a public issue.
