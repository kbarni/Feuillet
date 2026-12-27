---
title: Terminal and command line
tags: [manual, files]
lang: en-GB
---

# Terminal and command line

*Part of the [[Feuillet manual]]. Next: [[Keyboard shortcuts]].*

Feuillet comes as three programs that work on the same files.

## The desktop app

```bash
feuillet ~/Notes
```

This opens a library, or a single document. Without a folder, Feuillet opens the last one.

## In a terminal

```bash
feuillet-tui ~/Notes
```

This is the same editor without a window, useful over SSH. It has the links, the search, the history and the palette. Pictures are shown as frames.

![This manual in a terminal](attachments/terminal.png){width=80%}

Many terminals can't send `Ctrl` and `Shift` together. `Alt` and a letter then does the same, such as `Alt+F` to search the library and `Alt+L` for the backlinks. The palette shows the keys that work.

## In scripts

```bash
feuillet-cli --library ~/Notes list
feuillet-cli --library ~/Notes search "vine"
feuillet-cli --library ~/Notes export "Field notes" notes.pdf
```

`feuillet-cli --help` lists all the commands.

## For AI agents

`feuillet-cli mcp --library ~/Notes` serves one library to an AI agent, over MCP. The agent can only read, unless you add `--allow-write`; the text before each of its edits is kept in the [[Saving and earlier versions#Version history|version history]].

> [!warning] Choose the folder with care
> An agent may send what it reads to its own provider. Give it a folder with only what you are willing to share.
