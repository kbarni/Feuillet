---
title: Das Feuillet-Handbuch
description: Wie Sie Feuillet benutzen, von der ersten Seite bis zum eigenen Wiki.
---

Drücken Sie `Ctrl+P` und tippen Sie, was Sie tun möchten: Feuillet zeigt die passenden Befehle mit ihren Tastenkürzeln. Der Rest dieser Seite ist für alle, die mehr wissen möchten.

Dieses Handbuch beschreibt Feuillet 1.7 mit den Namen der deutschen Oberfläche; die Bilder zeigen die englische. Die Tasten heißen hier wie in der App: `Ctrl` ist die Taste Strg, `Shift` die Umschalttaste, `Enter` die Eingabetaste. Auf einem Mac ist `Ctrl` die Befehlstaste. Denselben Text gibt es auf Englisch als [Wiki aus verknüpften Seiten](https://github.com/kbarni/Feuillet/tree/main/docs/sample), zum Öffnen in Feuillet und zum Üben.

## Beginnen {#part-start}

### Erste Schritte {#first-steps}

#### Einen Ordner wählen {#first-steps-choose-a-folder}

Feuillet bewahrt Ihre Dokumente als einfache Markdown-Dateien in einem Ordner Ihrer Wahl auf, der [Bibliothek](#glossary). Es gibt kein Konto und keinen Server. Drücken Sie `Ctrl+O`, um den Ordner zu wählen oder zu wechseln. Die früher benutzten Ordner stehen im Menü unter dem Namen der Bibliothek, oben in der Seitenleiste.

#### Die erste Seite schreiben {#first-steps-write-your-first-page}

1. Drücken Sie `Ctrl+N`. Ein Dokument namens *Ohne Titel* öffnet sich, auf der obersten Ebene der Bibliothek.
2. Tippen Sie `#` und ein Leerzeichen, dann einen Titel, dann `Enter`.
3. Schreiben Sie. Tippen Sie `/` in einer neuen Zeile, um zu sehen, was eine Seite noch enthalten kann.
4. Drücken Sie `F2`, um dem Dokument seinen Namen zu geben.

Speichern müssen Sie nicht: Feuillet tut es eine halbe Sekunde nach dem letzten Tastendruck, und die Statusleiste unten zeigt *Gespeichert*. Mehr dazu unter [Speichern und frühere Versionen](#saving-and-earlier-versions).

#### Jeden Befehl finden {#first-steps-find-any-command}

Drücken Sie `Ctrl+P` und tippen Sie ein paar Buchstaben dessen, was Sie suchen. Das ist die [Palette](#glossary): Sie zeigt jeden Befehl mit seinem Tastenkürzel und jedes Dokument der Bibliothek. Wenn Sie sich nur ein Tastenkürzel merken, dann dieses.

![Die Palette, nach einem Wort gefiltert](palette)

#### Das Fenster kennenlernen {#first-steps-know-the-window}

- **Die Seitenleiste** links hat vier Tabs: *Ordner*, *Inhalt*, *Suche* und *Eigenschaften*. `F9` blendet sie ein oder aus.
- **Runde Schaltflächen** unten im Streifen links öffnen die Palette, die Einstellungen, das Handbuch (`F1`, auf Englisch) und *Über Feuillet*. Das Handbuch öffnet sich als eigener Ordner, eine Kopie zum Ausprobieren; zurück zu Ihrem Ordner kommen Sie über die Palette (`Ctrl+P`).
- **Die Seite** ist in der Mitte.
- **Die Statusleiste** unten sagt, ob das Dokument gespeichert ist, und zählt seine Wörter und Zeichen. Ist Text ausgewählt, zählt sie auch die Auswahl. Rechts stehen die Sprache des Dokuments und der Zoom.

#### Nach Ihrem Geschmack {#first-steps-make-it-yours}

`Ctrl+,` öffnet die Einstellungen: Design, Schriften, Sprache der Oberfläche, Rechtschreibung, Typografie und den [Schreibassistenten](#writing-assistant). Eine Änderung gilt sofort.

![Die Einstellungen](settings)

## Schreiben {#part-write}

### In Blöcken schreiben {#writing-in-blocks}

Eine Seite ist ein Stapel von [Blöcken](#glossary): ein Absatz, eine Überschrift, ein Listenpunkt, eine Tabelle, ein Bild. Sie können die Art eines Blocks ändern oder ihn verschieben, ohne ihn neu zu tippen.

#### Einen Block hinzufügen {#writing-in-blocks-add-a-block}

Es gibt drei Wege, und alle führen zum selben Ergebnis.

- Tippen Sie `/` und wählen Sie aus dem Menü. Tippen Sie weiter, um es zu filtern: `/tab` findet *Tabelle*.
- Tippen Sie das Markdown-Kürzel am Anfang einer Zeile.
- Führen Sie einen Befehl wie *In Überschrift 1 umwandeln* aus, über die Palette (`Ctrl+P`) oder mit seinem Tastenkürzel.

![Das Menü, das sich beim Tippen eines Schrägstrichs öffnet](slash)

Die Kürzel für den Anfang einer Zeile, jeweils gefolgt von einem Leerzeichen:

| Eingabe        | Ergebnis                     |
|:---------------|:-----------------------------|
| `#` `##` `###` | Eine Überschrift, Ebene 1 bis 3 |
| `-`            | Eine Aufzählung              |
| `1.`           | Eine nummerierte Liste       |
| `[]`           | Eine Checkliste              |
| `>`            | Ein Zitat                    |
| `[!tip]`       | Ein Kasten                   |

Drei weitere brauchen kein Leerzeichen: `---` ergibt eine Trennlinie, und drei Backticks oder `$$`, dann `Enter`, beginnen einen Codeblock oder eine Formel.

#### Listen {#writing-in-blocks-lists}

- `Tab` rückt einen Punkt eine Ebene tiefer,
  - so wie diesen,
- und `Shift+Tab` holt ihn zurück.

1. Nummerierte Punkte zählen sich selbst.
2. Verschieben Sie einen, und die Nummern ziehen mit.

- [x] Ein Punkt der Checkliste wird mit einem Klick auf sein Kästchen abgehakt
- [ ] oder mit `Ctrl+Enter`.

> Ein Zitat hebt sich vom Text ringsum ab.

`Shift+Enter` beginnt eine neue Zeile im selben Block.

#### Blöcke verschieben und kopieren {#writing-in-blocks-move-and-copy-blocks}

`Alt+↑` und `Alt+↓` schieben einen Block an seinen Nachbarn vorbei. Mit `Shift` dazu bewegt sich der ganze Abschnitt: die Überschrift und alles darunter. `Ctrl+Shift+D` dupliziert einen Block, und `Ctrl+Shift+K` löscht ihn.

Zeigen Sie mit der Maus auf einen Block: Am Rand erscheinen sechs Punkte. Ziehen Sie daran, um den Block zu verschieben, oder klicken Sie darauf für sein Menü. Es enthält dieselben Aktionen sowie *Umwandeln in* und *Link zu diesem Block kopieren*.

> [!tip] Eine lange Seite über ihren Inhalt umordnen
> `Ctrl+Shift+O` zeigt die Überschriften. Ziehen Sie eine davon, oder drücken Sie darauf `Alt+↑`, und ihr ganzer Abschnitt bewegt sich. Siehe [Der Inhalt](#finding-things-the-outline).

`Ctrl+Z` macht rückgängig, und `Ctrl+Shift+Z` wiederholt, auch beim Verschieben.

### Mindmap {#mind-map}

`Ctrl+M` zeigt das Dokument als Mindmap: links der Titel, nach rechts verzweigt seine Überschriften und Listen. Drücken Sie noch einmal `Ctrl+M` oder `Esc`, um zur Seite zurückzukehren. Nichts wird umgewandelt: Mindmap und Seite sind zwei Ansichten derselben Datei, eine fertige Mindmap ist also die Gliederung Ihres Textes.

![Eine Mindmap und die Seite, die sie zugleich ist](map)

#### Ideen festhalten {#mind-map-put-your-ideas-down}

1. Erstellen Sie ein Dokument (`Ctrl+N`) und drücken Sie `Ctrl+M`.
2. Tippen Sie die Hauptidee.
3. `Tab` fügt eine Idee darunter hinzu, `Enter` eine daneben.

In einer leeren Idee ordnet `Tab` sie der darüberliegenden unter, und `Enter` rückt sie eine Ebene heraus. `Backspace` (Rücktaste) entfernt sie.

#### Listen und Kästchen {#mind-map-lists-and-checkboxes}

Ideen sind zuerst Überschriften und ab der vierten Ebene Listenpunkte. `Ctrl+Shift+9` macht aus einer Idee ein Kästchen zum Abhaken, `Ctrl+Shift+8` einen Listenpunkt; danach hinzugefügte Ideen sind von derselben Art. `Ctrl+Alt+1` macht wieder eine Überschrift daraus.

#### Ideen ordnen {#mind-map-put-them-in-order}

- Ziehen Sie eine Idee auf eine andere, um sie dort einzuordnen, mit allem, was darunter liegt.
- `Alt+↑` und `Alt+↓` verschieben sie unter ihren Nachbarn.
- `Alt+Shift+→` ordnet sie der darüberliegenden Idee unter, `Alt+Shift+←` rückt sie heraus.

`Ctrl+Z` macht all das rückgängig.

#### Dann schreiben {#mind-map-then-write}

Der Text, den Sie unter eine Überschrift schreiben, erscheint als zwei graue Zeilen auf ihrer Karte und bewegt sich mit ihr. Eine solche Überschrift kann kein Listenpunkt werden, denn dort ist kein Platz für den Text.

Ziehen Sie den Hintergrund, um sich umzusehen, und halten Sie beim Drehen des Mausrads `Ctrl` gedrückt, um zu zoomen.

### Text formatieren {#formatting-text}

Wählen Sie Text aus, und darüber erscheint eine Symbolleiste. Die Tastatur leistet dasselbe, ebenso das Tippen der Markdown-Zeichen.

![Die Symbolleiste über ausgewähltem Text](toolbar)

| Ergebnis              | Tastenkürzel   | Oder tippen Sie          |
|:----------------------|:---------------|:-------------------------|
| **Fett**              | `Ctrl+B`       | `**fett**`               |
| *Kursiv*              | `Ctrl+I`       | `*kursiv*`               |
| <u>Unterstrichen</u>  | `Ctrl+U`       |                          |
| ~~Durchgestrichen~~   | `Ctrl+Shift+X` | `~~durchgestrichen~~`    |
| ==Hervorgehoben==     | `Ctrl+Shift+H` | `==hervorgehoben==`      |
| `Code`                | `Ctrl+E`       | ein Backtick auf jeder Seite |

Die Zeichen verschwinden, sobald der Text formatiert ist.

#### Links ins Web {#formatting-text-links-to-the-web}

Wählen Sie Text aus, drücken Sie `Ctrl+K` und geben Sie die Adresse an; oder fügen Sie eine Adresse über dem ausgewählten Text ein; oder tippen Sie `[Text](Adresse)`. `Ctrl` und ein Klick öffnen den Link in Ihrem Browser.

Für Links zwischen Ihren eigenen Dokumenten siehe [Links und Wiki-Seiten](#links-and-wiki-pages).

#### Einfügen {#formatting-text-paste}

Text, der aus einer Webseite oder einer Textverarbeitung kopiert wurde, behält seine Überschriften, Listen, Tabellen und Links, als saubere Blöcke. `Ctrl+Shift+V` fügt nur den Text ein.

#### Eigene Notizen {#formatting-text-notes-to-self}

Für alles, was nicht für den Leser bestimmt ist (ein Datum prüfen, eine Szene neu schreiben), drücken Sie `Ctrl+Shift+N` oder wählen Sie *Eigene Notiz* im Menü `/`. Tippen Sie die Notiz, dann `Enter`. Setzen Sie den Cursor auf eine Notiz, um sie zu ändern.

Notizen sind nur auf der Seite zu sehen: Sie stehen in keinem Export und zählen nicht als Wörter. In der Datei sind es Kommentare, `<!-- Datum prüfen -->`: Wer die `.md`-Datei bekommt, kann sie lesen.

#### Das Markdown ansehen {#formatting-text-see-the-markdown}

`Ctrl+/` zeigt das Dokument, wie es in der Datei steht, zum Lesen und Kopieren. `Escape` führt zur Seite zurück.

![Der Markdown-Quelltext einer Seite](source)

### Kästen und Aufklappblöcke {#callouts-and-toggles}

#### Kästen {#callouts-and-toggles-callouts}

Ein Kasten hebt sich vom Text ab. Tippen Sie `[!tip]` und ein Leerzeichen am Anfang einer Zeile, wählen Sie *Kasten* im Menü `/`, oder führen Sie *In einen Kasten setzen* für ausgewählte Blöcke aus.

> [!note] Notiz
> Eine Bemerkung neben dem Text.

> [!tip] Tipp
> Etwas, das Zeit spart.

> [!warning] Warnung
> Etwas, bei dem Vorsicht geboten ist.

> [!question] Frage
> Etwas, das noch offen ist.

Es gibt zehn Arten: Notiz (`note`), Info, Tipp (`tip`), Warnung (`warning`), Gefahr (`danger`), Erfolg (`success`), Frage (`question`), Zitat (`quote`), Beispiel (`example`) und Zusammenfassung (`abstract`). *Art des Kastens ändern…* in der Palette macht aus einer die andere.

Ein Kasten kann mehrere Blöcke enthalten:

> [!example] Bevor Sie eine Seite weitergeben
> - [ ] Die Links führen irgendwohin
> - [ ] Die Bilder haben Beschriftungen
>
> Auch der letzte Absatz ist im Kasten. *Aus dem Kasten herausnehmen* entfernt den Kasten und behält seinen Inhalt.

#### Aufklappblöcke {#callouts-and-toggles-toggles}

Ein Aufklappblock ist ein Kasten, der sich zuklappen lässt. Tippen Sie `[!note]-` und ein Leerzeichen, oder wählen Sie *Aufklappblock* im Menü `/`. `Ctrl+Shift+T` oder ein Klick auf den Pfeil klappt ihn zu und auf.

> [!question]- Wozu ist das gut? Aufklappen, um die Antwort zu lesen
> Für Einzelheiten, die nicht alle brauchen: einen Beweis, eine lange Liste, die Lösung einer Aufgabe.

Das Zuklappen am Bildschirm ändert die Datei nicht. In der Datei bedeutet ein `-` nach der Art, dass der Block zugeklappt geöffnet wird, und ein `+`, dass er aufgeklappt geöffnet wird.

### Tabellen und Bilder {#tables-and-pictures}

#### Tabellen {#tables-and-pictures-tables}

Tippen Sie `/table`. `Tab` geht zur nächsten Zelle und fügt in der letzten eine Zeile hinzu. `Enter` geht eine Zeile nach unten und aus der letzten Zeile hinaus aus der Tabelle.

| Parzelle | Blätter | Höhe (cm) |
|:---------|--------:|----------:|
| Nord     | 12      | 31,5      |
| Süd      | 17      | 42,0      |

Zeigen Sie auf eine Tabelle und klicken Sie auf die drei Punkte darüber, oder führen Sie *Tabellenoptionen…* aus, um Zeilen und Spalten hinzuzufügen, zu verschieben oder zu löschen, zu sortieren, auszurichten oder Beschriftung und Label zu schreiben. `Alt+Shift+←` und `Alt+Shift+→` verschieben eine Spalte. Sie können auch Zellen einfügen, die Sie aus einer Tabellenkalkulation kopiert haben.

#### Verbundene Zellen {#tables-and-pictures-merged-cells}

Wählen Sie mehrere Zellen aus und führen Sie *Ausgewählte Zellen verbinden* aus; *Verbundene Zelle teilen* macht es rückgängig.

#### Bilder {#tables-and-pictures-pictures}

Tippen Sie `/image`, ziehen Sie eine Datei auf die Seite, oder fügen Sie ein Bild ein. Feuillet kopiert es in den Ordner `attachments` neben dem Dokument.

Tippen Sie die Bildunterschrift direkt unter das Bild. *Bildeigenschaften…* legt Breite, Ausrichtung und Label fest.

#### Darauf verweisen {#tables-and-pictures-refer-to-them}

Geben Sie einer Tabelle oder einem Bild ein Label, und sie bekommen eine Nummer. Tippen Sie dann `@` und wählen Sie das Label aus der Liste: Die Seite zeigt „Tabelle 1“ oder „Abb. 2“. Fügen Sie vor den anderen eine Tabelle hinzu, ziehen alle Nummern mit. `Ctrl` und ein Klick auf einen Verweis führen zu seinem Ziel.

### Formeln, Code und Zitate {#formulas-code-and-citations}

#### Formeln {#formulas-code-and-citations-formulas}

Formeln werden in LaTeX geschrieben. Für eine Formel in der Zeile, etwa $s / \sqrt{n}$, drücken Sie `Ctrl+Shift+M` oder tippen sie zwischen zwei `$`. Für eine Formel in einer eigenen Zeile wählen Sie *Formel* im Menü `/`.

$$ t = \frac{\bar{x} - \mu}{s / \sqrt{n}} $$

Den Quelltext sehen Sie nur, solange der Cursor in der Formel steht. Tippen Sie `\` für eine Liste der Befehle; ein Fehler wird unterstrichen und erklärt. *Label der Gleichung…* gibt der Formel eine Nummer, um im Text als „Gl. 1“ darauf zu verweisen.

#### Code {#formulas-code-and-citations-code}

Tippen Sie drei Backticks und `Enter`. *Sprache des Codes ändern…* legt die Farben fest, und *Codeblock kopieren* kopiert ihn.

```python
def t(mean, mu, s, n):
    """Student's t for one sample."""
    return (mean - mu) / (s / n ** 0.5)
```

`Ctrl+Enter` verlässt den Block.

#### Fußnoten {#formulas-code-and-citations-footnotes}

Wählen Sie *Fußnote* im Menü `/`. Ein Klick auf ihre Nummer öffnet die Fußnote zum Bearbeiten. *Unbenutzte Fußnoten löschen* entfernt jene, auf die nichts verweist.

#### Zitate {#formulas-code-and-citations-citations}

Die Quellen stehen in einer BibTeX-Datei in der Bibliothek. *Zitat einfügen …* fragt beim ersten Mal nach dieser Datei und zeigt dann ihre Werke; danach zeigt auch die Eingabe von `@` sie an.

Die Datei steht in der Eigenschaft `bibliography` und der Stil in `csl`: `apa`, `ieee`, `nature`, `chicago-author-date` und viele andere sind eingebaut. Siehe [Dokumenteigenschaften](#document-properties). Die Liste der zitierten Werke kommt hinzu, wenn Sie das Dokument [exportieren](#import-and-export).

### Rechtschreibung und Typografie {#spelling-and-typography}

#### Rechtschreibung und Grammatik {#spelling-and-typography-spelling-and-grammar}

Fehler werden beim Schreiben unterstrichen. `F7` geht zum nächsten, und `Ctrl+.` bietet Korrekturen an oder nimmt das Wort in Ihr Wörterbuch auf.

Feuillet benutzt die auf Ihrem Computer installierten Hunspell-Wörterbücher. Die Wörter, die Sie hinzugefügt haben, stehen in den Einstellungen (`Ctrl+,`) unter *Rechtschreibung*, wo Sie sie entfernen können.

Die Grammatik wird nur in englischen Dokumenten geprüft. All das geschieht auf Ihrem Computer; nichts wird gesendet.

> [!tip] Sagen Sie jedem Dokument seine Sprache
> Die Eigenschaft `lang` (`en`, `en-GB`, `de`…) entscheidet, welches Wörterbuch benutzt wird. Siehe [Eigenschaften, die Feuillet benutzt](#document-properties-properties-feuillet-uses). Die Sprache der Oberfläche ist eine eigene Einstellung.

#### Typografie {#spelling-and-typography-typography}

Beim Tippen setzt Feuillet die typografischen Zeichen an die Stelle derer der Tastatur:

- `"Wort"` bekommt die Anführungszeichen der Sprache des Dokuments: „Wort“ auf Deutsch, “word” auf Englisch, « mot » auf Französisch, „szó” auf Ungarisch… In den Einstellungen lässt sich auch eine Art für alle Dokumente wählen,
- der Apostroph wird zu ’,
- wenn Sie es einschalten, werden `->`, `<-`, `<->`, `=>` und `<=>` zu den Pfeilen →, ←, ↔, ⇒ und ⇔.

In einem französischen Dokument außerdem:

- geschützte Leerzeichen vor `: ; ! ?` und innerhalb von « »,
- aus drei Punkten wird …, aus zwei oder drei Bindestrichen ein Gedankenstrich.

Code, Formeln und Links bleiben unverändert.

Jede Regel lässt sich in den Einstellungen unter *Typografie* abschalten. `Ctrl+Z` direkt nach einer Änderung nimmt nur diese Änderung zurück.

### Konzentration und Ziele {#concentration-and-goals}

#### Eine ruhige Seite {#concentration-and-goals-a-quiet-page}

- **Der Fokusmodus** (`F8`) blendet alles ab außer dem Block, an dem Sie schreiben.
- **Der Schreibmaschinenmodus** (`Shift+F8`) hält die Zeile, an der Sie schreiben, in der Mitte des Fensters.
- **`F9`** blendet die Seitenleiste aus.
- **Der Zoom** (`Ctrl++`, `Ctrl+-`) zeigt das Dokument größer oder kleiner, `Ctrl+0` wieder in normaler Größe. Die Statusleiste zeigt den Zoom; ein Klick darauf stellt 100 % wieder her. Die Datei und ihre Exporte ändern sich nicht.

![Der Fokusmodus: Nur der aktuelle Block tritt hervor](focus)

#### Ein Ziel für ein Dokument {#concentration-and-goals-a-goal-for-a-document}

*Wortziel festlegen…* in der Palette bestimmt, wie viele Wörter das Dokument haben soll. Die Statusleiste zeigt, wie weit Sie sind. Das Ziel ist die Eigenschaft `word-goal` des Dokuments und wandert deshalb mit der Datei.

#### Ein Ziel für jeden Tag {#concentration-and-goals-a-goal-for-each-day}

*Tagesziel festlegen…* zählt die Wörter, die Sie heute in allen Dokumenten schreiben, abzüglich der gelöschten. Es ist aus, bis Sie es festlegen, und Feuillet führt nicht Buch über frühere Tage.

## Ein Wiki aufbauen {#part-build-a-wiki}

### Links und Wiki-Seiten {#links-and-wiki-pages}

Ein Wiki ist eine Sammlung von Seiten, die aufeinander verweisen. In Feuillet kann jedes Dokument der [Bibliothek](#glossary) eine solche Seite sein: Einzuschalten gibt es nichts.

#### Auf eine Seite verlinken {#links-and-wiki-pages-link-to-a-page}

Tippen Sie `[[`, und eine Liste der Dokumente der Bibliothek öffnet sich. Tippen Sie ein paar Buchstaben, wählen Sie mit den Pfeiltasten und drücken Sie `Enter`.

| Eingabe                          | Der Link führt zu                           |
|:---------------------------------|:--------------------------------------------|
| `[[Glossar]]`                    | einem Dokument                              |
| `[[Suchen#Der Inhalt]]`          | einer Überschrift in einem Dokument         |
| `[[Glossar#^rueckverweis]]`      | einem Absatz oder Listenpunkt               |
| `[[#Rückverweise]]`              | einer Überschrift derselben Seite           |
| `[[Glossar\|die Wortliste]]`     | einem Dokument, mit eigenen Worten angezeigt |

Tippen Sie nach dem Namen eines Dokuments `#`, um eine seiner Überschriften zu wählen.

#### Einem Link folgen {#links-and-wiki-pages-follow-a-link}

Halten Sie `Ctrl` gedrückt und klicken Sie, oder setzen Sie den Cursor auf den Link und drücken Sie `Alt+Enter`. `Alt+←` führt dorthin zurück, wo Sie waren, `Alt+→` wieder vorwärts. Auf einem Mac sind es `Cmd+[` und `Cmd+]`.

#### Eine Seite aus einem Link erstellen {#links-and-wiki-pages-create-a-page-from-a-link}

Schreiben Sie zuerst den Link und später die Seite. Trägt kein Dokument den Namen, den Sie nach `[[` tippen, bietet die Liste an, es zu erstellen. Sie können den Link auch so stehen lassen: Er wird anders gezeichnet, weil es sein Ziel noch nicht gibt, und wenn Sie ihm folgen, fragt Feuillet, ob das Dokument erstellt werden soll.

So wächst ein Wiki ganz leicht: Schreiben Sie eine Seite, verlinken Sie die Wörter, die eine eigene verdienen, und füllen Sie diese, wenn Sie etwas zu sagen haben.

#### Auf einen Absatz verlinken {#links-and-wiki-pages-link-to-a-paragraph}

Setzen Sie den Cursor in einen Absatz oder Listenpunkt und führen Sie *Link zu diesem Block kopieren* aus, über die Palette oder das Menü des Blocks (die sechs Punkte). Fügen Sie den Link ein, wo Sie wollen.

Feuillet hängt dann einen kurzen Namen an diesen Block an, etwa `^a1b2c3`. Er bleibt verborgen, bis der Cursor darauf steht, und fehlt in Exporten. Sie können auch selbst einen tippen.

#### Rückverweise {#links-and-wiki-pages-backlinks}

`Ctrl+Shift+L` zeigt jedes Dokument, das auf das gerade gelesene verweist, mit dem Text um jeden Link. Sie stehen unter dem Inhalt, bei *Verlinkt von*. Klicken Sie auf eines, um dorthin zu gehen.

![Die Dokumente, die auf das Glossar verweisen](backlinks)

Rückverweise schreiben Sie nie selbst: Ein Link von einer Seite genügt, um den Weg in beide Richtungen zu finden.

#### Namen {#links-and-wiki-pages-names}

Ein Link braucht nur den Namen des Dokuments, in welchem Ordner es auch liegt und ohne Rücksicht auf Groß- und Kleinschreibung. Haben zwei Dokumente denselben Namen, gewinnt das im selben Ordner; um das andere zu wählen, schreiben Sie auch seinen Ordner dazu, etwa `[[Handbuch/Glossar]]`.

Wenn Sie eine Seite umbenennen oder verschieben, bietet Feuillet an, die Links darauf anzupassen: siehe [Umbenennen und verschieben](#organising-the-library-rename-and-move).

#### Dem Wiki eine Form geben {#links-and-wiki-pages-shape-your-wiki}

- Geben Sie ihm eine Seite, mit der man beginnt.
- Beschränken Sie jede Seite auf ein Thema, und geben Sie ihr einen Namen, den Sie tippen würden.
- Erklären Sie einen Begriff einmal, an einer Stelle, und verlinken Sie dorthin: Dafür ist das [Glossar](#glossary) da.
- Beginnen oder beenden Sie jede Seite mit einem Link zurück zum Anfang.
- Nehmen Sie die Startseite in Ihre [Favoriten](#organising-the-library-favourites-and-recent-documents) auf.

### Die Bibliothek ordnen {#organising-the-library}

Die Bibliothek ist ein gewöhnlicher Ordner auf Ihrem Computer. `Ctrl+Shift+E` zeigt ihre Dokumente in der Seitenleiste, und was Sie dort tun, geschieht mit den Dateien.

#### Ordner {#organising-the-library-folders}

Ordner helfen, Themen zu trennen, aber Links hängen nicht davon ab: Ein Link findet sein Dokument in jedem Ordner.

Um einen Ordner anzulegen, verschieben Sie ein Dokument dorthin: Führen Sie *Dokument oder Ordner in einen anderen Ordner verschieben…* aus und tippen Sie einen neuen Namen. Ordner ohne Dokumente werden nicht angezeigt.

#### Umbenennen und verschieben {#organising-the-library-rename-and-move}

- `F2` benennt das geöffnete Dokument um, oder die in der Seitenleiste gewählte Zeile.
- Um ein Dokument oder einen Ordner zu verschieben, ziehen Sie es in einen anderen Ordner, oder benutzen Sie sein Menü (Rechtsklick).
- `Delete` (Entf) schickt es in der Seitenleiste in den Papierkorb Ihres Systems.

Verweisen andere Seiten auf das, was Sie umbenannt oder verschoben haben, fragt Feuillet: *Links anpassen* oder *So lassen*. Nur die Namen in den Links ändern sich. Die Bilder und die früheren Versionen folgen dem Dokument.

> [!warning] In Feuillet umbenennen
> Benennen Sie eine Datei mit einem anderen Programm um, werden die Links darauf nicht angepasst, und ihr Versionsverlauf beginnt von vorn.

#### Vorlagen {#organising-the-library-templates}

Eine Vorlage ist ein gewöhnliches Dokument im Ordner *Vorlagen* der Bibliothek. *Eine Kopie als Vorlage speichern*, in der Palette, legt eine dort ab, und *Neues Dokument aus einer Vorlage…* macht daraus ein Dokument, nachdem es nach dem Namen gefragt hat.

In einer Vorlage stehen `{{title}}`, `{{date}}` und `{{time}}` für den Namen des neuen Dokuments, den Tag (`2026-12-30`) und die Uhrzeit. Das geht auch in den Eigenschaften.

#### Favoriten und zuletzt geöffnete Dokumente {#organising-the-library-favourites-and-recent-documents}

*Dokument zu den Favoriten hinzufügen oder daraus entfernen* setzt eine Seite oben in die Seitenleiste, ein guter Platz für die Startseite eines Wikis. Die zuletzt geöffneten Dokumente stehen unter den Favoriten.

#### Mehrere Bibliotheken {#organising-the-library-several-libraries}

Es wird immer eine Bibliothek angezeigt. `Ctrl+O` öffnet eine andere; die früher benutzten stehen im Menü unter dem Namen der Bibliothek und in der Palette. Links und Suche bleiben innerhalb einer Bibliothek.

#### Andere Programme {#organising-the-library-other-programs}

Die Dateien sind einfaches Markdown, also können andere Editoren sie öffnen und Git oder ein synchronisierter Ordner sie aufbewahren. Die Links werden wie in Obsidian geschrieben. Siehe [Änderungen durch andere Programme](#saving-and-earlier-versions-changes-by-other-programs).

### Suchen {#finding-things}

| Gesucht                             | Drücken Sie    |
|:------------------------------------|:---------------|
| Ein Dokument oder ein Befehl        | `Ctrl+P`       |
| Ein Text in allen Dokumenten        | `Ctrl+Shift+F` |
| Ein Text in diesem Dokument         | `Ctrl+F`       |
| Eine Überschrift dieses Dokuments   | `Ctrl+Shift+O` |
| Die Seiten, die hierher verweisen   | `Ctrl+Shift+L` |

#### Ein Dokument {#finding-things-a-document}

Öffnen Sie die [Palette](#glossary) mit `Ctrl+P` und tippen Sie einen Teil des Namens. Ein paar Buchstaben in der richtigen Reihenfolge genügen. Solange nichts getippt ist, beginnt sie mit den zuletzt geöffneten Dokumenten.

#### Ein Text in der Bibliothek {#finding-things-a-text-in-the-library}

`Ctrl+Shift+F` durchsucht jedes Dokument und gruppiert die Ergebnisse nach Dokument. Großbuchstaben und Akzente spielen keine Rolle, es sei denn, Sie haken *Groß-/Kleinschreibung und Akzente beachten* an: „eleve“ findet „Élève“. *Ganze Wörter* lässt Wortteile weg.

![Suche in der ganzen Bibliothek](search)

Um nur einen Ordner zu durchsuchen, öffnen Sie sein Menü in der Seitenleiste und wählen Sie *In diesem Ordner suchen*.

#### Ein Text im Dokument {#finding-things-a-text-in-the-document}

`Ctrl+F` sucht, `F3` und `Shift+F3` gehen zum nächsten und zum vorigen Treffer. `Ctrl+H` ersetzt einen Treffer oder alle; `Ctrl+Z` macht *Alle ersetzen* in einem Schritt rückgängig.

#### Der Inhalt {#finding-things-the-outline}

`Ctrl+Shift+O` listet die Überschriften des Dokuments auf und markiert den Abschnitt, in dem Sie sind. `Enter` oder ein Klick führt zu einer Überschrift. Ziehen Sie eine, um ihren ganzen Abschnitt zu verschieben, oder drücken Sie darauf `Alt+↑` oder `Alt+↓`.

### Dokumenteigenschaften {#document-properties}

Eigenschaften sind Angaben zu einem Dokument: sein Titel, seine Schlagwörter, seine Sprache. `Ctrl+Shift+I` zeigt sie in der Seitenleiste, wo Sie sie ändern, hinzufügen und entfernen können. Sie stehen am Anfang der Datei und wandern deshalb mit ihr.

![Die Eigenschaften eines Dokuments](properties)

#### Eigenschaften, die Feuillet benutzt {#document-properties-properties-feuillet-uses}

| Eigenschaft               | Was sie bewirkt                                                                                           |
|:--------------------------|:----------------------------------------------------------------------------------------------------------|
| `title`, `author`, `tags` | Werden in die exportierten Dateien geschrieben                                                            |
| `description`, `date`     | Werden in Word- und OpenDocument-Dateien geschrieben                                                      |
| `lang`                    | Bestimmt das Wörterbuch, die Typografie und die Wörter „Abb.“ und „Tabelle“ in Verweisen     |
| `bibliography`, `csl`     | Die Datei mit Ihren Quellen und der Stil der Zitate                                                       |
| `word-goal`               | Die Zahl der Wörter, die erreicht werden soll                                                             |
| `layout`                  | `book` setzt die Exporte wie einen Roman, `manuscript` so, wie Verlage es verlangen                       |
| `subtitle`                | Eine zweite Zeile auf der Titelseite eines Buchs oder Manuskripts                                         |
| `title-page`              | `false` lässt die Titelseite weg                                                                          |
| `toc`                     | `true` gibt Exporten als Buch ein Inhaltsverzeichnis                                                      |
| `contact`                 | Name und Anschrift am Anfang eines Manuskripts: Text oder eine Liste mit je einer Zeile                   |

Der `title` hilft auch, eine Seite zu finden: Die Liste, die sich nach `[[` öffnet, durchsucht ihn neben dem Dateinamen.

#### Eigene Eigenschaften {#document-properties-properties-of-your-own}

Fügen Sie weitere hinzu, die Sie brauchen, etwa `status`. Feuillet behält sie und macht nichts damit. *Als YAML bearbeiten* zeigt sie, wie sie in der Datei stehen, für Listen von Listen und andere Formen, die die Felder nicht darstellen können.

## Aufbewahren und weitergeben {#part-keep-and-share}

### Speichern und frühere Versionen {#saving-and-earlier-versions}

#### Speichern {#saving-and-earlier-versions-saving}

Feuillet speichert eine halbe Sekunde nach dem letzten Tastendruck. Es schreibt die neue Datei vollständig, bevor es die alte ersetzt, ein Absturz hinterlässt also nie ein halbes Dokument. Ein Dokument zu öffnen, ohne es zu bearbeiten, ändert seine Datei nicht.

Eine schreibgeschützte Datei wird nie ersetzt: Die Statusleiste sagt, dass das Dokument nicht gespeichert ist, und warum. Es wird gespeichert, sobald die Datei wieder beschreibbar ist.

#### Versionsverlauf {#saving-and-earlier-versions-version-history}

`Ctrl+Shift+Y` listet die früheren Versionen des Dokuments auf. Wählen Sie eine, um zu sehen, was sich seither geändert hat, und *Diese Version wiederherstellen*, um zu ihr zurückzukehren. Der jetzige Text wird zuerst gesichert, Sie können es sich also anders überlegen.

![Eine frühere Version, verglichen mit dem Dokument](history)

Eine Version wird aufbewahrt, wenn Sie ein Dokument öffnen, etwa alle fünf Minuten, während Sie es bearbeiten, und wenn Sie es verlassen. Mit der Zeit werden sie ausgedünnt:

| Alter            | Was aufbewahrt wird |
|:-----------------|:--------------------|
| Der letzte Tag   | jede Version        |
| Die letzte Woche | eine pro Stunde     |
| Drei Monate      | eine pro Tag        |
| Älter            | eine pro Woche      |

> [!note] Wo die Versionen liegen
> Nur auf Ihrem Computer, außerhalb Ihrer Bibliothek; sie werden also nicht mit ihr synchronisiert. Sie enthalten den Text, aber nicht die Bilder. *Verlauf dieses Dokuments löschen…* entfernt die des geöffneten Dokuments.

#### Änderungen durch andere Programme {#saving-and-earlier-versions-changes-by-other-programs}

Ändert ein anderes Programm das geöffnete Dokument, lädt Feuillet die Änderung und führt sie mit Ihren zusammen, falls Sie gerade schrieben. Nur wenn beide denselben Absatz geändert haben, fragt es: *Unterschiede anzeigen*, *Meine Version behalten* oder *Version von der Festplatte verwenden*.

#### Ihre Privatsphäre {#saving-and-earlier-versions-your-privacy}

Feuillet hat kein Konto und sammelt nichts. Das Netzwerk benutzt es nur, um Bilder anzuzeigen, die ein Dokument aus dem Web holt, für Links, denen Sie folgen, und für den [Schreibassistenten](#writing-assistant), wenn Sie ihn einrichten. Außerdem fragt es beim Start GitHub, ob es eine neue Version gibt; das lässt sich in den Einstellungen unter *Oberfläche* abschalten.

### Importieren und exportieren {#import-and-export}

Diese Befehle stehen in der Palette: Drücken Sie `Ctrl+P` und tippen Sie *exportieren* oder *importieren*.

#### Exportieren {#import-and-export-export}

| Format                | Gut für                                   |
|:----------------------|:------------------------------------------|
| PDF                   | Drucken und Lesen überall                 |
| Word (`.docx`)        | Die Zusammenarbeit mit Word-Nutzern       |
| OpenDocument (`.odt`) | LibreOffice                               |
| E-Book (`.epub`)      | Lesen auf dem Telefon oder E-Book-Reader  |
| Webseite (`.html`)    | Eine Website oder eine Nachricht          |
| LaTeX (`.tex`)        | Zeitschriften, die es verlangen           |

Bilder werden in die Datei kopiert, außer bei LaTeX, das auf sie verweist. Tabellen und Abbildungen werden nummeriert, und die Zitate stehen im Stil des Dokuments mit der Liste der Werke. Das Dokument selbst wird nicht verändert.

Sie können während eines Exports weiterschreiben: Er enthält das Dokument so, wie es war, als Sie ihn gestartet haben.

> [!note] Links zu anderen Seiten
> Ein Export enthält ein Dokument oder mehrere, die Sie zusammenstellen (siehe unten). Links zu anderen Seiten des Wikis werden zu einfachem Text.

#### Drucken {#import-and-export-print}

*Drucken…*, in der Palette, druckt das Dokument so, wie der PDF-Export es zeigt. Unter Linux öffnet sich das Druckfenster Ihres Desktops; unter Windows und macOS öffnet sich das PDF in Ihrem Betrachter, und Sie drucken es von dort.

#### Bücher und Erzählungen {#import-and-export-books-and-stories}

*Exporte als Buch setzen oder wieder als Bericht*, in der Palette, ist für Romane und Erzählungen gedacht. Absätze haben eine eingezogene erste Zeile und keinen Abstand, eine Trennlinie (`---`) wird zu einem zentrierten `* * *`, und jede Überschrift der Ebene 1 beginnt ein Kapitel auf einer neuen Seite. Die Seite in Feuillet bleibt gleich. Die Wahl ist die Eigenschaft `layout: book` des Dokuments und bleibt so bei der Datei.

Ein Buch mit einem `title` beginnt mit einer Titelseite: Titel, `subtitle` (Untertitel) und `author` (Autor). Die Eigenschaft `title-page: false` lässt sie weg. *Exporten als Buch ein Inhaltsverzeichnis geben oder es entfernen*, in der Palette, führt danach die Überschriften der Ebenen 1 und 2 auf; das ist die Eigenschaft `toc: true`. Word fragt beim Öffnen der Datei, ob das Verzeichnis aktualisiert werden soll: Antworten Sie mit Ja, dann erscheinen die Seitenzahlen. LibreOffice zeigt sie in einer OpenDocument-Datei sofort; in einer Word-Datei klicken Sie mit der rechten Maustaste auf das Verzeichnis und wählen *Verzeichnis aktualisieren*.

In Word und LibreOffice ändern Sie mit den Formatvorlagen *Book Text*, *Book First Paragraph*, *Book Scene Break* und *Überschrift 1* das ganze Buch auf einmal.

#### Manuskripte für Verlage {#import-and-export-manuscripts}

*Exporte als Manuskript für Verlage setzen oder wieder als Bericht*, in der Palette, ergibt die schlichten Seiten, die die meisten Verlage und Zeitschriften verlangen: Times in 12 Punkt, doppelter Zeilenabstand, breite Ränder und oben auf jeder Seite Autor, Titel und Seitenzahl. Auf der ersten Seite stehen Ihr Name und Ihre Anschrift, die ungefähre Zahl der Wörter, der Titel und der Autor. Schreiben Sie Name und Anschrift in die Eigenschaft `contact`, je eine Zeile. Ein Szenenwechsel ist ein zentriertes `#`. Die Wahl ist die Eigenschaft `layout: manuscript`.

#### Ein Buch aus mehreren Dateien {#import-and-export-several-files}

Schreiben Sie jedes Kapitel in ein eigenes Dokument und legen Sie eines für das Buch an, mit einer Zeile je Kapitel:

```
![[Kapitel 1]]

![[Kapitel 2]]
```

Exporte des Buchs und *Drucken…* enthalten anstelle der Zeile den Text des Dokuments, mit seinen Bildern und Fußnoten. Die Kapitel werden aus ihren Dateien gelesen, und keine Datei wird verändert. Es gelten die Eigenschaften des Buchs; die der Kapitel werden weggelassen. Beginnen Sie jedes Kapitel mit einer Überschrift der Ebene 1. Auch ein Kapitel kann aus mehreren Dateien bestehen. Das geht mit jedem Layout. Feuillet sagt Ihnen, wenn es ein Dokument nicht findet.

#### Importieren {#import-and-export-import}

*Dokument importieren (.docx, .odt, .html)…* erstellt ein neues Markdown-Dokument in der Bibliothek, mit den Bildern in `attachments`. Das Original wird nicht verändert. Feuillet sagt Ihnen, was es nicht übernehmen konnte.

### Schreibassistent {#writing-assistant}

Der Assistent bittet ein Sprachmodell, an Ihrem Text zu arbeiten. Er ist **aus**, bis Sie ihn einrichten, und Sie können ohne ihn schreiben.

#### Einrichten {#writing-assistant-set-it-up}

Geben Sie in den Einstellungen (`Ctrl+,`) unter *Schreibassistent* die Adresse eines Servers mit einer OpenAI-kompatiblen API und den Namen eines Modells an. Der Server kann auf Ihrem eigenen Computer laufen, dann verlässt Ihr Text ihn nicht. Der Schlüssel, falls der Server einen braucht, liegt im Schlüsselbund Ihres Systems.

#### Benutzen {#writing-assistant-use-it}

Wählen Sie Text aus, oder setzen Sie den Cursor in einen Absatz, und führen Sie einen Befehl aus der Palette aus:

- *Grammatik und Rechtschreibung korrigieren* (`Ctrl+Shift+G`)
- *Umformulieren*, *Diesen Gedanken ausführen* und *Übersetzen…*
- *Um eine Änderung bitten…* (`Ctrl+Shift+A`), in Ihren eigenen Worten: „mach daraus eine Liste“
- *Eine Frage stellen…* und *Rückmeldung zum Dokument geben*, die nur antworten, in einem Bereich neben der Seite

Nichts ändert sich, bevor Sie zustimmen. Sie können alle Vorschläge annehmen oder nur einige und sie in einem Schritt rückgängig machen.

> [!warning] Was gesendet wird
> Der Text, den der Befehl braucht, geht an den Server, den Sie gewählt haben, und an keinen anderen. Dateinamen, Eigenschaften und Ihre anderen Dokumente werden nie gesendet. Bevor Feuillet ein ganzes Dokument sendet, fragt es nach. Was der Server mit dem Text macht, hängt davon ab, wer ihn betreibt.

### Terminal und Kommandozeile {#terminal-and-command-line}

Feuillet besteht aus drei Programmen, die mit denselben Dateien arbeiten.

#### Die Desktop-App {#terminal-and-command-line-the-desktop-app}

```bash
feuillet ~/Notes
```

Das öffnet eine Bibliothek oder ein einzelnes Dokument. Ohne Ordner öffnet Feuillet die letzte.

#### Im Terminal {#terminal-and-command-line-in-a-terminal}

```bash
feuillet-tui ~/Notes
```

Das ist derselbe Editor ohne Fenster, nützlich über SSH. Er hat die Links, die Suche, den Verlauf und die Palette. Bilder werden als Rahmen dargestellt.

![Das Beispielhandbuch in einem Terminal](terminal)

Viele Terminals können `Ctrl` und `Shift` nicht zusammen senden. `Alt` und ein Buchstabe leisten dann dasselbe, etwa `Alt+F` für die Suche in der Bibliothek und `Alt+L` für die Rückverweise. Die Palette zeigt die Tasten, die funktionieren.

#### In Skripten {#terminal-and-command-line-in-scripts}

```bash
feuillet-cli --library ~/Notes list
feuillet-cli --library ~/Notes search "Rebe"
feuillet-cli --library ~/Notes export "Feldnotizen" notizen.pdf
```

`feuillet-cli --help` listet alle Befehle auf.

#### Für KI-Agenten {#terminal-and-command-line-for-ai-agents}

`feuillet-cli mcp --library ~/Notes` stellt einem KI-Agenten über MCP eine Bibliothek bereit. Der Agent kann nur lesen, es sei denn, Sie fügen `--allow-write` hinzu; der Text vor jeder seiner Änderungen wird im [Versionsverlauf](#saving-and-earlier-versions-version-history) aufbewahrt.

> [!warning] Wählen Sie den Ordner mit Bedacht
> Ein Agent kann das, was er liest, an seinen eigenen Anbieter senden. Geben Sie ihm einen Ordner, der nur enthält, was Sie weitergeben möchten.

## Nachschlagen {#part-look-up}

### Tastenkürzel {#keyboard-shortcuts}

Die Palette (`Ctrl+P`) zeigt das Tastenkürzel jedes Befehls, der eines hat. Auf einem Mac ist `Ctrl` die Befehlstaste.

#### Bibliothek und Seiten {#keyboard-shortcuts-library-and-pages}

| Tastenkürzel    | Aktion                               |
|:----------------|:-------------------------------------|
| `Ctrl+P`        | Palette: Befehle und Dokumente       |
| `Ctrl+N`        | Neues Dokument                       |
| `Ctrl+O`        | Einen anderen Bibliotheksordner öffnen |
| `F2`            | Umbenennen                           |
| `Alt+Enter`     | Dem Link am Cursor folgen            |
| `Alt+←` `Alt+→` | Zurück, vorwärts                     |
| `Ctrl+Shift+F`  | In der Bibliothek suchen             |

#### Seitenleiste und Ansicht {#keyboard-shortcuts-sidebar-and-view}

| Tastenkürzel   | Aktion                          |
|:---------------|:--------------------------------|
| `F9`           | Seitenleiste ein- oder ausblenden |
| `F1`           | Handbuch öffnen                   |
| `Ctrl+Shift+E` | Dokumente des Ordners           |
| `Ctrl+Shift+O` | Inhalt                          |
| `Ctrl+Shift+L` | Rückverweise                    |
| `Ctrl+Shift+I` | Eigenschaften                   |
| `Ctrl+Shift+Y` | Versionsverlauf                 |
| `F8`           | Fokusmodus                      |
| `Shift+F8`     | Schreibmaschinenmodus           |
| `Ctrl++`       | Größerer Text                   |
| `Ctrl+-`       | Kleinerer Text                  |
| `Ctrl+0`       | Text in normaler Größe          |
| `Ctrl+M`       | Mindmap                         |
| `Ctrl+/`       | Markdown-Quelltext              |
| `Ctrl+,`       | Einstellungen                   |

#### Text {#keyboard-shortcuts-text}

| Tastenkürzel   | Aktion                    |
|:---------------|:--------------------------|
| `Ctrl+B`       | Fett                      |
| `Ctrl+I`       | Kursiv                    |
| `Ctrl+U`       | Unterstrichen             |
| `Ctrl+Shift+X` | Durchgestrichen           |
| `Ctrl+Shift+H` | Hervorgehoben             |
| `Ctrl+E`       | Code                      |
| `Ctrl+K`       | Link zu einer Adresse     |
| `Ctrl+Shift+M` | Formel in der Zeile       |
| `Ctrl+Shift+N` | Eigene Notiz              |
| `Ctrl+Shift+V` | Als reinen Text einfügen  |

#### Blöcke {#keyboard-shortcuts-blocks}

| Tastenkürzel                | Aktion                                         |
|:----------------------------|:-----------------------------------------------|
| `Ctrl+Alt+1` bis `3`        | Überschrift 1 bis 3                            |
| `Ctrl+Alt+0`                | Einfacher Text                                 |
| `Ctrl+Shift+7`              | Nummerierte Liste                              |
| `Ctrl+Shift+8`              | Aufzählung                                     |
| `Ctrl+Shift+9`              | Checkliste                                     |
| `Ctrl+Shift+.`              | Zitat                                          |
| `Ctrl+Enter`                | Abhaken oder Haken entfernen                   |
| `Tab` `Shift+Tab`           | Ein- und ausrücken; nächste, vorige Zelle      |
| `Alt+↑` `Alt+↓`             | Block verschieben                              |
| `Alt+Shift+↑` `Alt+Shift+↓` | Abschnitt verschieben                          |
| `Ctrl+Shift+D`              | Duplizieren                                    |
| `Ctrl+Shift+K`              | Löschen                                        |
| `Ctrl+Shift+T`              | Block auf- oder zuklappen                      |

#### Mindmap {#keyboard-shortcuts-mind-map}

| Tastenkürzel                | Aktion                                         |
|:----------------------------|:-----------------------------------------------|
| `Enter`                     | Neue Idee neben dieser                         |
| `Tab`                       | Neue Idee unter dieser                         |
| Pfeiltasten                 | Nächste Idee, vom Rand des Textes aus          |
| `Alt+↑` `Alt+↓`             | Idee verschieben                               |
| `Alt+Shift+→` `Alt+Shift+←` | Der darüberliegenden unterordnen, herausrücken |
| `Ctrl+Shift+8` `9`          | In Listenpunkt, in Kästchen umwandeln          |
| `Ctrl+Alt+1`                | In Überschrift umwandeln                       |
| `Ctrl+Enter`                | Abhaken oder Haken entfernen                   |
| `Ctrl+Shift+K`              | Idee und alles darunter löschen                |
| `Shift+Tab` `Esc`           | Zu den Schaltflächen, zurück zur Seite         |

#### Suchen und korrigieren {#keyboard-shortcuts-find-and-correct}

| Tastenkürzel    | Aktion                                         |
|:----------------|:-----------------------------------------------|
| `Ctrl+F`        | Im Dokument suchen                             |
| `Ctrl+H`        | Suchen und ersetzen                            |
| `F3` `Shift+F3` | Nächster Treffer, voriger Treffer              |
| `F7`            | Nächster Fehler                                |
| `Ctrl+.`        | Fehler korrigieren                             |
| `Ctrl+Shift+G`  | Mit dem Schreibassistenten korrigieren         |
| `Ctrl+Shift+A`  | Den Schreibassistenten um eine Änderung bitten |
| `Ctrl+Z`        | Rückgängig machen                              |
| `Ctrl+Shift+Z`  | Wiederholen                                    |

> [!tip] Französische Tastaturen
> `Ctrl+;` korrigiert ebenfalls, und `Ctrl+:` zeigt ebenfalls den Markdown-Quelltext, denn `.` und `/` brauchen auf einer AZERTY-Tastatur `Shift`.

### Glossar {#glossary}

Die Wörter, die dieses Handbuch für die Dinge in Feuillet benutzt.

- **Anhang**: ein Bild im Ordner `attachments`, neben dem Dokument, das es zeigt. Siehe [Bilder](#tables-and-pictures-pictures).
- **Aufklappblock**: ein Kasten, der sich zuklappen lässt. Siehe [Aufklappblöcke](#callouts-and-toggles-toggles).
- **Bibliothek**: der Ordner, der Ihre Dokumente enthält. Siehe [Die Bibliothek ordnen](#organising-the-library).
- **Block**: ein Stück einer Seite, das sich als Ganzes verschieben und ändern lässt, etwa ein Absatz oder eine Tabelle. Siehe [In Blöcken schreiben](#writing-in-blocks).
- **Eigenschaft**: eine Angabe zu einem Dokument, die am Anfang seiner Datei steht. Siehe [Dokumenteigenschaften](#document-properties).
- **Kasten**: ein Rahmen, der sich vom Text abhebt. Siehe [Kästen und Aufklappblöcke](#callouts-and-toggles).
- **Markdown**: eine Art, formatierten Text in einer einfachen Textdatei zu schreiben, die viele Programme lesen können. Siehe [Das Markdown ansehen](#formatting-text-see-the-markdown).
- **Palette**: die Liste aller Befehle und Dokumente, geöffnet mit `Ctrl+P`. Siehe [Suchen](#finding-things).
- **Rückverweis**: ein Link, von seinem Ziel aus gesehen, also eine Seite, die auf diese verweist. Siehe [Rückverweise](#links-and-wiki-pages-backlinks).
- **Version**: der Text eines Dokuments, wie er zu einem früheren Zeitpunkt war. Siehe [Speichern und frühere Versionen](#saving-and-earlier-versions).
