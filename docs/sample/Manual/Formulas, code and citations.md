---
title: Formulas, code and citations
tags: [manual, science]
lang: en-GB
bibliography: references.bib
---

# Formulas, code and citations

*Part of the [[Feuillet manual]]. Next: [[Spelling and typography]].*

## Formulas

Formulas are written in LaTeX. For one in the line, such as $s / \sqrt{n}$, press `Ctrl+Shift+M` or type it between two `$`. For one on its own line, choose *Formula* in the `/` menu.

$$ t = \frac{\bar{x} - \mu}{s / \sqrt{n}} $$ {#eq:t}

You see the source only while the caret is in the formula. Type `\` for a list of commands; a mistake is underlined and explained. *Equation label…* gives the formula a number, to refer to it as @eq:t.

## Code

Type three backquotes and `Enter`. *Change the language of the code…* sets the colours, and *Copy the code block* copies it.

```python
def t(mean, mu, s, n):
    """Student's t for one sample."""
    return (mean - mu) / (s / n ** 0.5)
```

`Ctrl+Enter` leaves the block.

## Footnotes

Choose *Footnote* in the `/` menu.[^1] A click on its number opens the note for editing.

## Citations

The sources are in a BibTeX file, in the library. *Insert citation…* asks for this file the first time, then lists its works; after that, typing `@` lists them too. The test in @eq:t comes from a famous article [@student1908], and the sample library has [[The probable error of a mean|its full text]].

The file is named in the property `bibliography`, and the style in `csl`: `apa`, `ieee`, `nature`, `chicago-author-date` and many others are built in. See [[Document properties]]. The list of the works cited is added when you [[Import and export|export]] the document.

[^1]: The notes are at the end of the document. *Delete unused footnotes* removes those that nothing refers to.
