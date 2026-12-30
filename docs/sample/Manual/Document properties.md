---
title: Document properties
author: The Feuillet manual
tags: [manual, wiki]
lang: en-GB
status: complete
---

# Document properties

*Part of the [[Feuillet manual]]. Next: [[Saving and earlier versions]].*

Properties are details about a document: its title, its tags, its language. `Ctrl+Shift+I` shows them in the sidebar, where you can change, add and remove them. They are written at the top of the file, so they go with it.

![The properties of this page](attachments/properties.png){width=80%}

## Properties Feuillet uses

| Property                  | What it does                                                                                           |
|:--------------------------|:-------------------------------------------------------------------------------------------------------|
| `title`, `author`, `tags` | Written into the files you export                                                                      |
| `description`, `date`     | Written into Word and OpenDocument files                                                               |
| `lang`                    | Chooses the spelling dictionary, the French typography, and the words “Fig.” and “Table” in references |
| `bibliography`, `csl`     | The file of your sources, and the style of the citations                                               |
| `word-goal`               | The number of words to reach                                                                           |
| `layout`                  | `book` lays the exports out as a novel, `manuscript` as publishers ask for                             |
| `subtitle`                | A second line on the title page of a book or a manuscript                                              |
| `title-page`              | `false` leaves out the title page                                                                      |
| `toc`                     | `true` puts a table of contents in exports as a book                                                   |
| `contact`                 | The name and address at the top of a manuscript: text, or a list with one line each                    |

The `title` also helps to find a page: the list that opens after `[[` searches it, beside the file's name.

## Properties of your own

Add any other you need, such as the `status` of this page. Feuillet keeps them and does nothing with them. *Edit as YAML* shows them as they are in the file, for lists of lists and other forms that the fields can't show.
