# Guide de marque Vox Ice — « Clair minéral chaud »

Direction décidée en Phase 1 (Q6, choix utilisateur) : surfaces claires
minérales, accent terracotta/ocre, un seul rappel « glacier » (le haut du
cube). Aucun élément visuel repris de MagicaVoxel (logo/fonts/icônes
d'origine non utilisés).

## Logo

`assets/logo.svg` : cube isométrique voxel — face supérieure glacier pâle
`#BFE3EA`, face gauche terracotta `#C45A2E`, face droite ocre `#D98E32`,
pastille minérale claire en haut (le voxel en cours d'édition). Zone de
protection : hauteur d'une face. Ne pas ré-exporter en dégradé, ne pas
tourner, ne pas placer sur fond terracotta saturé.

## Couleurs (source : `tokens.json`)

Fonds minéraux `#F7F3EC → #E2D8C6`, texte brun chaud `#3B332A`,
accent primaire terracotta `#C45A2E` (sélection, actions), ocre `#D98E32`
secondaire, glacier réservé au logo et aux états « froids » (rendu).
Contrastes : texte `#3B332A` sur `#F4EFE6` ≈ 11:1 (AA/AAA texte).

## Typographie

Cible : Space Grotesk (titres), Inter (UI), IBM Plex Mono (valeurs
numériques/coords). **Statut** : à embarquer après vérification des
licences OFL officielles ; l'application utilise la pile système tant
que ce n'est pas fait (aucune police propriétaire type Calibri/Consolas
de la référence n'est redistribuée).

## Icônes

Set fonctionnel à produire en Phase 6 (traits 1.5px, grille 24px,
coins 2px) : nouveau, ouvrir, enregistrer, undo/redo, brosses
(attach/erase/paint), caméra, cube, grille, œil. Ne pas réutiliser les
glyphes Font Awesome/Material/Ionicons embarqués dans la référence.

## Application dans l'UI (Phase 6, en cours)

`vox-app` applique déjà les tokens : fond panneau `#F4EFE6`, sélection
terracotta `#C45A2E`, survol `#E2D8C6`, texte hérité du thème clair.
