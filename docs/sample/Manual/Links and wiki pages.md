---
title: Links and wiki pages
tags: [manual, wiki]
lang: en-GB
---

# Links and wiki pages

*Part of the [[Feuillet manual]]. Next: [[Organising the library]].*

A wiki is a set of pages that link to each other. In Feuillet, every document of the [[Glossary#^library|library]] can be a page: there is nothing to turn on.

## Link to a page

Type `[[` and a list of the library's documents opens. Type a few letters, choose with the arrows, and press `Enter`.

![Completing a link after two brackets](attachments/link-completion.png){width=80%}

| You type                         | It leads to                              |
|:---------------------------------|:-----------------------------------------|
| `[[Glossary]]`                   | a document                               |
| `[[Finding things#The outline]]` | a heading in a document                  |
| `[[Glossary#^backlink]]`         | one paragraph or list item               |
| `[[#Backlinks]]`                 | a heading of this page                   |
| `[[Glossary\|the word list]]`    | a document, shown with words of your own |

The same links, working: [[Glossary]], [[Finding things#The outline]], [[Glossary#^backlink]], [[#Backlinks]] and [[Glossary|the word list]].

After a document's name, type `#` to choose one of its headings.

## Follow a link

Hold `Ctrl` and click, or put the caret on the link and press `Alt+Enter`. `Alt+←` goes back to where you were, `Alt+→` forward again. On a Mac, these are `Cmd+[` and `Cmd+]`.

## Create a page from a link

Write the link first, the page later. When no document has the name you type after `[[`, the list offers to create it. You can also leave the link as it is: it is drawn differently, because its target doesn't exist yet, and following it asks whether to create the document.

> [!example] Try it
> [[My first wiki page]] doesn't exist. Follow the link, choose *Create it*, and an empty page opens. `Alt+←` brings you back here, where the link now looks like the others.

This is an easy way to grow a wiki: write a page, link the words that deserve one of their own, and fill those in when you have something to say.

## Link to a paragraph

Put the caret in a paragraph or a list item and run *Copy link to this block*, from the palette or from the block's menu (the six dots). Paste the link anywhere.

Feuillet then adds a short name to the end of that block, such as `^a1b2c3`. It is hidden until the caret is on it, and left out of exports. You may also type one yourself: this paragraph ends with one. ^named-paragraph

So [[#^named-paragraph|this link]] leads to the paragraph above.

## Backlinks

`Ctrl+Shift+L` shows every document that links to the one you are reading, with the text around each link. They are below the outline, under *Linked from*. Click one to go there.

![The documents that link to the glossary](attachments/backlinks.png){width=80%}

You never write backlinks: a link from one page is enough to find the way in both directions. Look at those of the [[Glossary]], which most pages of this manual mention.

## Names

A link needs only the name of the document, in whatever folder it is and whatever its case. If two documents have the same name, the one in the same folder wins; to choose the other, write its folder too, as in `[[Manual/Glossary]]`.

When you rename or move a page, Feuillet offers to update the links to it: see [[Organising the library#Rename and move]].

## Shape your wiki

- [ ] Give it one page to start from, like the [[Feuillet manual]].
- [ ] Keep each page to one subject, and give it a name you would type.
- [ ] Explain a term once, in one place, and link to it: that is what the [[Glossary]] is for.
- [ ] End or begin each page with a link back to the start.
- [ ] Add the start page to your [[Organising the library#Favourites and recent documents|favourites]].
