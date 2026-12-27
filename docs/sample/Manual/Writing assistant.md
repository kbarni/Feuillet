---
title: Writing assistant
tags: [manual, writing]
lang: en-GB
---

# Writing assistant

*Part of the [[Feuillet manual]]. Next: [[Terminal and command line]].*

The assistant asks a language model to work on your text. It is **off** until you set it up, and you can write without it.

## Set it up

In the settings (`Ctrl+,`), under *Writing assistant*, give the address of a server with an OpenAI-compatible API and the name of a model. The server can run on your own computer, and then your text doesn't leave it. The key, if the server needs one, is kept in your system's keyring.

## Use it

Select some text, or put the caret in a paragraph, and run a command from the palette:

- *Correct grammar and spelling* (`Ctrl+Shift+G`)
- *Reformulate*, *Develop this idea* and *Translate…*
- *Ask for a change…* (`Ctrl+Shift+A`), in your own words: “make this a list”
- *Ask a question…* and *Give feedback on the document*, which only answer, in a panel beside the page

Nothing changes before you accept. You can take all the suggestions or only some, and undo them in one step.

> [!warning] What is sent
> The text the command needs goes to the server you chose, and to no other. Names of files, properties and your other documents are never sent. Before it sends a whole document, Feuillet asks. What the server does with the text depends on who runs it.
