---
title: Feuillet
description: Un traitement de texte paisible pour votre ordinateur. Vous écrivez par blocs, et chaque document est un simple fichier Markdown dans un dossier à vous.
---

# Un traitement de texte paisible pour votre ordinateur

Vous écrivez par blocs, sans syntaxe qui gêne. Chaque document est un simple fichier Markdown dans un dossier à vous. Pas de compte, pas de serveur, pas de télémétrie.

[Télécharger](#download) [Lire le manuel](manual/) [♥ Soutenir le projet](https://ko-fi.com/kbarni)

![Un document dans Feuillet : un titre, un encadré, une liste de tâches et une formule, avec les autres documents du dossier à côté.](theme)

---

## Ouvrez, écrivez {#short}

- ![Une nouvelle page avec un titre et une phrase. Une barre oblique a ouvert le menu des blocs.](card-page) **Rien ne gêne** Seulement vous et la page. Tapez `/` quand les mots ne suffisent plus.
- ![Le même document, tel que son fichier le contient, en texte Markdown.](card-file) **À vous pour de bon** De simples fichiers dans votre dossier, qui s’ouvrent avec ou sans Feuillet.
- ![Une carte mentale : Leaves, avec trois idées en dessous.](card-map) **De l’idée au plan** Esquissez une carte mentale ; une touche en fait le plan de votre texte.
- ![Une formule dans un texte, et une citation de Student (1908).](card-science) **Des notes à la thèse** Notes liées, formules, citations et figures numérotées, au même endroit.
- ![La palette liste les six formats d’export.](card-export) **Prêt à rendre** Envoyez-le en Word, PDF, ODT, EPUB, LaTeX ou page web.
- ![Une version antérieure, avec en rouge et en vert ce qui a été retiré et ajouté depuis.](card-history) **Rien ne se perd** Tout s’enregistre pendant la frappe, et la version d’hier est encore là.
- ![Les réglages de l’assistant d’écriture : inactif tant que vous n’indiquez pas de serveur.](card-assistant) **Personne ne regarde** Il marche hors ligne et sans compte. L’IA n’aide que si vous l’invitez.
- ![Le menu qui choisit la langue de l’interface.](card-languages) **Il parle votre langue** Des menus en sept langues, et l’orthographe vérifiée pendant que vous écrivez.
{.closeups}

Il est gratuit, et fonctionne sous Linux, Windows et macOS, et même dans un terminal. [Obtenir Feuillet](#download)

![Une page écrite dans Feuillet : un titre, des mots en gras et surlignés, un encadré pris dans le menu, une liste de tâches et une formule. Puis le mode concentration estompe tout sauf le dernier paragraphe.](write)

## Une touche pour tout {#keys key="Ctrl P"}

Appuyez sur `Ctrl+P` et tapez quelques lettres : toutes les commandes et tous les documents sont là, avec leur raccourci à côté. Tapez `/` pour le menu de ce qu’une page peut contenir. Si vous connaissez le Markdown, tapez-le : il prend forme au fur et à mesure.

![La palette, filtrée par le mot export, liste les six formats d’export.](palette)

## Pour les textes longs et soignés {#science key="@"}

Les formules se dessinent pendant que vous les tapez en LaTeX. Les tableaux ont des légendes et des cellules fusionnées. Figures, tableaux et équations se numérotent seuls, et les renvois suivent. Les citations viennent de votre fichier BibTeX, dans le style de votre revue.

![Une équation tapée en LaTeX apparaît comme une formule. Taper @stu propose l’article de Student, et la citation affiche Student (1908).](science)

## Pensez sur une carte, écrivez sur la page {#map key="Ctrl M"}

`Ctrl+M` présente les titres et les listes d’un document en carte mentale. Posez vos idées avec `Enter` et `Tab`, déplacez des branches entières, puis appuyez de nouveau sur `Ctrl+M` : la carte est le plan de votre texte. Il n’y a rien à convertir, car les deux sont le même fichier.

![Une carte mentale est tapée idée par idée, et une idée est déplacée en haut. Puis le même document s’affiche en page, avec les idées pour titres.](map)

## Des notes qui se connaissent {#wiki key="[["}

Deux crochets relient un document à un autre. Suivez le lien, et voyez de l’autre côté quelles pages y mènent. Renommez ou déplacez un document, et Feuillet propose de mettre à jour les liens vers lui.

![Deux crochets ouvrent la liste des documents. Le lien est suivi, le panneau latéral montre les pages qui y mènent, et la palette ouvre un troisième document.](wiki)

## Vos mots, dans un simple fichier {#files key="Ctrl /"}

Ce que vous écrivez est gardé en Markdown, un format de texte que tout éditeur peut ouvrir, dans un dossier que Git ou un disque synchronisé peut conserver. Les images sont dans un dossier à côté.

Cette page est faite de la même façon. [Voyez son Markdown](#source), puis revenez.

## Revenez à n’importe quel jour {#history key="Ctrl Shift Y"}

Feuillet enregistre pendant la frappe, et ne laisse jamais un fichier à moitié écrit. Les versions antérieures restent sur votre ordinateur, à comparer et à restaurer. Si un autre programme modifie le document ouvert, ses changements sont fusionnés avec les vôtres.

![L’historique des versions montre ce qui a été ajouté et retiré depuis hier.](history)

## Six thèmes {#themes key="Ctrl ,"}

Choisissez-en un, et ce site le prend aussi.

![Feuillet dans le thème choisi](themes)

## Télécharger Feuillet VERSION {#download}

| Système | Paquet | Fonctionne sur |
|:--------|:--------|:--------|
| Linux   | [Debian et Ubuntu](https://github.com/kbarni/Feuillet/releases/download/vVERSION/feuillet_VERSION-1_amd64.deb) | Ubuntu 24.04, Debian 13 ou plus récent |
|         | [AppImage](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-x86_64.AppImage) | Les mêmes, ou Fedora 40 ; rien à installer |
|         | [Flatpak](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-x86_64.flatpak) | Toute distribution |
| Windows | [Installateur](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-x86_64-setup.exe) | Windows 10 et 11 |
| macOS   | [Image disque](https://github.com/kbarni/Feuillet/releases/download/vVERSION/Feuillet-VERSION-universal.dmg) | macOS 11 ou plus récent, puce Apple et Intel |

Linux et Windows demandent un processeur 64 bits (x86). Chaque paquet contient aussi l’éditeur pour le terminal et l’outil en ligne de commande. [Toutes les versions et leurs sommes de contrôle](https://github.com/kbarni/Feuillet/releases)

Les paquets n’ont pas de certificat payant, et deux systèmes bloquent donc le premier lancement. Sous Windows, choisissez *Informations complémentaires*, puis *Exécuter quand même*. Sous macOS, ouvrez *Réglages Système*, puis *Confidentialité et sécurité*, et choisissez *Ouvrir quand même*.

## Qui le fait {#author}

Feuillet a commencé comme un projet personnel, conçu pour les écrits professionnels de son auteur après plus de vingt ans dans la recherche et l’enseignement supérieur. C’est un logiciel libre : [le code](https://github.com/kbarni/Feuillet) est ouvert, sous licence GPL.
