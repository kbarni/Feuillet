---
title: Feuillet
description: Eine ruhige Textverarbeitung für Ihren Computer. Sie schreiben in Blöcken, und jedes Dokument ist eine einfache Markdown-Datei in einem Ordner, der Ihnen gehört.
---

# Eine ruhige Textverarbeitung für Ihren Computer

Sie schreiben in Blöcken, und keine Syntax steht im Weg. Jedes Dokument ist eine einfache Markdown-Datei in einem Ordner, der Ihnen gehört. Kein Konto, kein Server, keine Telemetrie.

[Herunterladen](#download) [Handbuch lesen](manual/) [♥ Projekt unterstützen](https://ko-fi.com/kbarni)

![Ein Dokument in Feuillet: ein Titel, ein Kasten, eine Checkliste und eine Formel, daneben die anderen Dokumente des Ordners.](theme)

---

Feuillet begann als Hobbyprojekt, für meine eigenen beruflichen Texte. Es ist kein Klon einer anderen App: Ich habe es aus mehr als zwanzig Jahren Erfahrung in Forschung und Hochschullehre heraus gestaltet. Das Ziel war eine einfache, intuitive Textverarbeitung, die nicht im Weg steht und Sie in Ruhe schreiben lässt.

Man kann es einen Markdown-Editor auf Steroiden nennen: Lange und wissenschaftliche Texte liegen ihm ebenso wie einfache Notizen oder ein Wiki. Es ist freie Software: [Der Code](https://github.com/kbarni/Feuillet) ist offen und steht unter der GPL.

## Was möchten Sie schreiben? {#uses}

- ![Eine Erzählung in Feuillet. Der Fokusmodus blendet alles außer dem aktuellen Absatz ab, eine eigene Notiz kommt hinzu, und die Anführungszeichen erhalten beim Tippen ihre Form.](prose)

  ### Erzählungen und Bücher {#prose}

  Nur der Satz, den Sie gerade schreiben, und nichts zum Klicken.

  - Fokusmodus (`F8`) und Schreibmaschinenmodus
  - Ein Wortziel für den Text und eines für den Tag
  - Eigene Notizen, die nie exportiert werden
  - Die richtigen Anführungszeichen für jede Sprache
  - Eine Mindmap für den Plan
  - Export im Buchsatz, als PDF, Word oder EPUB

- ![Eine in LaTeX getippte Gleichung erscheint als Formel. Die Eingabe @stu bietet den Artikel von Student an, und das Zitat lautet Student (1908). Ein Verweis auf die Tabelle erhält ihre Nummer.](science)

  ### Wissenschaftliche Texte {#science}

  Für Artikel, Abschlussarbeiten und Skripte.

  - Formeln in LaTeX, beim Tippen gezeichnet
  - Zitate aus Ihrer BibTeX-Datei, im Stil Ihrer Zeitschrift
  - Abbildungen, Tabellen und Gleichungen, die sich selbst nummerieren, und Verweise, die mitziehen
  - Tabellen mit Beschriftungen und verbundenen Zellen
  - Fußnoten und farbig hervorgehobener Code
  - Export als LaTeX, PDF und Word

- ![Zwei Klammern öffnen eine Liste der Dokumente. Dem Link wird gefolgt, die Seitenleiste zeigt die Seiten, die zurückverweisen, und die Palette öffnet ein drittes Dokument.](wiki)

  ### Notizen und Wiki {#wiki}

  Ein Ordner voller Notizen, die einander kennen.

  - Links zwischen den Seiten: Tippen Sie `[[`
  - Rückverweise, die zeigen, welche Seiten hierher führen
  - Links, die mitziehen, wenn Sie eine Seite umbenennen oder verschieben
  - Suche im ganzen Ordner
  - Tags und andere Eigenschaften
  - Checklisten, Kästen und einklappbare Abschnitte

- ![Eine Tabelle wird im Schrägstrich-Menü gewählt und mit der Tastatur ausgefüllt. Dann zeigt die Palette die Exportformate.](report)

  ### Berichte und Alltägliches {#reports}

  Briefe, Protokolle, Hausarbeiten: alles, wofür man eine Textverarbeitung öffnet.

  - Öffnet Word- und OpenDocument-Dateien und Webseiten
  - Export als Word, OpenDocument und PDF
  - Tabellen, Bilder und Kästen aus dem Menü `/`
  - Rechtschreibprüfung beim Schreiben, für Englisch auch Grammatik
  - Frühere Versionen, zum Vergleichen und Wiederherstellen
  - Ein Schreibassistent zum Korrigieren oder Übersetzen, aus, bis Sie ihn einrichten
{.uses}

## Öffnen und schreiben {#short key="/"}

Tippen Sie `/`, wenn Sie mehr als Wörter brauchen: Ein Menü zeigt alles, was eine Seite enthalten kann. Wenn Sie Markdown kennen, tippen Sie es; es nimmt beim Schreiben Gestalt an.

Feuillet ist kostenlos und läuft unter Linux, Windows und macOS, sogar im Terminal. Es arbeitet offline, mit Menüs in sieben Sprachen. [Feuillet holen](#download)

![Eine in Feuillet geschriebene Seite: ein Titel, fette und hervorgehobene Wörter, ein Kasten aus dem Menü, eine Checkliste und eine Formel. Dann blendet der Fokusmodus alles außer dem letzten Absatz ab.](write)

## Alles hat eine Taste {#keys key="Ctrl P"}

Drücken Sie `Ctrl+P` und tippen Sie ein paar Buchstaben: Jeder Befehl und jedes Dokument ist da, mit dem Tastenkürzel daneben.

![Die Palette, gefiltert nach dem Wort export, zeigt die sechs Exportformate.](palette)

## Als Mindmap denken, auf der Seite schreiben {#map key="Ctrl M"}

`Ctrl+M` macht aus den Überschriften und Listen eines Dokuments eine Mindmap. Halten Sie Ihre Ideen mit `Enter` und `Tab` fest, verschieben Sie ganze Zweige und drücken Sie noch einmal `Ctrl+M`: Die Mindmap ist die Gliederung Ihres Textes. Umzuwandeln gibt es nichts, denn beide sind dieselbe Datei.

![Eine Mindmap entsteht Idee für Idee, und eine Idee wird nach oben verschoben. Dann erscheint dasselbe Dokument als Seite, mit den Ideen als Überschriften.](map)

## Ihre Worte in einer einfachen Datei {#files key="Ctrl /"}

Was Sie schreiben, wird als Markdown gespeichert, einem Textformat, das jeder Editor öffnen kann, in einem Ordner, den Git oder ein synchronisiertes Laufwerk aufbewahren kann. Die Bilder liegen in einem Ordner daneben.

Diese Seite ist genauso gemacht. [Sehen Sie sich ihr Markdown an](#source) und kommen Sie dann zurück.

## Zurück zu jedem Tag {#history key="Ctrl Shift Y"}

Feuillet speichert beim Tippen und hinterlässt nie eine halbe Datei. Frühere Versionen bleiben auf Ihrem Computer, zum Vergleichen und Wiederherstellen. Ändert ein anderes Programm das geöffnete Dokument, werden dessen Änderungen mit Ihren zusammengeführt.

![Der Versionsverlauf zeigt, was seit gestern hinzugefügt und entfernt wurde.](history)

## Sechs Designs {#themes key="Ctrl ,"}

Wählen Sie eines, und diese Website übernimmt es auch.

![Feuillet im gewählten Design](themes)

## Feuillet herunterladen {#download}

| System  | Paket | Läuft unter |
|:--------|:--------|:--------|
| Linux   | [Debian und Ubuntu](https://github.com/kbarni/Feuillet/releases/latest/download/feuillet_amd64.deb) | Ubuntu 24.04, Debian 13 oder neuer |
|         | [AppImage](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64.AppImage) | Dieselben oder Fedora 40; ohne Installation |
|         | [Flatpak](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64.flatpak) | Jede Distribution |
| Windows | [Installationsprogramm](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64-setup.exe) | Windows 10 und 11 |
| macOS   | [Disk-Image](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-universal.dmg) | macOS 11 oder neuer, Apple-Chip und Intel |

Linux und Windows brauchen einen 64-Bit-Prozessor (x86). Jedes Paket enthält auch den Editor für das Terminal und das Kommandozeilenprogramm. [Alle Versionen und Prüfsummen](https://github.com/kbarni/Feuillet/releases)

Die Pakete tragen kein kostenpflichtiges Zertifikat, deshalb halten zwei Systeme den ersten Start an. Wählen Sie unter Windows *Weitere Informationen* und dann *Trotzdem ausführen*. Öffnen Sie unter macOS die *Systemeinstellungen*, dann *Datenschutz & Sicherheit*, und wählen Sie *Dennoch öffnen*.
