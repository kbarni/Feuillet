---
title: Le manuel de Feuillet
description: Comment utiliser Feuillet, de la première page à votre propre wiki.
---

Appuyez sur `Ctrl+P` et tapez ce que vous voulez faire : Feuillet liste les commandes qui conviennent, avec leurs raccourcis. Le reste de cette page est là pour en savoir plus.

Ce manuel décrit Feuillet 1.7, avec les noms de l’interface en français ; les images montrent l’interface en anglais. Les touches sont nommées comme dans l’application : `Shift` est la touche Maj, `Enter` la touche Entrée. Sur un Mac, `Ctrl` est la touche Commande. Le même texte existe en anglais sous la forme d’un [wiki de pages liées](https://github.com/kbarni/Feuillet/tree/main/docs/sample), à ouvrir dans Feuillet pour s’exercer.

## Commencer {#part-start}

### Premiers pas {#first-steps}

#### Choisir un dossier {#first-steps-choose-a-folder}

Feuillet garde vos documents sous forme de simples fichiers Markdown dans un dossier de votre choix, la [bibliothèque](#glossary). Il n’y a ni compte ni serveur. Appuyez sur `Ctrl+O` pour choisir le dossier, ou pour en changer. Les dossiers déjà utilisés sont dans le menu sous le nom de la bibliothèque, en haut du panneau latéral.

#### Écrire votre première page {#first-steps-write-your-first-page}

1. Appuyez sur `Ctrl+N`. Un document nommé *Sans titre* s’ouvre, à la racine de la bibliothèque.
2. Tapez `#` et une espace, puis un titre, puis `Enter`.
3. Écrivez. Tapez `/` sur une nouvelle ligne pour voir ce qu’une page peut contenir d’autre.
4. Appuyez sur `F2` pour donner son nom au document.

Vous n’avez pas à enregistrer : Feuillet le fait une demi-seconde après la dernière frappe, et la barre d’état, en bas, indique *Enregistré*. Voir aussi [Enregistrement et versions antérieures](#saving-and-earlier-versions).

#### Trouver n’importe quelle commande {#first-steps-find-any-command}

Appuyez sur `Ctrl+P` et tapez quelques lettres de ce que vous cherchez. C’est la [palette](#glossary) : elle liste toutes les commandes, avec leur raccourci, et tous les documents de la bibliothèque. S’il ne faut retenir qu’un raccourci, c’est celui-ci.

![La palette, filtrée par un mot](palette)

#### Connaître la fenêtre {#first-steps-know-the-window}

- **Le panneau latéral**, à gauche, a quatre onglets : *Dossier*, *Plan*, *Recherche* et *Propriétés*. `F9` l’affiche ou le masque.
- **Des boutons ronds**, en bas de la bande de gauche, ouvrent la palette, les réglages, le manuel (`F1`, en anglais) et *À propos de Feuillet*. Le manuel s’ouvre comme un dossier à part, une copie où vous pouvez faire des essais ; pour revenir au vôtre, choisissez-le dans la palette (`Ctrl+P`).
- **La page** est au milieu.
- **La barre d’état**, en bas, dit si le document est enregistré et compte ses mots et ses caractères. Quand du texte est sélectionné, elle compte aussi la sélection. À droite se trouvent la langue du document et le zoom.

#### L’adapter à votre goût {#first-steps-make-it-yours}

`Ctrl+,` ouvre les réglages : le thème, les polices, la langue de l’interface, l’orthographe, la typographie et l’[Assistant d’écriture](#writing-assistant). Un changement s’applique aussitôt.

![Les réglages](settings)

## Écrire {#part-write}

### Écrire par blocs {#writing-in-blocks}

Une page est une pile de [blocs](#glossary) : un paragraphe, un titre, un élément de liste, un tableau, une image. Vous pouvez changer le type d’un bloc, ou le déplacer, sans le retaper.

#### Ajouter un bloc {#writing-in-blocks-add-a-block}

Il y a trois façons de faire, qui donnent toutes le même résultat.

- Tapez `/` et choisissez dans le menu. Continuez à taper pour le filtrer : `/tab` trouve *Tableau*.
- Tapez son raccourci Markdown au début d’une ligne.
- Lancez une commande, comme *Changer en titre 1*, depuis la palette (`Ctrl+P`) ou avec son raccourci.

![Le menu qui s’ouvre quand on tape une barre oblique](slash)

Les raccourcis à taper au début d’une ligne, chacun suivi d’une espace :

| Tapez          | Vous obtenez             |
|:---------------|:-------------------------|
| `#` `##` `###` | Un titre, niveaux 1 à 3  |
| `-`            | Une liste à puces        |
| `1.`           | Une liste numérotée      |
| `[]`           | Une liste de tâches      |
| `>`            | Une citation             |
| `[!tip]`       | Un encadré               |

Trois autres se passent d’espace : `---` fait un séparateur, et trois accents graves ou `$$`, puis `Enter`, commencent un bloc de code ou une formule.

#### Listes {#writing-in-blocks-lists}

- `Tab` place un élément un niveau plus bas,
  - comme celui-ci,
- et `Shift+Tab` le fait remonter.

1. Les éléments numérotés se comptent seuls.
2. Déplacez-en un, et les numéros suivent.

- [x] Une tâche se coche d’un clic sur sa case,
- [ ] ou avec `Ctrl+Enter`.

> Une citation se détache du texte qui l’entoure.

`Shift+Enter` commence une nouvelle ligne dans le même bloc.

#### Déplacer et copier des blocs {#writing-in-blocks-move-and-copy-blocks}

`Alt+↑` et `Alt+↓` font passer un bloc devant ou derrière ses voisins. Avec `Shift` en plus, toute la section se déplace : le titre et ce qui est dessous. `Ctrl+Shift+D` duplique un bloc et `Ctrl+Shift+K` le supprime.

À la souris, pointez un bloc : six points apparaissent dans la marge. Faites-les glisser pour déplacer le bloc, ou cliquez dessus pour ouvrir son menu, qui offre les mêmes actions, *Changer en* et *Copier un lien vers ce bloc*.

> [!tip] Réorganiser une longue page depuis son plan
> `Ctrl+Shift+O` affiche les titres. Faites-en glisser un, ou appuyez sur `Alt+↑` quand il est choisi, et toute sa section se déplace. Voir [Le plan](#finding-things-the-outline).

`Ctrl+Z` annule et `Ctrl+Shift+Z` rétablit, déplacements compris.

### Carte mentale {#mind-map}

`Ctrl+M` montre le document sous forme de carte : le titre à gauche, ses titres et ses listes en branches vers la droite. Appuyez de nouveau sur `Ctrl+M`, ou sur `Esc`, pour retrouver la page. Rien n’est converti : la carte et la page sont deux vues du même fichier, et une carte terminée est donc le plan de votre texte.

![Une carte mentale, et la page qu’elle est aussi](map)

#### Poser vos idées {#mind-map-put-your-ideas-down}

1. Créez un document (`Ctrl+N`) et appuyez sur `Ctrl+M`.
2. Tapez l’idée principale.
3. `Tab` ajoute une idée sous elle, `Enter` en ajoute une à côté.

Dans une idée vide, `Tab` la met sous celle du dessus et `Enter` la fait sortir d’un niveau. `Backspace` (retour arrière) la supprime.

#### Listes et cases à cocher {#mind-map-lists-and-checkboxes}

Les idées sont d’abord des titres, puis des éléments de liste au-delà du troisième niveau. `Ctrl+Shift+9` change une idée en case à cocher, `Ctrl+Shift+8` en élément de liste ; celles que vous ajoutez ensuite sont du même type. `Ctrl+Alt+1` en refait un titre.

#### Les mettre en ordre {#mind-map-put-them-in-order}

- Faites glisser une idée sur une autre pour l’y ranger, avec tout ce qui est dessous.
- `Alt+↑` et `Alt+↓` la déplacent parmi ses voisines.
- `Alt+Shift+→` la met sous l’idée du dessus, `Alt+Shift+←` la fait sortir.

`Ctrl+Z` annule chacune de ces actions.

#### Puis écrire {#mind-map-then-write}

Le texte que vous écrivez sous un titre apparaît en deux lignes grises sur sa carte, et se déplace avec elle. Un tel titre ne peut pas devenir un élément de liste, qui n’a pas de place pour ce texte.

Faites glisser le fond pour vous déplacer, et tournez la molette en tenant `Ctrl` pour zoomer.

### Mettre en forme le texte {#formatting-text}

Sélectionnez du texte et une barre d’outils apparaît au-dessus. Le clavier fait la même chose, tout comme les signes Markdown tapés dans le texte.

![La barre d’outils sur du texte sélectionné](toolbar)

| Résultat         | Raccourci      | Ou tapez                      |
|:-----------------|:---------------|:------------------------------|
| **Gras**         | `Ctrl+B`       | `**gras**`                    |
| *Italique*       | `Ctrl+I`       | `*italique*`                  |
| <u>Souligné</u>  | `Ctrl+U`       |                               |
| ~~Barré~~        | `Ctrl+Shift+X` | `~~barré~~`                   |
| ==Surligné==     | `Ctrl+Shift+H` | `==surligné==`                |
| `Code`           | `Ctrl+E`       | un accent grave de chaque côté |

Les signes disparaissent dès que le texte est mis en forme.

#### Liens vers le web {#formatting-text-links-to-the-web}

Sélectionnez du texte et appuyez sur `Ctrl+K`, puis donnez l’adresse ; ou collez une adresse sur le texte sélectionné ; ou tapez `[texte](adresse)`. `Ctrl` et un clic ouvrent le lien dans votre navigateur.

Pour les liens entre vos propres documents, voir [Liens et pages de wiki](#links-and-wiki-pages).

#### Coller {#formatting-text-paste}

Le texte copié d’une page web ou d’un traitement de texte garde ses titres, listes, tableaux et liens, sous forme de blocs propres. `Ctrl+Shift+V` ne colle que le texte.

#### Notes personnelles {#formatting-text-notes-to-self}

Pour écrire ce qui n’est pas destiné au lecteur (une date à vérifier, une scène à réécrire), appuyez sur `Ctrl+Shift+N` ou choisissez *Note personnelle* dans le menu `/`. Tapez la note, puis `Entrée`. Placez le curseur sur une note pour la modifier.

Les notes ne se voient que sur la page : elles ne sont dans aucun export et ne comptent pas comme des mots. Dans le fichier, ce sont des commentaires, `<!-- vérifier cette date -->` : toute personne à qui vous envoyez le fichier `.md` peut les lire.

#### Voir le Markdown {#formatting-text-see-the-markdown}

`Ctrl+/` montre le document tel qu’il est dans le fichier, à lire et à copier. `Escape` (Échap) ramène à la page.

![La source Markdown d’une page](source)

### Encadrés et blocs repliables {#callouts-and-toggles}

#### Encadrés {#callouts-and-toggles-callouts}

Un encadré est une boîte qui se détache du texte. Tapez `[!tip]` et une espace au début d’une ligne, choisissez *Encadré* dans le menu `/`, ou lancez *Mettre dans un encadré* sur les blocs sélectionnés.

> [!note] Note
> Une remarque à côté du texte.

> [!tip] Conseil
> De quoi gagner du temps.

> [!warning] Avertissement
> Un point qui demande de la prudence.

> [!question] Question
> Un point encore ouvert.

Il y en a dix types : note, info, conseil (`tip`), avertissement (`warning`), danger, succès (`success`), question, citation (`quote`), exemple (`example`) et résumé (`abstract`). *Changer le type d’encadré…*, dans la palette, passe de l’un à l’autre.

Un encadré peut contenir plusieurs blocs :

> [!example] Avant de partager une page
> - [ ] Les liens mènent quelque part
> - [ ] Les images ont une légende
>
> Le dernier paragraphe est aussi dans la boîte. *Sortir de l’encadré* retire la boîte et garde son contenu.

#### Blocs repliables {#callouts-and-toggles-toggles}

Un bloc repliable est un encadré qui se plie. Tapez `[!note]-` et une espace, ou choisissez *Bloc repliable* dans le menu `/`. `Ctrl+Shift+T`, ou un clic sur sa flèche, le plie et le déplie.

> [!question]- À quoi cela sert-il ? Dépliez pour lire la réponse
> Aux détails dont tous les lecteurs n’ont pas besoin : une preuve, une longue liste, la réponse à un exercice.

Plier un bloc à l’écran ne change pas le fichier. Dans le fichier, un `-` après le type indique que le bloc s’ouvre plié, et un `+` qu’il s’ouvre déplié.

### Tableaux et images {#tables-and-pictures}

#### Tableaux {#tables-and-pictures-tables}

Tapez `/table`. `Tab` passe à la cellule suivante et, dans la dernière, ajoute une ligne. `Enter` descend d’une ligne, et sort du tableau depuis la dernière.

| Parcelle | Feuilles | Hauteur (cm) |
|:---------|---------:|-------------:|
| Nord     | 12       | 31,5         |
| Sud      | 17       | 42,0         |

Pointez un tableau et cliquez sur les trois points au-dessus, ou lancez *Options du tableau…*, pour ajouter, déplacer ou supprimer des lignes et des colonnes, trier, aligner, ou écrire la légende et l’étiquette. `Alt+Shift+←` et `Alt+Shift+→` déplacent une colonne. Vous pouvez aussi coller des cellules copiées d’un tableur.

#### Cellules fusionnées {#tables-and-pictures-merged-cells}

Sélectionnez plusieurs cellules et lancez *Fusionner les cellules sélectionnées* ; *Scinder la cellule fusionnée* revient en arrière.

#### Images {#tables-and-pictures-pictures}

Tapez `/image`, déposez un fichier sur la page, ou collez une image. Feuillet la copie dans le dossier `attachments`, à côté du document.

Tapez la légende juste sous l’image. *Propriétés de l’image…* règle sa largeur, son alignement et son étiquette.

#### Y renvoyer {#tables-and-pictures-refer-to-them}

Donnez une étiquette à un tableau ou à une image, et il reçoit un numéro. Tapez ensuite `@` et choisissez-le dans la liste : la page affiche « Tableau 1 » ou « Fig. 2 ». Si vous ajoutez un tableau avant les autres, tous les numéros suivent. `Ctrl` et un clic sur un renvoi mènent à sa cible.

### Formules, code et citations {#formulas-code-and-citations}

#### Formules {#formulas-code-and-citations-formulas}

Les formules s’écrivent en LaTeX. Pour une formule dans la ligne, comme $s / \sqrt{n}$, appuyez sur `Ctrl+Shift+M` ou tapez-la entre deux `$`. Pour une formule sur sa propre ligne, choisissez *Formule* dans le menu `/`.

$$ t = \frac{\bar{x} - \mu}{s / \sqrt{n}} $$

Vous ne voyez la source que lorsque le curseur est dans la formule. Tapez `\` pour une liste de commandes ; une erreur est soulignée et expliquée. *Étiquette de l’équation…* donne un numéro à la formule, pour y renvoyer dans le texte par « Éq. 1 ».

#### Code {#formulas-code-and-citations-code}

Tapez trois accents graves et `Enter`. *Changer le langage du code…* règle les couleurs, et *Copier le bloc de code* le copie.

```python
def t(mean, mu, s, n):
    """Student's t for one sample."""
    return (mean - mu) / (s / n ** 0.5)
```

`Ctrl+Enter` sort du bloc.

#### Notes de bas de page {#formulas-code-and-citations-footnotes}

Choisissez *Note de bas de page* dans le menu `/`. Un clic sur son numéro ouvre la note pour la modifier. *Supprimer les notes inutilisées* retire celles auxquelles rien ne renvoie.

#### Citations {#formulas-code-and-citations-citations}

Les sources sont dans un fichier BibTeX, dans la bibliothèque. *Insérer une citation…* demande ce fichier la première fois, puis liste ses ouvrages ; ensuite, taper `@` les liste aussi.

Le fichier est nommé dans la propriété `bibliography`, et le style dans `csl` : `apa`, `ieee`, `nature`, `chicago-author-date` et bien d’autres sont intégrés. Voir [Propriétés du document](#document-properties). La liste des ouvrages cités est ajoutée quand vous [exportez](#import-and-export) le document.

### Orthographe et typographie {#spelling-and-typography}

#### Orthographe et grammaire {#spelling-and-typography-spelling-and-grammar}

Les fautes sont soulignées pendant que vous écrivez. `F7` va à la suivante et `Ctrl+.` propose des corrections, ou ajoute le mot à votre dictionnaire.

Feuillet utilise les dictionnaires Hunspell installés sur votre ordinateur. Les mots que vous avez ajoutés sont dans les réglages (`Ctrl+,`), sous *Orthographe*, où vous pouvez les retirer.

La grammaire n’est vérifiée que dans les documents en anglais. Tout cela se passe sur votre ordinateur ; rien n’est envoyé.

> [!tip] Dites à chaque document sa langue
> La propriété `lang` (`en`, `en-GB`, `fr`…) décide du dictionnaire utilisé. Voir [Les propriétés que Feuillet utilise](#document-properties-properties-feuillet-uses). La langue de l’interface est un réglage distinct.

#### Typographie {#spelling-and-typography-typography}

Pendant la frappe, Feuillet met les signes de la typographie à la place de ceux du clavier :

- `"mot"` prend les guillemets de la langue du document : « mot » en français, “word” en anglais, „Wort“ en allemand, „szó” en hongrois… Les réglages peuvent aussi donner le même style à tous les documents,
- l’apostrophe devient ’,
- si vous l’activez, `->`, `<-`, `<->`, `=>` et `<=>` deviennent les flèches →, ←, ↔, ⇒ et ⇔.

Dans un document en français, en plus :

- les espaces insécables avant `: ; ! ?` et à l’intérieur des « »,
- trois points deviennent …, et deux ou trois traits d’union un tiret.

Le code, les formules et les liens ne changent pas.

Chaque règle peut être désactivée dans les réglages, sous *Typographie*. `Ctrl+Z` juste après un changement n’annule que ce changement.

### Concentration et objectifs {#concentration-and-goals}

#### Une page au calme {#concentration-and-goals-a-quiet-page}

- **Le mode concentration** (`F8`) estompe tout sauf le bloc que vous écrivez.
- **Le mode machine à écrire** (`Shift+F8`) garde la ligne que vous écrivez au milieu de la fenêtre.
- **`F9`** masque le panneau latéral.
- **Le zoom** (`Ctrl++`, `Ctrl+-`) agrandit ou réduit l’affichage du document, et `Ctrl+0` lui rend sa taille normale. La barre d’état indique le zoom ; un clic dessus revient à 100 %. Le fichier et ses exports ne changent pas.

![Le mode concentration : seul le bloc en cours ressort](focus)

#### Un objectif pour un document {#concentration-and-goals-a-goal-for-a-document}

*Fixer un objectif de mots…*, dans la palette, fixe le nombre de mots que le document doit avoir. La barre d’état montre où vous en êtes. L’objectif est la propriété `word-goal` du document, et voyage donc avec le fichier.

#### Un objectif pour chaque jour {#concentration-and-goals-a-goal-for-each-day}

*Fixer un objectif quotidien…* compte les mots écrits aujourd’hui dans tous vos documents, moins ceux que vous supprimez. Il est inactif tant que vous ne l’avez pas fixé, et Feuillet ne garde aucune trace des jours précédents.

## Construire un wiki {#part-build-a-wiki}

### Liens et pages de wiki {#links-and-wiki-pages}

Un wiki est un ensemble de pages reliées entre elles. Dans Feuillet, tout document de la [bibliothèque](#glossary) peut en être une page : il n’y a rien à activer.

#### Lier une page {#links-and-wiki-pages-link-to-a-page}

Tapez `[[` et la liste des documents de la bibliothèque s’ouvre. Tapez quelques lettres, choisissez avec les flèches, et appuyez sur `Enter`.

| Vous tapez                      | Le lien mène à                            |
|:--------------------------------|:------------------------------------------|
| `[[Glossaire]]`                 | un document                               |
| `[[Recherche#Le plan]]`         | un titre dans un document                 |
| `[[Glossaire#^retrolien]]`      | un paragraphe ou un élément de liste      |
| `[[#Rétroliens]]`               | un titre de la même page                  |
| `[[Glossaire\|la liste des mots]]` | un document, affiché avec vos propres mots |

Après le nom d’un document, tapez `#` pour choisir un de ses titres.

#### Suivre un lien {#links-and-wiki-pages-follow-a-link}

Tenez `Ctrl` et cliquez, ou placez le curseur sur le lien et appuyez sur `Alt+Enter`. `Alt+←` revient où vous étiez, `Alt+→` repart en avant. Sur un Mac, ce sont `Cmd+[` et `Cmd+]`.

#### Créer une page depuis un lien {#links-and-wiki-pages-create-a-page-from-a-link}

Écrivez d’abord le lien, la page ensuite. Quand aucun document ne porte le nom tapé après `[[`, la liste propose de le créer. Vous pouvez aussi laisser le lien tel quel : il est dessiné autrement, car sa cible n’existe pas encore, et le suivre demande s’il faut créer le document.

C’est une façon simple de faire grandir un wiki : écrivez une page, liez les mots qui méritent la leur, et remplissez celles-ci quand vous avez quelque chose à dire.

#### Lier un paragraphe {#links-and-wiki-pages-link-to-a-paragraph}

Placez le curseur dans un paragraphe ou un élément de liste et lancez *Copier un lien vers ce bloc*, depuis la palette ou le menu du bloc (les six points). Collez le lien où vous voulez.

Feuillet ajoute alors un nom court à la fin de ce bloc, comme `^a1b2c3`. Il est masqué tant que le curseur n’est pas dessus, et absent des exports. Vous pouvez aussi en taper un vous-même.

#### Rétroliens {#links-and-wiki-pages-backlinks}

`Ctrl+Shift+L` montre tous les documents qui mènent à celui que vous lisez, avec le texte autour de chaque lien. Ils sont sous le plan, dans *Liens vers ce document*. Cliquez sur l’un d’eux pour y aller.

![Les documents qui mènent au glossaire](backlinks)

Vous n’écrivez jamais de rétroliens : un lien depuis une page suffit pour trouver le chemin dans les deux sens.

#### Noms {#links-and-wiki-pages-names}

Un lien n’a besoin que du nom du document, quel que soit son dossier et sans tenir compte des majuscules. Si deux documents portent le même nom, celui du même dossier l’emporte ; pour choisir l’autre, écrivez aussi son dossier, comme dans `[[Manuel/Glossaire]]`.

Quand vous renommez ou déplacez une page, Feuillet propose de mettre à jour les liens vers elle : voir [Renommer et déplacer](#organising-the-library-rename-and-move).

#### Donner forme à votre wiki {#links-and-wiki-pages-shape-your-wiki}

- Donnez-lui une page de départ.
- Limitez chaque page à un sujet, et donnez-lui un nom que vous taperiez.
- Expliquez un terme une seule fois, à un seul endroit, et faites-y des liens : c’est à cela que sert le [Glossaire](#glossary).
- Terminez ou commencez chaque page par un lien vers le départ.
- Ajoutez la page de départ à vos [favoris](#organising-the-library-favourites-and-recent-documents).

### Organiser la bibliothèque {#organising-the-library}

La bibliothèque est un dossier ordinaire de votre ordinateur. `Ctrl+Shift+E` montre ses documents dans le panneau latéral, et ce que vous y faites s’applique aux fichiers.

#### Dossiers {#organising-the-library-folders}

Les dossiers aident à séparer les sujets, mais les liens n’en dépendent pas : un lien trouve son document dans n’importe quel dossier.

Pour créer un dossier, déplacez-y un document : lancez *Déplacer le document ou le dossier vers un autre dossier…* et tapez un nouveau nom. Les dossiers sans document ne sont pas affichés.

#### Renommer et déplacer {#organising-the-library-rename-and-move}

- `F2` renomme le document ouvert, ou la ligne choisie dans le panneau latéral.
- Pour déplacer un document ou un dossier, faites-le glisser vers un autre dossier, ou utilisez son menu (clic droit).
- `Delete` (Suppr), dans le panneau latéral, l’envoie à la corbeille du système.

Si d’autres pages mènent à ce que vous avez renommé ou déplacé, Feuillet demande : *Mettre à jour les liens* ou *Les laisser*. Seuls les noms dans les liens changent. Les images et les versions antérieures suivent le document.

> [!warning] Renommez dans Feuillet
> Si vous renommez un fichier avec un autre programme, les liens vers lui ne sont pas mis à jour, et son historique repart de zéro.

#### Modèles {#organising-the-library-templates}

Un modèle est un document ordinaire du dossier *Modèles* de la bibliothèque. *Enregistrer une copie comme modèle*, dans la palette, en place un dans ce dossier, et *Nouveau document à partir d’un modèle…* en fait un document, après en avoir demandé le nom.

Dans un modèle, `{{title}}`, `{{date}}` et `{{time}}` représentent le nom du nouveau document, le jour (`2026-12-30`) et l’heure. Ils fonctionnent aussi dans les propriétés.

#### Favoris et documents récents {#organising-the-library-favourites-and-recent-documents}

*Ajouter le document aux favoris ou l’en retirer* place une page en haut du panneau latéral, un bon endroit pour la page de départ d’un wiki. Les derniers documents ouverts sont listés sous les favoris.

#### Plusieurs bibliothèques {#organising-the-library-several-libraries}

Une seule bibliothèque est affichée à la fois. `Ctrl+O` en ouvre une autre ; celles déjà utilisées sont dans le menu sous le nom de la bibliothèque, et dans la palette. Les liens et la recherche restent dans une même bibliothèque.

#### Autres programmes {#organising-the-library-other-programs}

Les fichiers sont en simple Markdown : d’autres éditeurs peuvent donc les ouvrir, et Git ou un dossier synchronisé les conserver. Les liens s’écrivent comme dans Obsidian. Voir [Modifications par d’autres programmes](#saving-and-earlier-versions-changes-by-other-programs).

### Rechercher {#finding-things}

| Pour trouver                   | Appuyez sur    |
|:-------------------------------|:---------------|
| Un document ou une commande    | `Ctrl+P`       |
| Un texte dans tous les documents | `Ctrl+Shift+F` |
| Un texte dans ce document      | `Ctrl+F`       |
| Un titre de ce document        | `Ctrl+Shift+O` |
| Les pages qui mènent ici       | `Ctrl+Shift+L` |

#### Un document {#finding-things-a-document}

Ouvrez la [palette](#glossary) avec `Ctrl+P` et tapez une partie de son nom. Quelques lettres dans le bon ordre suffisent. Tant que rien n’est tapé, elle commence par les derniers documents ouverts.

#### Un texte dans la bibliothèque {#finding-things-a-text-in-the-library}

`Ctrl+Shift+F` cherche dans tous les documents, et groupe les résultats par document. Les majuscules et les accents ne comptent pas, sauf si vous cochez *Respecter la casse et les accents* : « eleve » trouve « Élève ». *Mots entiers* écarte les parties de mots.

![Rechercher dans toute la bibliothèque](search)

Pour chercher dans un seul dossier, ouvrez son menu dans le panneau latéral et choisissez *Rechercher dans ce dossier*.

#### Un texte dans le document {#finding-things-a-text-in-the-document}

`Ctrl+F` cherche, `F3` et `Shift+F3` vont au résultat suivant et au précédent. `Ctrl+H` remplace, un résultat ou tous ; `Ctrl+Z` annule *Tout remplacer* en une étape.

#### Le plan {#finding-things-the-outline}

`Ctrl+Shift+O` liste les titres du document, et marque la section où vous êtes. `Enter` ou un clic mène à un titre. Faites-en glisser un pour déplacer toute sa section, ou appuyez sur `Alt+↑` ou `Alt+↓` quand il est choisi.

### Propriétés du document {#document-properties}

Les propriétés sont des informations sur un document : son titre, ses mots-clés, sa langue. `Ctrl+Shift+I` les montre dans le panneau latéral, où vous pouvez les modifier, en ajouter et en retirer. Elles sont écrites en haut du fichier, et voyagent donc avec lui.

![Les propriétés d’un document](properties)

#### Les propriétés que Feuillet utilise {#document-properties-properties-feuillet-uses}

| Propriété                 | Ce qu’elle fait                                                                                   |
|:--------------------------|:--------------------------------------------------------------------------------------------------|
| `title`, `author`, `tags` | Écrites dans les fichiers que vous exportez                                                       |
| `description`, `date`     | Écrites dans les fichiers Word et OpenDocument                                                    |
| `lang`                    | Choisit le dictionnaire, la typographie, et les mots « Fig. » et « Tableau » des renvois |
| `bibliography`, `csl`     | Le fichier de vos sources, et le style des citations                                              |
| `word-goal`               | Le nombre de mots à atteindre                                                                     |
| `layout`                  | `book` met en page les exports comme un roman, `manuscript` comme le demandent les éditeurs       |
| `subtitle`                | Une deuxième ligne sur la page de titre d’un livre ou d’un manuscrit                              |
| `title-page`              | `false` supprime la page de titre                                                                 |
| `toc`                     | `true` ajoute une table des matières aux exports en livre                                         |
| `contact`                 | Le nom et l’adresse en tête d’un manuscrit : du texte, ou une liste d’une ligne chacune           |

La propriété `title` aide aussi à trouver une page : la liste qui s’ouvre après `[[` y cherche, en plus du nom du fichier.

#### Vos propres propriétés {#document-properties-properties-of-your-own}

Ajoutez celles dont vous avez besoin, comme `statut`. Feuillet les garde et n’en fait rien. *Modifier en YAML* les montre telles qu’elles sont dans le fichier, pour les listes de listes et les autres formes que les champs ne savent pas montrer.

## Garder et partager {#part-keep-and-share}

### Enregistrement et versions antérieures {#saving-and-earlier-versions}

#### Enregistrement {#saving-and-earlier-versions-saving}

Feuillet enregistre une demi-seconde après la dernière frappe. Il écrit le nouveau fichier en entier avant de remplacer l’ancien, si bien qu’une panne ne laisse jamais un demi-document. Ouvrir un document sans le modifier ne change pas son fichier.

Un fichier en lecture seule n’est jamais remplacé : la barre d’état dit que le document n’est pas enregistré, et pourquoi. Il l’est dès que le fichier peut de nouveau être écrit.

#### Historique des versions {#saving-and-earlier-versions-version-history}

`Ctrl+Shift+Y` liste les versions antérieures du document. Choisissez-en une pour voir ce qui a changé depuis, et *Restaurer cette version* pour y revenir. Le texte actuel est d’abord gardé, et vous pouvez donc changer d’avis.

![Une version antérieure comparée au document](history)

Une version est gardée quand vous ouvrez un document, toutes les cinq minutes environ pendant que vous le modifiez, et quand vous le quittez. Avec le temps, elles sont éclaircies :

| Âge                 | Ce qui est gardé   |
|:--------------------|:-------------------|
| Le dernier jour     | toutes les versions |
| La dernière semaine | une par heure      |
| Trois mois          | une par jour       |
| Au-delà             | une par semaine    |

> [!note] Où sont les versions
> Sur votre ordinateur seulement, hors de votre bibliothèque : elles ne sont donc pas synchronisées avec elle. Elles contiennent le texte, mais pas les images. *Supprimer l’historique de ce document…* retire celles du document ouvert.

#### Modifications par d’autres programmes {#saving-and-earlier-versions-changes-by-other-programs}

Quand un autre programme modifie le document ouvert, Feuillet charge le changement, et le fusionne avec les vôtres si vous étiez en train d’écrire. Il ne pose de question que si vous avez tous deux modifié le même paragraphe : *Afficher les différences*, *Garder ma version* ou *Utiliser la version du disque*.

#### Votre vie privée {#saving-and-earlier-versions-your-privacy}

Feuillet n’a pas de compte et ne collecte rien. Il n’utilise le réseau que pour montrer les images qu’un document prend sur le web, pour les liens que vous suivez, et pour l’[Assistant d’écriture](#writing-assistant) si vous le configurez. Il demande aussi à GitHub, au démarrage, s’il existe une nouvelle version ; vous pouvez désactiver cela dans les réglages, sous *Interface*.

### Importer et exporter {#import-and-export}

Ces commandes sont dans la palette : appuyez sur `Ctrl+P` et tapez *exporter* ou *importer*.

#### Exporter {#import-and-export-export}

| Format                 | Utile pour                                  |
|:-----------------------|:--------------------------------------------|
| PDF                    | Imprimer, et lire partout                   |
| Word (`.docx`)         | Travailler avec des utilisateurs de Word    |
| OpenDocument (`.odt`)  | LibreOffice                                 |
| Livre numérique (`.epub`) | Lire sur un téléphone ou une liseuse     |
| Page web (`.html`)     | Un site ou un message                       |
| LaTeX (`.tex`)         | Les revues qui le demandent                 |

Les images sont copiées dans le fichier, sauf en LaTeX, qui y renvoie. Les tableaux et les figures sont numérotés, et les citations composées dans le style du document avec la liste des ouvrages. Le document lui-même n’est pas modifié.

Vous pouvez continuer à écrire pendant un export : il contient le document tel qu’il était quand vous l’avez demandé.

> [!note] Liens vers d’autres pages
> Un export contient un document, ou plusieurs que vous réunissez (voir plus bas). Les liens vers d’autres pages du wiki deviennent du simple texte.

#### Imprimer {#import-and-export-print}

*Imprimer…*, dans la palette, imprime le document tel que l’export en PDF le montre. Sous Linux, la fenêtre d’impression de votre bureau s’ouvre ; sous Windows et macOS, le PDF s’ouvre dans votre lecteur, et vous l’imprimez de là.

#### Livres et récits {#import-and-export-books-and-stories}

*Mettre en page les exports comme un livre, ou de nouveau comme un rapport*, dans la palette, sert aux romans et aux nouvelles. La première ligne des paragraphes est en retrait, sans espace entre eux ; un séparateur (`---`) devient un `* * *` centré, et chaque titre de niveau 1 commence un chapitre sur une nouvelle page. La page dans Feuillet ne change pas. Ce choix est la propriété `layout: book` du document : il reste avec le fichier.

Un livre qui a un `title` commence par une page de titre : le titre, le `subtitle` (sous-titre) et l’`author` (auteur). La propriété `title-page: false` la supprime. *Ajouter une table des matières aux exports en livre, ou la retirer*, dans la palette, donne ensuite la liste des titres de niveaux 1 et 2 ; c’est la propriété `toc: true`. Word propose de mettre la table à jour à l’ouverture du fichier : répondez oui, et les numéros de page apparaissent. LibreOffice les affiche tout de suite dans un fichier OpenDocument ; dans un fichier Word, faites un clic droit sur la table et choisissez *Mettre à jour l’index*.

Dans Word et LibreOffice, modifiez les styles *Book Text*, *Book First Paragraph*, *Book Scene Break* et *Titre 1* pour changer l’aspect de tout le livre d’un coup.

#### Manuscrits pour éditeurs {#import-and-export-manuscripts}

*Mettre en page les exports comme un manuscrit pour éditeurs, ou de nouveau comme un rapport*, dans la palette, donne les pages sobres que demandent la plupart des éditeurs et des revues : Times en corps 12, double interligne, grandes marges, et l’auteur, le titre et le numéro en haut de chaque page. La première page porte votre nom et votre adresse, le nombre approximatif de mots, le titre et l’auteur. Écrivez le nom et l’adresse dans la propriété `contact`, une ligne chacun. Un changement de scène est un `#` centré. Ce choix est la propriété `layout: manuscript`.

#### Un livre en plusieurs fichiers {#import-and-export-several-files}

Gardez chaque chapitre dans son propre document, et faites-en un de plus pour le livre, avec une ligne par chapitre :

```
![[Chapitre 1]]

![[Chapitre 2]]
```

Les exports du livre, et *Imprimer…*, ont le texte de chaque document à la place de sa ligne, avec ses images et ses notes de bas de page. Les chapitres sont lus dans leurs fichiers, et aucun fichier n’est modifié. Les propriétés sont celles du livre ; celles des chapitres sont laissées de côté. Commencez chaque chapitre par un titre de niveau 1. Un chapitre peut lui aussi être fait de plusieurs fichiers. Cela marche avec toutes les mises en page. Feuillet vous prévient s’il ne trouve pas un document.

#### Importer {#import-and-export-import}

*Importer un document (.docx, .odt, .html)…* crée un nouveau document Markdown dans la bibliothèque, avec ses images dans `attachments`. L’original n’est pas modifié. Feuillet vous dit ce qu’il n’a pas pu reprendre.

### Assistant d’écriture {#writing-assistant}

L’assistant demande à un modèle de langage de travailler sur votre texte. Il est **désactivé** tant que vous ne l’avez pas configuré, et vous pouvez écrire sans lui.

#### Le configurer {#writing-assistant-set-it-up}

Dans les réglages (`Ctrl+,`), sous *Assistant d’écriture*, donnez l’adresse d’un serveur dont l’API est compatible avec celle d’OpenAI, et le nom d’un modèle. Le serveur peut fonctionner sur votre propre ordinateur, et alors votre texte ne le quitte pas. La clé, si le serveur en demande une, est gardée dans le trousseau du système.

#### L’utiliser {#writing-assistant-use-it}

Sélectionnez du texte, ou placez le curseur dans un paragraphe, et lancez une commande depuis la palette :

- *Corriger la grammaire et l’orthographe* (`Ctrl+Shift+G`)
- *Reformuler*, *Développer cette idée* et *Traduire…*
- *Demander une modification…* (`Ctrl+Shift+A`), avec vos propres mots : « fais-en une liste »
- *Poser une question…* et *Donner un avis sur le document*, qui ne font que répondre, dans un panneau à côté de la page

Rien ne change avant que vous n’acceptiez. Vous pouvez prendre toutes les suggestions ou certaines seulement, et les annuler en une étape.

> [!warning] Ce qui est envoyé
> Le texte dont la commande a besoin va au serveur que vous avez choisi, et à aucun autre. Les noms de fichiers, les propriétés et vos autres documents ne sont jamais envoyés. Avant d’envoyer un document entier, Feuillet demande. Ce que le serveur fait du texte dépend de qui le gère.

### Terminal et ligne de commande {#terminal-and-command-line}

Feuillet se compose de trois programmes qui travaillent sur les mêmes fichiers.

#### L’application de bureau {#terminal-and-command-line-the-desktop-app}

```bash
feuillet ~/Notes
```

Cette commande ouvre une bibliothèque, ou un seul document. Sans dossier, Feuillet ouvre le dernier.

#### Dans un terminal {#terminal-and-command-line-in-a-terminal}

```bash
feuillet-tui ~/Notes
```

C’est le même éditeur, sans fenêtre, utile par SSH. Il a les liens, la recherche, l’historique et la palette. Les images sont représentées par des cadres.

![Le manuel d’exemple dans un terminal](terminal)

Beaucoup de terminaux ne savent pas envoyer `Ctrl` et `Shift` ensemble. `Alt` et une lettre font alors la même chose, comme `Alt+F` pour chercher dans la bibliothèque et `Alt+L` pour les rétroliens. La palette montre les touches qui fonctionnent.

#### Dans des scripts {#terminal-and-command-line-in-scripts}

```bash
feuillet-cli --library ~/Notes list
feuillet-cli --library ~/Notes search "vigne"
feuillet-cli --library ~/Notes export "Notes de terrain" notes.pdf
```

`feuillet-cli --help` liste toutes les commandes.

#### Pour les agents d’IA {#terminal-and-command-line-for-ai-agents}

`feuillet-cli mcp --library ~/Notes` met une bibliothèque à la disposition d’un agent d’IA, par MCP. L’agent ne peut que lire, sauf si vous ajoutez `--allow-write` ; le texte d’avant chacune de ses modifications est gardé dans l’[historique des versions](#saving-and-earlier-versions-version-history).

> [!warning] Choisissez le dossier avec soin
> Un agent peut envoyer ce qu’il lit à son propre fournisseur. Donnez-lui un dossier qui ne contient que ce que vous acceptez de partager.

## Consulter {#part-look-up}

### Raccourcis clavier {#keyboard-shortcuts}

La palette (`Ctrl+P`) montre le raccourci de chaque commande qui en a un. Sur un Mac, `Ctrl` est la touche Commande.

#### Bibliothèque et pages {#keyboard-shortcuts-library-and-pages}

| Raccourci       | Action                                 |
|:----------------|:---------------------------------------|
| `Ctrl+P`        | Palette : commandes et documents       |
| `Ctrl+N`        | Nouveau document                       |
| `Ctrl+O`        | Ouvrir un autre dossier de bibliothèque |
| `F2`            | Renommer                               |
| `Alt+Enter`     | Suivre le lien sous le curseur         |
| `Alt+←` `Alt+→` | Revenir, repartir en avant             |
| `Ctrl+Shift+F`  | Rechercher dans la bibliothèque        |

#### Panneau latéral et affichage {#keyboard-shortcuts-sidebar-and-view}

| Raccourci      | Action                               |
|:---------------|:-------------------------------------|
| `F9`           | Afficher ou masquer le panneau latéral |
| `F1`           | Ouvrir le manuel                       |
| `Ctrl+Shift+E` | Documents du dossier                 |
| `Ctrl+Shift+O` | Plan                                 |
| `Ctrl+Shift+L` | Rétroliens                           |
| `Ctrl+Shift+I` | Propriétés                           |
| `Ctrl+Shift+Y` | Historique des versions              |
| `F8`           | Mode concentration                   |
| `Shift+F8`     | Mode machine à écrire                |
| `Ctrl++`       | Agrandir le texte                    |
| `Ctrl+-`       | Réduire le texte                     |
| `Ctrl+0`       | Texte à sa taille normale            |
| `Ctrl+M`       | Carte mentale                        |
| `Ctrl+/`       | Source Markdown                      |
| `Ctrl+,`       | Réglages                             |

#### Texte {#keyboard-shortcuts-text}

| Raccourci      | Action                  |
|:---------------|:------------------------|
| `Ctrl+B`       | Gras                    |
| `Ctrl+I`       | Italique                |
| `Ctrl+U`       | Souligné                |
| `Ctrl+Shift+X` | Barré                   |
| `Ctrl+Shift+H` | Surligné                |
| `Ctrl+E`       | Code                    |
| `Ctrl+K`       | Lien vers une adresse   |
| `Ctrl+Shift+M` | Formule dans la ligne   |
| `Ctrl+Shift+N` | Note personnelle        |
| `Ctrl+Shift+V` | Coller en texte simple  |

#### Blocs {#keyboard-shortcuts-blocks}

| Raccourci                   | Action                                              |
|:----------------------------|:----------------------------------------------------|
| `Ctrl+Alt+1` à `3`          | Titre 1 à 3                                         |
| `Ctrl+Alt+0`                | Texte simple                                        |
| `Ctrl+Shift+7`              | Liste numérotée                                     |
| `Ctrl+Shift+8`              | Liste à puces                                       |
| `Ctrl+Shift+9`              | Liste de tâches                                     |
| `Ctrl+Shift+.`              | Citation                                            |
| `Ctrl+Enter`                | Cocher ou décocher                                  |
| `Tab` `Shift+Tab`           | Augmenter, réduire le retrait ; cellule suivante, précédente |
| `Alt+↑` `Alt+↓`             | Déplacer le bloc                                    |
| `Alt+Shift+↑` `Alt+Shift+↓` | Déplacer la section                                 |
| `Ctrl+Shift+D`              | Dupliquer                                           |
| `Ctrl+Shift+K`              | Supprimer                                           |
| `Ctrl+Shift+T`              | Plier ou déplier un bloc                            |

#### Carte mentale {#keyboard-shortcuts-mind-map}

| Raccourci                   | Action                                         |
|:----------------------------|:-----------------------------------------------|
| `Enter`                     | Nouvelle idée à côté de celle-ci               |
| `Tab`                       | Nouvelle idée sous celle-ci                    |
| Flèches                     | Idée suivante, depuis le bord du texte         |
| `Alt+↑` `Alt+↓`             | Déplacer l’idée                                |
| `Alt+Shift+→` `Alt+Shift+←` | Mettre sous l’idée du dessus, faire sortir     |
| `Ctrl+Shift+8` `9`          | Changer en élément de liste, en case à cocher  |
| `Ctrl+Alt+1`                | Changer en titre                               |
| `Ctrl+Enter`                | Cocher ou décocher                             |
| `Ctrl+Shift+K`              | Supprimer l’idée et ce qui est dessous         |
| `Shift+Tab` `Esc`           | Aller aux boutons, revenir à la page           |

#### Chercher et corriger {#keyboard-shortcuts-find-and-correct}

| Raccourci       | Action                                            |
|:----------------|:--------------------------------------------------|
| `Ctrl+F`        | Chercher dans le document                         |
| `Ctrl+H`        | Chercher et remplacer                             |
| `F3` `Shift+F3` | Résultat suivant, précédent                       |
| `F7`            | Faute suivante                                    |
| `Ctrl+.`        | Corriger la faute                                 |
| `Ctrl+Shift+G`  | Corriger avec l’assistant d’écriture              |
| `Ctrl+Shift+A`  | Demander une modification à l’assistant d’écriture |
| `Ctrl+Z`        | Annuler                                           |
| `Ctrl+Shift+Z`  | Rétablir                                          |

> [!tip] Claviers français
> `Ctrl+;` corrige aussi, et `Ctrl+:` montre aussi la source Markdown, car `.` et `/` demandent `Shift` sur un clavier AZERTY.

### Glossaire {#glossary}

Les mots que ce manuel emploie pour les choses de Feuillet.

- **Bibliothèque** : le dossier qui contient vos documents. Voir [Organiser la bibliothèque](#organising-the-library).
- **Bloc** : un morceau de page qui se déplace et se modifie d’un seul tenant, comme un paragraphe ou un tableau. Voir [Écrire par blocs](#writing-in-blocks).
- **Bloc repliable** : un encadré qui se plie. Voir [Blocs repliables](#callouts-and-toggles-toggles).
- **Encadré** : une boîte qui se détache du texte. Voir [Encadrés et blocs repliables](#callouts-and-toggles).
- **Markdown** : une façon d’écrire du texte mis en forme dans un simple fichier texte, que beaucoup de programmes savent lire. Voir [Voir le Markdown](#formatting-text-see-the-markdown).
- **Palette** : la liste de toutes les commandes et de tous les documents, ouverte avec `Ctrl+P`. Voir [Rechercher](#finding-things).
- **Pièce jointe** : une image gardée dans le dossier `attachments`, à côté du document qui la montre. Voir [Images](#tables-and-pictures-pictures).
- **Propriété** : une information sur un document, gardée en haut de son fichier. Voir [Propriétés du document](#document-properties).
- **Rétrolien** : un lien vu depuis sa cible, c’est-à-dire une page qui mène à celle-ci. Voir [Rétroliens](#links-and-wiki-pages-backlinks).
- **Version** : le texte d’un document tel qu’il était à un moment antérieur. Voir [Enregistrement et versions antérieures](#saving-and-earlier-versions).
