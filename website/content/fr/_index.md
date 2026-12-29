---
title: Feuillet
description: Un traitement de texte paisible pour votre ordinateur. Vous écrivez par blocs, et chaque document est un simple fichier Markdown dans un dossier à vous.
---

# Un traitement de texte paisible pour votre ordinateur

Vous écrivez par blocs, sans syntaxe qui gêne. Chaque document est un simple fichier Markdown dans un dossier à vous. Pas de compte, pas de serveur, pas de télémétrie.

[Télécharger](#download) [Lire le manuel](manual/) [♥ Soutenir le projet](https://ko-fi.com/kbarni)

![Un document dans Feuillet : un titre, un encadré, une liste de tâches et une formule, avec les autres documents du dossier à côté.](theme)

---

Feuillet a commencé comme un projet personnel, pour mes propres écrits professionnels. Ce n’est pas le clone d’une autre application : je l’ai conçu à partir de plus de vingt ans d’expérience dans la recherche et l’enseignement supérieur. Le but était un traitement de texte simple et intuitif, qui sait se faire oublier et vous laisse à votre texte.

C’est un éditeur Markdown dopé : à l’aise avec les textes longs et les écrits universitaires, et tout aussi pratique pour de simples notes ou un wiki. C’est un logiciel libre : [le code](https://github.com/kbarni/Feuillet) est ouvert, sous licence GPL.

## Qu’allez-vous écrire ? {#uses}

- ![Un récit dans Feuillet. Le mode concentration estompe tout sauf le paragraphe en cours, une note personnelle y est ajoutée, et les guillemets prennent leur forme pendant la frappe.](prose)

  ### Récits et livres {#prose}

  Seulement la phrase que vous écrivez, et rien à cliquer.

  - Mode concentration (`F8`) et mode machine à écrire
  - Un objectif de mots pour le texte, et un pour la journée
  - Des notes personnelles, jamais exportées
  - Les bons guillemets pour chaque langue
  - Une carte mentale pour le plan
  - Un export mis en page comme un livre, en PDF, Word ou EPUB

- ![Une équation tapée en LaTeX apparaît comme une formule. Taper @stu propose l’article de Student, et la citation affiche Student (1908). Un renvoi au tableau prend son numéro.](science)

  ### Écrits scientifiques {#science}

  Pour les articles, les thèses et les cours.

  - Des formules en LaTeX, dessinées pendant la frappe
  - Des citations tirées de votre fichier BibTeX, dans le style de votre revue
  - Des figures, tableaux et équations qui se numérotent seuls, et des renvois qui suivent
  - Des tableaux avec légendes et cellules fusionnées
  - Des notes de bas de page, et du code en couleurs
  - Export en LaTeX, PDF et Word

- ![Deux crochets ouvrent la liste des documents. Le lien est suivi, le panneau latéral montre les pages qui y mènent, et la palette ouvre un troisième document.](wiki)

  ### Notes et wiki {#wiki}

  Un dossier de notes qui se connaissent.

  - Des liens entre les pages : tapez `[[`
  - Les liens entrants, pour voir quelles pages mènent ici
  - Des liens qui suivent quand vous renommez ou déplacez une page
  - La recherche dans tout le dossier
  - Des étiquettes et d’autres propriétés
  - Des listes de tâches, des encadrés et des sections à replier

- ![Un tableau est choisi dans le menu de la barre oblique et rempli au clavier. Puis la palette liste les formats d’export.](report)

  ### Rapports et documents courants {#reports}

  Lettres, comptes rendus, devoirs : tout ce qu’on confie à un traitement de texte.

  - Ouvre les fichiers Word et OpenDocument, et les pages web
  - Export en Word, OpenDocument et PDF
  - Tableaux, images et encadrés dans le menu `/`
  - L’orthographe vérifiée pendant la frappe, et la grammaire en anglais
  - Les versions antérieures, à comparer et à restaurer
  - Un assistant d’écriture pour corriger ou traduire, inactif tant que vous ne l’avez pas réglé
{.uses}

## Ouvrez, écrivez {#short key="/"}

Tapez `/` quand les mots ne suffisent plus : un menu liste tout ce qu’une page peut contenir. Si vous connaissez le Markdown, tapez-le : il prend forme au fur et à mesure.

Il est gratuit, et fonctionne sous Linux, Windows et macOS, et même dans un terminal. Il marche hors ligne, avec des menus en sept langues. [Obtenir Feuillet](#download)

![Une page écrite dans Feuillet : un titre, des mots en gras et surlignés, un encadré pris dans le menu, une liste de tâches et une formule. Puis le mode concentration estompe tout sauf le dernier paragraphe.](write)

## Une touche pour tout {#keys key="Ctrl P"}

Appuyez sur `Ctrl+P` et tapez quelques lettres : toutes les commandes et tous les documents sont là, avec leur raccourci à côté.

![La palette, filtrée par le mot export, liste les six formats d’export.](palette)

## Pensez sur une carte, écrivez sur la page {#map key="Ctrl M"}

`Ctrl+M` présente les titres et les listes d’un document en carte mentale. Posez vos idées avec `Enter` et `Tab`, déplacez des branches entières, puis appuyez de nouveau sur `Ctrl+M` : la carte est le plan de votre texte. Il n’y a rien à convertir, car les deux sont le même fichier.

![Une carte mentale est tapée idée par idée, et une idée est déplacée en haut. Puis le même document s’affiche en page, avec les idées pour titres.](map)

## Vos mots, dans un simple fichier {#files key="Ctrl /"}

Ce que vous écrivez est gardé en Markdown, un format de texte que tout éditeur peut ouvrir, dans un dossier que Git ou un disque synchronisé peut conserver. Les images sont dans un dossier à côté.

Cette page est faite de la même façon. [Voyez son Markdown](#source), puis revenez.

## Revenez à n’importe quel jour {#history key="Ctrl Shift Y"}

Feuillet enregistre pendant la frappe, et ne laisse jamais un fichier à moitié écrit. Les versions antérieures restent sur votre ordinateur, à comparer et à restaurer. Si un autre programme modifie le document ouvert, ses changements sont fusionnés avec les vôtres.

![L’historique des versions montre ce qui a été ajouté et retiré depuis hier.](history)

## Six thèmes {#themes key="Ctrl ,"}

Choisissez-en un, et ce site le prend aussi.

![Feuillet dans le thème choisi](themes)

## Télécharger Feuillet {#download}

| Système | Paquet | Fonctionne sur |
|:--------|:--------|:--------|
| Linux   | [Debian et Ubuntu](https://github.com/kbarni/Feuillet/releases/latest/download/feuillet_amd64.deb) | Ubuntu 24.04, Debian 13 ou plus récent |
|         | [AppImage](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64.AppImage) | Les mêmes, ou Fedora 40 ; rien à installer |
|         | [Flatpak](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64.flatpak) | Toute distribution |
| Windows | [Installateur](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-x86_64-setup.exe) | Windows 10 et 11 |
| macOS   | [Image disque](https://github.com/kbarni/Feuillet/releases/latest/download/Feuillet-universal.dmg) | macOS 11 ou plus récent, puce Apple et Intel |

Linux et Windows demandent un processeur 64 bits (x86). Chaque paquet contient aussi l’éditeur pour le terminal et l’outil en ligne de commande. [Toutes les versions et leurs sommes de contrôle](https://github.com/kbarni/Feuillet/releases)

Les paquets n’ont pas de certificat payant, et deux systèmes bloquent donc le premier lancement. Sous Windows, choisissez *Informations complémentaires*, puis *Exécuter quand même*. Sous macOS, ouvrez *Réglages Système*, puis *Confidentialité et sécurité*, et choisissez *Ouvrir quand même*.
