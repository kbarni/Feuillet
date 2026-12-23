---
title: A tour of Feuillet
tags: [sample, tour]
lang: en
---

# A tour of Feuillet

Write in **blocks**, with *no syntax in the way*: type `/` for a menu, or select text to ==format it==. The file stays plain Markdown, and links to [[Field notes]] like this one work across your folder.[^1]

> [!tip] Everything has a key
> `Ctrl+P` finds every command and every document.

- [x] Measure the leaves
- [ ] Compare with last year

## Write science

Growth follows $h(t) = h_0 e^{kt}$ until the leaf shades itself. The light it catches is then

$$ I = \int_0^{L} I_0\, k\, e^{-k\ell} \, d\ell = I_0 \left( 1 - e^{-kL} \right) $$ {#eq:light}

| Plot  | Leaves | Height (cm) |
|:------|-------:|------------:|
| North | 12     | 31.5        |
| South | 17     | 42.0        |

: Two plots after six weeks {#tbl:plots}

As @tbl:plots and @fig:growth show, the southern plot grows faster, which @eq:light explains.

![Height of the leaves, week by week](attachments/growth.png){#fig:growth width=70%}

## Keep the details

```python
def light(i0, k, leaf_area):
    """Light caught by the leaves."""
    return i0 * (1 - exp(-k * leaf_area))
```

> [!note]- A toggle, for what not everyone needs
> The figures of this document are invented.

1. Export to Word, PDF, ODT, HTML, EPUB or LaTeX.
2. Go back to any earlier version.
3. Open the same file in any other Markdown editor.

[^1]: A note can be edited where it is referenced.
