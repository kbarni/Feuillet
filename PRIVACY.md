# Feuillet privacy policy

> **Status:** Feuillet has not been released yet. This policy describes how the app is designed to behave, and
> the code must follow it (rules 21–26 in `CLAUDE.md`). Each change to what the app stores or sends updates
> this file in the same change. Before the first release, check every statement against the code.

Feuillet is a desktop text editor that works on Markdown files in folders you choose. It runs entirely on
your computer. It has no account, no server and no collaboration feature, and it does not collect telemetry,
usage statistics or crash reports.

## Your documents

Each document is a single `.md` file in a folder you chose. Everything that belongs to the document, including
its properties (front matter such as title, tags, language and bibliography), is written in that file.
Images you insert, paste or drop into a document are copied into an `attachments/` folder next to it, under
their own name (with a number when another file has it), and a pasted bitmap as `image.png`; an image already in
the document's folder is used where it is. Each copy is written under a hidden temporary name first, like a
save. Removing an image from a document, or undoing its insertion, leaves its file in `attachments/`. Feuillet
writes nothing else into your folders. Opening a document doesn't change it: Feuillet saves a document only
after you edit it, half a second after your last keystroke. Each save first writes a hidden temporary file
(`.name.md.feuillet-….tmp`) in the same folder and then renames it over the document, so a crash never leaves
half a file; the temporary file exists only for that moment. If another program changes a document while
you have unsaved edits, Feuillet doesn't overwrite it: it asks which version to keep.

Exporting (for example to a Word document) writes only the file you name in the save dialog. Importing a
file reads it and creates a new `.md` document in your library folder (or next to the open document), under a
name no other file uses; the imported file itself is not changed. Exported files carry the document's
title, author and tags from its properties (Word and OpenDocument files also its description and date), in
the format's own place for them: document properties, the web page's `<head>`, or the PDF information of a
LaTeX file; an e-book (EPUB) also records the date and time of the export, which the format requires.
Images the document shows are copied into the exported file (except LaTeX), as they are,
with any metadata they contain; only images inside the document's own folder are read, and an image on the
web is never downloaded for an export: it appears as its description. The same goes for a bibliography
and a citation style the document names (`bibliography:`, `csl:`): they are read from the document's folder
only, and the citation styles Feuillet offers are built in, so formatting citations downloads nothing. The open
and save dialogs are your system's (on Linux, through the desktop portal), so your desktop may remember
recently used folders.

PDF export runs entirely inside Feuillet. It reads the fonts installed on your computer to typeset the page
and never downloads anything (no fonts, no packages). The PDF carries the document's title, author and tags
as its properties, and no creation date.

To show a document's images, Feuillet reads image files in the document's folder and in your library folder,
and looks at the ones on screen again every few seconds to show their changes. An image anywhere else on your
computer (an absolute path, or one that leads out of these folders) is not looked for or read until you click
*Show it this time*, and that lasts until you close the document. Decoded images are kept in memory only.
*Open* and *Show in folder* in an image's properties hand its file or folder to your system's default program.

Keep in mind:

- Pasted images keep any metadata they contain, such as camera details or GPS location in a photo.
- If your folder is synced (Nextcloud, Git, a cloud drive), the sync tool copies your documents and
  attachments. Feuillet's own data, described below, stays outside your folders and is not synced with them.
- Deleting a document in Feuillet moves it to your system's trash. It stays there until you empty the trash.

## What Feuillet keeps on your computer

Feuillet keeps a small amount of its own data, outside your document folders:

| Data | What it contains | Folder |
|---|---|---|
| Preferences | Settings, library folders, recent and favourite documents (their paths), in `prefs.txt` | config |
| Custom dictionary | Words you added to the spelling dictionary | config |
| View state | For each document: scroll position, cursor, folded blocks | cache |
| Library index | Titles, links, backlinks, tasks and a search index of your documents' text | cache |
| Snapshot history | Earlier versions of your documents, taken every few minutes while you edit | data |
| Logs | Rotating diagnostic logs: errors and timings, no document text | data |

The folders are normally:

| | Linux and BSD | macOS | Windows |
|---|---|---|---|
| config | `~/.config/feuillet` | `~/Library/Application Support/Feuillet` | `%APPDATA%\Feuillet\config` |
| cache | `~/.cache/feuillet` | `~/Library/Caches/Feuillet` | `%LOCALAPPDATA%\Feuillet\cache` |
| data | `~/.local/share/feuillet` | `~/Library/Application Support/Feuillet` | `%APPDATA%\Feuillet\data` |

On Linux, the `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` and `XDG_DATA_HOME` variables change these locations. A
Flatpak or other sandbox keeps them inside the sandbox's own folder (for Flatpak,
`~/.var/app/<app id>/`).

**Snapshots and the library index contain the text of your documents.** They are stored only on your
computer, with permissions that only your user account can read, but anyone who can read your user folder can
read them too.

## Deleting Feuillet's data

Quit Feuillet first.

- **View state and library index:** delete the cache folder. Feuillet rebuilds the index from your documents
  at the next start. You lose only scroll positions and folded blocks.
- **Snapshot history:** delete the `history` folder inside the data folder. This removes every earlier
  version of every document. Deleting a document does not delete its snapshots; deleting the history does.
- **Logs:** delete the `logs` folder inside the data folder.
- **Preferences and dictionary:** delete the config folder. Feuillet starts as on first launch.

Deleting Feuillet's data never touches your documents, their attachments, or copies you have shared or
synced. Information written into a document, such as its properties, stays in the document.

## Network

Feuillet makes **no network requests on its own** except the optional update check below.

- **Update check:** off until you turn it on. When on, Feuillet asks the release server over HTTPS whether a
  newer version exists, at startup and when you choose *Check for updates*. The request reveals what any
  web request reveals, such as your IP address and that you use Feuillet. It sends nothing about your
  documents, paths, settings or logs.
- **Remote images:** an image in a document that points to a web address (`![](https://…)`) is not loaded
  at all, because loading it would tell that server when you open the document. Feuillet shows a placeholder
  with the server's name; its *Open in browser* button opens the address in your default browser.
- **Links:** opening a web link opens it in your default browser.
- **Downloads you ask for:** if a future version offers downloadable extras (language packs for spelling,
  citation styles), Feuillet fetches them only when you choose to, and says what it is fetching and from
  where. A request for a language pack reveals which language you asked for.

## Other programs

When you export with an external program, such as *Export via Pandoc…*, Feuillet runs that program on your
computer and passes it your document. What it does with the document, including fetching remote images or
resources the document refers to, depends on that program.

If you print to a network printer, send a document by email, or share a log, the recipient or service
receives what you send. Its handling of that information is separate from Feuillet.

## Questions

Ask questions or report problems on the [Feuillet issue tracker](https://github.com/kbarni/Feuillet/issues).
Don't post private documents, file paths or logs in a public issue without reviewing and redacting them first.
Report a security problem privately through [GitHub's private vulnerability
reporting](https://github.com/kbarni/Feuillet/security/advisories/new), not in a public issue.
