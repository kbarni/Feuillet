---
title: Tables and pictures
tags: [manual, writing, science]
lang: en-GB
---

# Tables and pictures

*Part of the [[Feuillet manual]]. Next: [[Formulas, code and citations]].*

## Tables

Type `/table`. `Tab` goes to the next cell, and in the last one it adds a row. `Enter` goes down a row, and out of the table from the last one.

| Plot  | Leaves | Height (cm) |
|:------|-------:|------------:|
| North | 12     | 31.5        |
| South | 17     | 42.0        |

: Two plots after six weeks (invented figures) {#tbl:plots}

Point at a table and click the three dots above it, or run *Table options…*, to add, move or delete rows and columns, sort, align, or write the caption and label. `Alt+Shift+←` and `Alt+Shift+→` move a column. You can also paste cells copied from a spreadsheet.

### Merged cells

Select several cells and run *Merge the selected cells*; *Split the merged cell* undoes it.

+-------+-------------+
| Plot  | Height (cm) |
|       +------+------+
|       | May  | June |
+:======+=====:+=====:+
| North | 18.0 | 31.5 |
+-------+------+------+
| South | 24.5 | 42.0 |
+-------+------+------+

: The same plots, month by month {#tbl:months}

## Pictures

Type `/image`, drop a file on the page, or paste a picture. Feuillet copies it to the folder `attachments`, next to the document.

![Height of the leaves, week by week](../attachments/growth.png){#fig:growth width=60%}

Type the caption right under the picture. *Image properties…* sets its width, alignment and label.

## Refer to them

Give a table or a picture a label and it gets a number. Then type `@` and choose it from the list: @tbl:plots, @tbl:months and @fig:growth are references of this kind. If you add a table before the others, every number follows. `Ctrl` and a click on a reference goes to its target.
