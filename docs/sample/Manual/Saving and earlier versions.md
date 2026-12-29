---
title: Saving and earlier versions
tags: [manual, files]
lang: en-GB
---

# Saving and earlier versions

*Part of the [[Feuillet manual]]. Next: [[Import and export]].*

## Saving

Feuillet saves half a second after your last keystroke. It writes the whole new file before it replaces the old one, so a crash never leaves half a document. Opening a document without editing it doesn't change its file.

A file marked read-only is never replaced: the status bar says that the document is not saved, and why. It is saved as soon as the file can be written again.

## Version history

`Ctrl+Shift+Y` lists the earlier versions of the document. Choose one to see what changed since then, and *Restore this version* to go back to it. The present text is kept first, so you can change your mind.

![An earlier version compared with the document](attachments/history.png){width=80%}

A version is kept when you open a document, about every five minutes while you edit, and when you leave it. With time they are thinned out:

| Age           | What is kept      |
|:--------------|:------------------|
| The last day  | every version     |
| The last week | one for each hour |
| Three months  | one for each day  |
| Older         | one for each week |

> [!note] Where the versions are
> On your computer only, outside your library, so they are not synchronised with it. They hold the text but not the pictures. *Delete this document's history…* removes those of the open document.

## Changes by other programs

When another program changes the open document, Feuillet loads the change, and merges it with yours if you were editing. Only when both of you changed the same paragraph does it ask: *Show the differences*, *Keep my version* or *Use the version on disk*.

## Your privacy

Feuillet has no account and collects nothing. It uses the network only to show the pictures that a document takes from the web, for the links you follow, and for the [[Writing assistant]] if you set it up. It also asks GitHub at startup whether there is a new version; you can turn that off in the settings, under *Interface*.
