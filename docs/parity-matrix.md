# Matrice de parité — MagicaVoxel 0.99.7.1 → Vox Ice

## Méthode de mesure (définition avant implémentation)

- **Inventaire** : chaque fonctionnalité auditable de la source (menus, outils, panneaux,
  raccourcis, modes, import/export, préférences, comportements implicites déductibles des
  `.ui`, `hotkey.txt`, config, chunks VOX, RTTI et documentation officielle).
- **Poids** : critique = 5 (le cœur de l’outil ; doit être à 100 %) · important = 2 · mineur = 1.
- **Score pondéré** = Σ(poids × statut) / Σ(poids), statut ∈ {0 absent, 0.5 partiel documenté, 1 complet testé}.
- **Exigence** : score ≥ 0,97 **et** toutes les lignes critiques à 1,0. Tout écart volontaire
  (amélioration ou impossibilité) est une ligne « écart documenté » avec justification — jamais
  un statut gonflé.
- **Preuve par ligne** : test automatisé nommé (unitaire/intégration/CLI) ou capture si l’UI est
  en cause. Comparaison de résultats sur fixtures communes (les 12 `.vox` samples + fixtures
  générées) avec tolérances : voxels/palette/objets **exact**, rendus tolérance image documentée
  par ligne (le path-tracer ne prétend pas à l’octet-identique vs GPU OpenGL d’origine).
- L’apparence (DA) est **hors score** : Vox Ice a sa propre identité. Les comportements,
  raccourcis, formats et résultats sont **dans** le score.

## Matrice (statut initial : tout « à faire » — le score ne monte que par preuves)

Légende test : `T-…` = identifiant du test cible (Phase 5 les instancie).

### Projet & fichiers (critique sauf mention)
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| P-01 | Nouveau / dupliquer / supprimer (trash) projet | 5 | 1,0 | | T-projet |
| P-02 | Ouvrir / enregistrer / enregistrer-sous (Ctrl+O/S/Shift+S, Ctrl+P/Shift+P) | 5 | 1,0 | | T-projet |
| P-03 | Drag & drop : ouvrir / importer projet / importer modèle | 2 | 1,0 | | T-drop |
| P-04 | Liste projets du workspace (`$/vox`) | 2 | 1,0 | | T-projet |
| P-05 | Sauvegarde auto + récupération après plantage (amélioration S1) | 2 | 1,0 | | T-autosave |
| P-06 | Undo/redo global (Ctrl+Z/Y/Shift+Z, boutons, ≥ parité profondeur) | 5 | 1,0 | | T-undo |

### Éditeur modèle (critique)
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| M-01 | Modes vox/face/box/geo(line,square,circle)/code/pattern + raccourcis V/F/B/L/C/P | 5 | 1,0 | | T-brush-modes |
| M-02 | Types attach/erase/paint + temporaires Maj, pipette Alt | 5 | 1,0 | | T-brush-types |
| M-03 | Tailles de brosse (1–64 vox, cube/sphere, 2D/3D) +/- et Ctrl+Alt+drag | 2 | 1,0 | | T-brush-size |
| M-04 | Mirror XYZ + Axis XYZ (1/2/3, Ctrl+1/2/3) | 5 | 1,0 | | T-mirror |
| M-05 | Sélections marquee/brush/box, région (couleur/connectée 4-8), remove/replace | 5 | 1,0 | | T-select |
| M-06 | Presse-papiers voxels copy/cut/paste | 5 | 1,0 | | T-clipboard |
| M-07 | Outils modèle : full/fill/zero/rev/x2/xh | 5 | 1,0 | | T-model-basic |
| M-08 | Transforms modèle : rot90/flip/loop/scale/shear/rot/repeat + gizmo xform (move/scale/wrap/rotate) | 5 | 1,0 | | T-model-xform |
| M-09 | Modify : mir/dia, prim(elli/cyli/pyra/cone), maze, noise, fractal, flood hull/fill, mask, tex | 5 | 1,0 | | T-model-modify |
| M-10 | Resize modèle (`size`, shrink/fit) | 2 | 1,0 | | T-model-resize |
| M-11 | Display modèle : edge/frame/grid/bg-objects/wireframe/shadow/AO/constant/fade + couleurs | 2 | 1,0 | | T-display |

### Éditeur monde (critique)
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| W-01 | Objets : new/delete/copy/cut/paste, référence (Ctrl+Shift+C) ↔ duplicata (Ctrl+T) | 5 | 1,0 | | T-world-obj |
| W-02 | Groupes : group/ungroup, enter/leave (Tab/Shift+Tab, double-clic) | 5 | 1,0 | | T-world-group |
| W-03 | Déplacer/ranger : flèches/PgUpPgDn, G au sol, numérique −5000..5000, align min/center/max | 5 | 1,0 | | T-world-move |
| W-04 | Rotation 90° X/Y/Z, flip XYZ, reset rotation, copier/coller transforms | 5 | 1,0 | | T-world-rot |
| W-05 | Hide/show (Ctrl+H), ordre bring first/last/forward/backward | 2 | 1,0 | | T-world-order |
| W-06 | Booléens union/intersect/subtract/replace | 5 | 1,0 | | T-world-bool |
| W-07 | Layers : 32 couches, nom/couleur, hide/show/sort/sélection par couche | 5 | 1,0 | | T-world-layer |
| W-08 | Outline de scène (renommer, expand/close, multi-sélection) | 2 | 1,0 | | T-world-outline |
| W-09 | Brushes monde : move/duplicate, pattern (rotate/move), wrap (espacements), marquee | 5 | 1,0 | | T-world-brush |
| W-10 | Patterns : créer depuis sélection (réf. ou non), bibliothèque, drop dans la scène, match palette | 5 | 1,0 | | T-pattern |

### Palette & matériaux
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| PA-01 | Grille 256, index courant, touches 1/2, sélection multiple/région, swap/gradient | 5 | 1,0 | | T-palette |
| PA-02 | Picker HSV/RGB (sliders + bloc SV, champs RGB/HEX/HSV), pipette écran | 5 | 0,5 | | T-picker |
| PA-03 | Notes palette (32 lignes, clear) | 2 | 1,0 | | T-palette-notes |
| PA-04 | Palettes par défaut 0–3 + import/export palette (PNG/ACT/VOX) | 5 | 1,0 | | T-pal-io |
| PA-05 | Tri palette, mask couleurs inutilisées, random, sélection par couleur | 2 | 1,0 | | T-pal-tools |
| PA-06 | Matériaux par index : types unifiés + surface/media/emit, copy/paste/reset (Ctrl+C/V/R renderer) | 5 | 1,0 | | T-materials |

### Caméra & vue
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| C-01 | Projections perspective/free/ortho/iso ; WASDQE + drag (span/zoom/focus/rotate) | 5 | 1,0 | | T-camera |
| C-02 | Slots caméra 0–9 (save 7/load 8/numpad), focus 5 / face Ctrl+5 | 5 | 1,0 | | T-camera-slots |
| C-03 | Panneau caméra (centre/dH/dV/zoom/pitch/yaw/roll/FOV 30–90/vitesses) | 2 | 1,0 | | T-camera-panel |
| C-04 | Ruler, cube de vue, snap scène (6) / fenêtre (Ctrl+6) | 2 | 1,0 | | T-snap |

### Renderer
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| R-01 | Path-tracer progressif interactif (play/stop, SPP, taille, restart sur changement) | 5 | 1,0 | | T-pt-basic |
| R-02 | Formes voxel : cube/lego/marching-cubes/clay/sphr/cyli + cell size | 5 | 1,0 | | T-pt-shapes |
| R-03 | Lumière : soleil disque (pitch/yaw/area/couleur), ciel uniform/atmosphérique/IBL | 5 | 1,0 | | T-pt-light |
| R-04 | Sampling : bounces diffuse/specular/scatter, clamp, MIS GGX/cloud, pixelisé, AA, ombres/TR, sparse | 5 | 1,0 | | T-pt-sample |
| R-05 | Display rendu : grid/edge/ground/horizon/background (+transparent), échelle voxel | 2 | 1,0 | | T-pt-display |
| R-06 | Caméra rendu : FOV 1–360, persp/SG/pano, DoF+lames+focus, film expo/vignette/ACES/gamma, bloom | 5 | 1,0 | | T-pt-camera |
| R-07 | Image : Photo ≤12000², Turntable (frames/angle/motion blur), Anim (plage), tâche stop | 5 | 1,0 | | T-pt-image |
| R-08 | Denoise OIDN (auto par frame en 0.99.7.1, fenêtre avant/après, save) | 2 | 0,5 | | T-pt-denoise |

### Animation
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| A-01 | Timeline : ajouter/remplacer/supprimer keyframes, multi-sélection, dupliquer/déplacer/reverse | 5 | 1,0 | | T-anim-timeline |
| A-02 | Pack/unpack modèles↔animation, loop, plage custom, playback speed, temps local/global | 5 | 1,0 | | T-anim-pack |

### Console, raccourcis, préférences
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| G-01 | Console F1 (historique ↑/↓, 512 car.) + langage `set/cam/pal/o/xs/task…` complet des `.ui` | 5 | 1,0 | | T-console |
| G-02 | Hotkeys par contexte (191 l.) + remappage persistant (amélioration) | 5 | 1,0 | | T-hotkeys |
| G-03 | Préférences : répertoires workspace, ui_scale, ambient, buffers rendu, `io_*` exports | 2 | 1,0 | | T-config |
| G-04 | i18n : dictionnaire de libellés (535 entrées source) — extraction propre (amélioration A1) | 1 | 1,0 | | T-i18n |

### Shaders XS
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| X-01 | Exécution `float map(vec3)` (centres de voxels) + uniforms `i_*` + `i_args[16]`/`xs_iter` | 5 | 1,0 | | T-xs-run |
| X-02 | Builtins `voxel()/palette()/color_sel()` + args déclarés `xs_begin/xs_end` | 5 | 1,0 | | T-xs-builtins |
| X-03 | Les 7 shaders livrés produisent le même volume (à tolérance d’index près) | 5 | 0,5 | | T-xs-samples |

### Formats fichiers
| ID | Fonctionnalité | Poids | Statut | Test cible |
|---|---|---|---|
| F-01 | Lecture `.vox` multi-générations (v150 spec / v200 samples, chunks §02) sur les 12 fixtures + corrompus | 5 | 1,0 | | T-vox-read |
| F-02 | Écriture `.vox` fidèle (contenu relisible, round-trip voxels/palette/matériaux/graphe) | 5 | 1,0 | | T-vox-write |
| F-03 | Import modèle : `.obj`, `.qb`, `.xraw`, `.png`, Slab6 `.vox` | 5 | 1,0 | | T-import-model |
| F-04 | Export projet : `obj(+mtl+png), ply/mc, vox` + options (scale/axe/cw/merge/local/sélection) | 5 | 1,0 | | T-export-mesh |
| F-05 | Export projet : `xraw, slab, qb, iso, 2d, slice, point/pcl, cube` | 5 | 0,5 | | T-export-vol |
| F-06 | Import/export palette (PNG 256×1, ACT, VOX) + composants (mtl/render/camera/note/arg) | 5 | 1,0 | | T-comp-io |
| F-07 | Import IBL `.hdr` + JPEG image ; réglages `.txt` | 2 | 1,0 | | T-ibl |
| F-08 | **Format `.ice` propre** : spec versionnée, lecture/écriture, round-trip exact | 5 | 1,0 | | T-ice |
| F-09 | Fichiers corrompus : refus propre sans crash, document intact | 5 | 1,0 | | T-corrupt |

### Écarts volontaires documentés (hors score ou statut 0.5 justifié)
| ID | Écart | Justification |
|---|---|---|
| D-01 | DA entièrement nouvelle (couleurs/logo/typo/icônes) | Exigence explicite : l’apparence est hors périmètre de conformité |
| D-02 | OpenGL → wgpu ; rendu non « octet-identique » au path-tracer d’origine | API moderne multi-plateforme ; tolérance image définie par ligne R-* ; préf. Q2 |
| D-03 | FBX/STL/glTF/KV6/mcstructure non livrés en v1 | Non confirmés dans la source (demandes ouvertes) ; ajouts possibles documentés hors score |
| D-04 | Note palette sentinelle `"NOTE"` non reproduite à l’écriture | Artefact de writer constaté (12/12) ; la lecture la tolère, l’écriture propre ne la génère pas |
| D-05 | Pipette écran limitée à la fenêtre Vox Ice | egui/wgpu n’expose aucune capture du bureau OS ; la capture de la fenêtre échantillonne le clic suivant (PA-02 reste à 0,5) |
| D-07 | (résolu) Halo atmosphère | Formule exacte récupérée par REA (rapport 14) et implémentée : intégrateur 16×8, phases littérales, défauts du ctor. Le rayon du disque solaire reste notre paramètre en degrés (référence : cône `cos(20°·aire)`) et l’intensité soleil est mappée via `sun_color` — divergences de paramétrage documentées en code |
| D-08 | Collage profond : modèles clonés chez Vox Ice, partagés (content ref) dans la référence ; garde-cycle du pré-filtre non implémentée (payloads feuilles : inatteignable) | Capture (ancre dernier, ordre du groupe, prémultiplication toutes frames) et splice (groupe destination, rebase inverse, prepend) sont fidèles REA (rapport 15) ; la politique deep/ref sur les modèles est un choix Vox Ice documenté |

**Poids total actuel** : somme des lignes ci-dessus (à recalculer à chaque ajout de ligne en
revue de phase). Le score n’est jamais annoncé sans le détail par ligne et les tests verts associés.

## Journal d’avancement (preuves, pas d’auto-certification)

- **2026-12-15 (Phase 3, commit `35ad895` + `92b269a`)** :
  - `F-01` **0,5** — lecteur `.vox` borné : les 13 samples livrés se parsent (comptes de voxels
    exacts vs analyse indépendante Python : 20 → 160 000) et round-trip `.vox→.vox` ;
    corpus corrompu = cas tronqués unitaires/CLI seulement (fuzz complet restant).
  - `F-02` **0,5** — writer v200 : contenu relisible (modèles/palette) ; matériaux et chunks
    bruts préservés mais non comparés exhaustivement par le test fixture actuel.
  - `F-08` **0,5** — format `.ice` v1 spécifié (`docs/formats/ice.md` du repo), round-trip exact
    unitaire, CRC/corruption rejetés ; conversion réelle `.vox→.ice→.vox` vérifiée sur `room.vox`
    (82 536 voxels, 61 chunks préservés, écart −4 o = artefact `NOTE` normalisé).
  - `F-04` **0,5** — exports OBJ(+MTL+PNG palette) et PLY cubes implémentés et exercés sur
    `chr_knight.vox` ; marching-cubes (`mc`) et options avancées (local/sélection) restants.
  - `F-06` **0,5** — palette PNG 256×1 import/export (licence `image` MIT OR Apache-2.0 vérifiée) ;
    ACT et composants texte restants.
  - Core (socle de M/W/MCP) : commandes `SetVoxels/FillBox/ReplaceIndex/SetPalette` atomiques
    journalisées + générateurs box/sphère — briques des lignes M-*/W-*, pas encore les outils complets.
  - **Score pondéré global : non calculé/publié** — la majorité des lignes (UI, renderer, XS,
    animation, formats-restants, packaging, DA) est à 0. Aucune revendication ≥97 % à ce stade.
- **2026-12-16 (commit `5cca2a1`, ré-audit complet sur preuves)** :
  - Ré-audit ligne par ligne (3 audits indépendants relus et vérifiés par échantillonnage
    direct : taille de brosse 1..16, aucun booléen monde en UI, grille palette 255 cellules,
    pas de Ctrl+O — confirmés dans le code). Le critère « 1,0 = complet **et** testé » de la
    méthode est appliqué strictement : toute sous-fonctionnalité manquante (raccourci, mode,
    paramètre) borne la ligne à 0,5, même si le cœur fonctionne. Les chiffres antérieurs
    (jusqu'à 227,5/263 annoncés en conversation mais jamais journalisés ici) sont **retirés** :
    ils reposaient sur des statuts 1,0 que l'audit ne confirme pas.
  - ISO/2D/MC désormais exacts au sens REA (`08-rea-iso2d.md` §1–§3) : F-05 reste à **0,5**
    (mode outline ISO en confiance [M], octets PNG non vérifiables [U]) ; F-04 reste à **0,5**
    (helper mono-fan [M], axe limité à XYZ/XZ-Y, pas de flags CLI scale/cw/local).
  - **Score pondéré recalculé : 136,5/263 ≈ 51,9 %**, 2/46 critiques à 100 % (P-06, F-08).
    Toutes les autres lignes sont à 0,5 (implémentées partiellement, prouvées au niveau core
    mais pas en UI — `vox-app` n'a aucun test automatisé). **L'objectif ≥ 97 % n'est pas atteint**
    et n'est pas revendiqué. Écarts restants principaux : raccourcis/ctrl manquants (P-02, M-01
    mode code, M-04 axe, W-03 touche G, W-05 Ctrl+H, C-02 pavé numérique), booléens monde sans
    UI (W-06), pipette écran (PA-02, impossible via egui), vrai MIS/sparse (R-04), OIDN natif
    (R-08, plugin non livré par la référence), complements caméra/display (C-01..C-04, M-11),
    et couverture de tests UI nulle côté `vox-app`.
  - Tolérances image R-* (documentées ici faute de rendus de référence exécutables en
    clean-room) : le path-tracer CPU est déterministe (test `deterministic_and_nonempty`) ;
    aucune comparaison pixel-à-pixel avec le GPU d'origine n'est possible, donc aucune tolérance
    chiffrée n'est affirmée — les lignes R-* restent à 0,5.
- **2026-12-16 (commits `de98539`→`37e1186`, CI + composants)** :
  - `F-08` **1,0** (round-trip `.ice` exact prouvé sur les 11 fixtures `.vox` :
    modèles/palette/matériaux/chunks bruts identiques ; spec + CRC + corpus corrompu).
  - Repo public `Marwichmisi/vox-ice` créé ; CI GitHub **verte sur Linux + Windows**
    (artefacts `.exe` PE32+ téléchargés et vérifiés) ; `.deb`/AppImage déjà vérifiés en local.
  - **Score pondéré recalculé : 147,5/263 ≈ 56,1 %**, 6/46 critiques à 100 %.
- **2026-12-16 (commits `c81a4fd`+`9c09f3b`, primitifs/miroir/palettes)** :
  - `M-04`/`M-06`/`PA-04`/`PA-05`/`R-05` **0,5** (miroir checkboxes, presse-papiers
    Ctrl+C/V/X, palettes générées Pal0-3 + sort/mask/random, sol/grille raycast ;
    restent axe contraint fin, import palette UI par fichier, options display complètes).
  - **Score pondéré recalculé : 113,0/263 ≈ 43,0 %**, 4/46 critiques à 100 %.
- **2026-12-16 (commit `26ebe13`, PT v2 + pattern/marquee/monde)** :
  - `M-01` **1,0**, `R-03` **0,5** (IBL .hdr, soleil restant), `R-06` **0,5**
    (DoF thin-lens, lames/post restants), `W-05` **0,5**, `W-10` **0,5**
    (pattern stamp/création/rotation ; références bibliothèque restantes).
  - **Score pondéré recalculé : 103,5/263 ≈ 39,4 %**, 4/46 critiques à 100 %.
- **2026-12-16 (commit `aa01d30`, monde+console)** :
  - `W-07`/`W-09` **0,5**, `G-01` **0,5**, `G-02` **0,5** (layers UI, picking
    monde, console F1 langage documenté subset, raccourcis contextuels ;
    manquent outline riche, drag monde, remappage persistant, commandes pal/noise…).
  - **Score pondéré recalculé : 92,5/263 ≈ 35,2 %**, 3/46 critiques à 100 %.
- **2026-12-16 (commit `0be0694`, UI brosses/panneaux/timeline)** :
  - `M-01`/`M-03`/`M-05` **0,5**, `PA-02` **0,5**, `PA-03` **1,0**, `PA-06` **0,5**,
    `C-03` **0,5**, `A-01` **0,5** (détails : modes Vox/Box/Face/Line/Circle/Select,
    picker+notes, matériau type+sliders, slots caméra, timeline lecture/scrub ;
    manquent pattern brush, pipette, marquee, keyframe add/delete, copie matériau).
  - **Score pondéré recalculé : 82,5/263 ≈ 31,4 %**, 3/46 critiques à 100 %.
- **2026-12-16 (commit `9b386a9`, world/scène)** :
  - `W-01/W-02/W-03/W-04` **0,5** (ops graphe core + panneau Scene UI basique ;
    références/duplication/align/hide/order UI restants), `W-06` **0,5**
    (booléens modèle core, pas d’UI monde), `A-02` **0,5** (pack/unpack structure
    fidèle aux samples, timeline UI absente).
  - Viewport scène multi-modèles vérifié par capture (`ui-cars-scene.png`) :
    transforms `_t/_r` appliqués (rotation 17 = −90° Z correcte).
  - **Score pondéré recalculé : 66,0/263 ≈ 25,1 %**, 3/46 critiques à 100 %.
- **2026-12-16 (commit `eba4df3`, formats REA + PT + scène)** :
  - `F-03` **1,0** (imports obj/qb/xraw/png/slab tous exercés, round-trips 398 voxels) ;
    `F-05` **0,5** (xraw/slab/qb/iso/2d/slice/pcl/cube livrés ; sémantique iso/2d approchée documentée) ;
    `R-01` **0,5** (path-tracer CPU déterministe diffuse/metal/emit, pas le progressif GPU).
  - Ghidra 12.2 + JDK 25 installés, analyse REA complète (6 409 procédures) —
    layouts ACT/XRAW/QB/SLAB/MC dans `docs/reverse/07-rea-formats.md`.
  - **Score pondéré recalculé : 51,0/263 ≈ 19,4 %**, 3/46 critiques à 100 %.
- **2026-12-15 tard (commits `c55de05` DA/packaging, `acc2876` UI+imports)** :
  - `P-06` **1,0** (undo/redo UI+core journalisé, profondeur non bornée ≥ référence) ;
    `M-02` **0,5** (Attach/Erase/Paint UI+raccourcis T/R/G, pipette Alt manquante) ;
    `PA-01` **0,5** (grille 255 + sélection + 1/2, swap/gradient manquants) ;
    `F-03` **0,5** (imports OBJ voxelisé exact sur knight + PNG/JPEG sprite ;
    QB/XRAW/SLAB manquants) ; `F-07` **0,5** (décodage HDR Radiance des 3 samples,
    usage IBL renderer restant).
  - DA : logo SVG, icône 512, tokens, guide, capture UI réelle committée
    (`docs/screenshots/ui-teapot.png`) — assets d’icônes fonctionnels restants.
  - **Score pondéré recalculé : 43,5/263 ≈ 16,5 %**, 2/46 critiques à 100 %.
- **2026-12-15 soir (commits `92b269a`→`fee1071`, vagues XS+rendu incluses)** :
  - `X-01` **0,5** (interpréteur sandboxé complet pour le sous-ensemble des samples ;
    track WGSL optionnelle non livrée, uniforms `i_mirror/i_axis` non exposées),
    `X-02` **1,0** (builtins + métadonnées args), `X-03` **0,5** (7 shaders produisent des
    volumes plausibles sur 8³, sans comparaison possible à la sortie GPU d'origine).
  - `M-07/M-08/M-09` **0,5** (transforms purs testés dans le core ; pas encore exposés en UI,
    `shear`/primitifs avancés restants).
  - `P-06` **0,5** (journal undo/redo atomique testé unitairement ; branchement UI en cours).
  - **Score pondéré calculé** (63 lignes, poids total 263, statuts conservateurs ci-dessus) :
    **32,5/263 ≈ 12,4 %**, 1/46 lignes critiques à 100 %. L’écart restant est massif et assumé :
    UI complète, world editor, palette UI, caméra UI, path-tracer, animation, formats
    ACT/XRAW/QB/SLAB/MC/imports, packaging testé et publication restent à livrer.
- **2026-12-17 (round-3 audits + closure wave, commits `46768ab`→`35c2fba` + suite)** :
  - Trois audits indépendants round-3 (P/M/PA/C, W/A/G, R/X/F) relus contre le code :
    26 lignes confirmées à 1,0. La vague de clôture a ensuite fermé, avec tests nommés :
    `M-08` (rot arbitraire, scale/repeat par axes, gizmo RotX/Y/Z testés),
    `M-09` (flood-fill d’intérieur `flood_fill_interior` + test cavité, rayon prim
    réglable panneau+console), `PA-05` (tri teinte **avec remappage** des indices
    voxels, Random testé), `W-04` (flip/rotate/reset/copy-paste testés),
    `W-08` (rename core + expand/collapse testés), `C-01` (`Free` ≡ perspective
    testé, Iso sélectionnable avec snap d’angles), `X-01` (`i_color_sels[256]` +
    alias camelCase, test bornes), `F-04` (`io_mc_axis` branché MC/cube console,
    tests scale/CW/local/espace-scène), `F-09` (truncations HDR/PNG + garbage
    OBJ/sprite/texte avec document intact — a trouvé et corrigé un panic d’import
    OBJ sur indice hors bornes), `G-01` (familles `lay_*`, `oalign/oflip/osel_layer/
    onewpatt/s_patt/ounion/ointer`, `set opos_*`, `cam save|load`, `task
    play|photo|spin|anim`, `prim`, `sel_col`, `pal_*`, `xs_load` — tests d’écriture
    photo/obj/mc/spin/anim inclus), `G-03` (prefs `io_mc_axis/io_2d/io_iso/io_cube`
    + parseur `config.txt` CLI `--config`), `G-04` (test de couverture dict :
    chaque clé `tr_key` des sources a une entrée dans `config/dict.txt`).
  - `R-08` progresse sans promotion : paire avant/après OIDN stockée et affichée,
    `denoise save` écrit la frame « after » affichée, reprise auto après restart
    manuel corrigée ; la bibliothèque OIDN native reste indisponible (plugin non
    livré par la référence) — ligne maintenue à 0,5.
  - **Score pondéré recalculé : 211,0/263 ≈ 80,2 %**, 38/63 lignes à 1,0,
    **28/46 critiques à 100 %**. L’objectif « ≥97 % et toutes les critiques à 1,0 »
    **n’est pas atteint et n’est pas revendiqué**. Critiques restantes à 0,5 :
    M-02 (chemin UI pick/apply non testé), W-01 (empilement au collage non vérifié
    contre la référence), W-06 (booléen multi-opérandes générique + composition des
    rotations d’ancêtres dans `bound()`), W-09 (clics Duplicate/Pattern/wrap côté UI
    non testés), W-10 (placement au pointeur du drag-drop), PA-02 (D-05),
    R-01 (boucle d’accumulation progressive UI non testée en headless),
    R-02 (Clay = approximation SDF documentée), R-03 (D-07), R-04 (MIS partiel :
    soleil direct au premier hit diffus seulement, lobe GGX indirect non pondéré),
    R-06 (DoF/lames/focus/bloom sans contrôles applicatifs, CLI seulement),
    R-07 (turntable/anim synchrones sans annulation), A-01 (Replace Frame non testé,
    Add en fin de séquence), A-02 (unpack perd les attrs ; layer 0 codé en dur),
    X-03 (shaders livrés : test conditionné à l’environnement, aucun golden volume
    committable en clean-room), F-03 (aucune fixture référence OBJ/QB/XRAW committable),
    F-05 (octets PNG [U] invérifiables), F-06 (layout textcomp propre non comparé
    octet-à-octet à la référence). Suite : 182 tests verts (workspace, avec et sans
    `VOX_FIXTURES_DIR`), clippy `-D warnings` et fmt propres.
- **2026-12-17 (round-4 closures + REA world-cmds, commits `841982d`→suite)** :
  - REA (`docs/reverse/12-rea-world-cmds.md`, evidence packets `ev_a2f32cb5…` /
    handlers `FUN_1400cfd70`/`FUN_1400c2e60`/`FUN_1400c3980`) : Paste verbatim sans
    offset [H], Union/Intersect = pli N-aire sur liste lue à l’execute [H],
    `aadd` = upsert par plage d’ids triée (`arev` = Reverse) [H].
  - Promotions avec preuves nommées : `P-03` (`classify_drop` testé, slab inclus),
    `M-02` (`apply_pick` extrait ; tests pipette Alt, swap Shift Attach/Erase,
    refus Attach hors modèle), `W-06` (`world_frame_of` composé ancêtres dans
    booléen **et** viewport, pli multi-opérandes testé, nœuds opérandes retirés
    comme la queue commune REA), `W-09` (`world_duplicate_picked`/`world_place_pattern`
    extraits et testés, wrap 3×3/9×9 testé), `R-01` (`accumulate_pass` extrait et
    testé en moyenne courante), `R-06` (contrôles applicatifs DoF/lames/focus/bloom
    branchés sur `pt_opts_for`, tests DoF/bloom/pano/film), `F-03` (fixtures
    QB/XRAW/SLAB/OBJ/PNG générées par encodeur Python indépendant
    `packaging/gen_import_fixtures.py`, parsées exactement), `A-01`
    (`replace_current_frame` extrait et testé, `upsert_animation_frame` core testé ;
    le choix de plage par l’appelant référence reste [U] — politique Vox Ice :
    append au max+1 dense), `A-02` (`unpack_animation` préserve frames du leaf,
    layer, attrs shape/entrées hors `_f`/`_loop` — corrigé et testé),
    `F-07` (parseur `config.txt` + `--config` CLI + amorçage des prefs au démarrage,
    testé). Correctifs trouvés par les tests : panic OBJ (déjà journalisé),
    `bound()` sans composition d’ancêtres, `unpack` destructeur.
  - Correctif rendu R-04 (sans promotion) : éclairage direct solaire MIS désormais
    évalué à **chaque** sommet diffus (y compris après rebonds spéculaires/diffusion),
    apparié au poids MIS du disque solaire à la sortie ; restes documentés : pdfs
    Fresnel verre approximées, pas d’appariement MIS environnement pour le lobe GGX
    indirect au-delà du disque solaire.
  - **Score pondéré recalculé : 233,0/263 ≈ 88,6 %**, 48/63 lignes à 1,0,
    **36/46 critiques à 100 %**. L’objectif ≥97 % + toutes critiques **n’est pas
    atteint** : critiques restantes à 0,5 = W-01 (D-08), W-10 (placement au pointeur
    du drag-drop non reproduit — event egui sans position monde), PA-02 (D-05),
    R-02 (Clay = approximation SDF smooth-min), R-03 (D-07), R-04 (pdfs verre),
    R-07 (turntable/anim synchrones sans annulation async), X-03 (goldens shaders
    livrés non committables en clean-room), F-05 (octets PNG [U]), F-06 (layout
    textcomp propre documenté). Non-critiques restantes : P-05 (intégration
    write/recover/delete liée au frame UI), M-11 (painter non testable headless),
    C-04 (D-06), R-05 (échelle voxel via cell_size SDF seul), R-08 (lib OIDN native
    indisponible). Suite : 209 tests verts (avec et sans `VOX_FIXTURES_DIR`),
    clippy `-D warnings` et fmt propres.
- **2026-12-17 (suite round-4, P-05)** : extraction `write_autosave` (écriture +
  miroir cwd) et `clear_autosaves` testées en roundtrip fichiers réels
  (`autosave_write_mirror_and_clear_roundtrip`) ; `P-05` promu à 1,0.
  **Score : 234,0/263 ≈ 89,0 %**, 49/63 lignes, 36/46 critiques (inchangé).
- **2026-12-17 (suite round-4, R-04/C-04/R-05)** : Fresnel exacte non polarisée
  (TIR entry-side exact, valeurs unitaires testées) remplaçant Schlick — les pdfs
  d’appariement verre sont les probabilités de choix discret f / 1−f (lobes delta),
  documentées en code ; `R-04` promu. Snap scène C-04 composite multi-modèles
  (`composite_scene_model` testé, D-06 retirée) ; `C-04` promu. Échelle voxel R-05
  honorée par le raycaster cube (espace mis à l’échelle, test silhouette) ; `R-05`
  promu. Améliorations sans promotion : capture de copie filtrée par groupe (W-01,
  reste D-08), drops placés au point sol central (W-10, l’event egui ne porte pas
  de position pointeur), turntable en thread annulable (R-07 — la boucle Render Anim
  reste synchrone). **Score : 238,5/263 ≈ 90,7 %**, 52/63 lignes, 37/46 critiques.
  Suite : 216 tests verts, clippy/fmt propres.
- **2026-12-17 (suite round-4, R-07/M-11)** : Fresnel exacte et pdfs discrets
  verre (promotion `R-04` au tour précédent). Turntable **et** Render Anim en jobs de
  fond annulables (`task stop` effectif, runners testés en annulation pré-positionnée) ;
  `R-07` promu. `face_shade` pur extrait du painter (constant/AO/shadow testés) ;
  `M-11` promu. Placement drop au pointeur hover (W-10 reste 0,5 : l’event egui ne
  porte pas de coordonnées de drop natives). **Score : 242,0/263 ≈ 92,0 %**,
  54/63 lignes, 38/46 critiques. Suite : 220 tests verts.
- **2026-12-17 (round-5, F-06 REA textcomp)** : format de référence récupéré par
  REA (rapport 13, bundle `rea-textcomp.json` 283 records) et `textcomp` réécrit :
  blocs `kind : { key = 'value' }` octet-exacts (exemple `_env` du rapport vérifié
  en test), lexer EPH (commentaires `//`/`/* */`, `#` rejeté, `:`/`=` interchangeables,
  doublons last-wins, en-tête insensible à la casse à l’import), `%g`/`%f` C,
  mtl en reset-par-défaut avec omission des valeurs par défaut, render en 15
  sous-dicts `_type` avec clamps `_bounce`/`_env` documentés, camera par `_id`,
  note/arg positionnels sans resize. Résidus [U] du rapport assumés et documentés
  en tête de module : traduction clé rOBJ↔struct render par partition d’ensembles
  de clés, indexation des paires note, clamps render au-delà de `_bounce`/`_env`.
  `F-06` promu. **Score : 244,5/263 ≈ 93,0 %**, 55/63 lignes, 39/46 critiques.
  Suite : 227 tests verts (avec et sans fixtures), clippy/fmt propres.
- **2026-12-17 (round-6, R-02/R-03 REA)** : clay = isosurface trilinéaire exacte
  (masque 8 coins restreint aux cellules intérieures, cubique Catmull-Rom +
  extremum + 10 bissections, normale −gradient analytique, rayon SPHR/CYLI corrigé
  en `0.25+0.24990001·cell`) — tests entrée opaque / blob de coin / paire / rayon.
  Atmosphère = intégrateur exact du rapport 14 (16 segments × optic 8 pas,
  coefficients CPU `10^{1.5d}`, défauts du ctor `FUN_140082560`, disque atténué par
  `out_scatter`) + sliders app et flags CLI `--atm-*` — tests coefficients par
  défaut, ciel fini/soleil/horizon, densité nulle. `R-02` et `R-03` promus.
  **Score : 249,5/263 ≈ 94,9 %**, 57/63 lignes, 41/46 critiques. Restent à 0,5 :
  W-01, W-10, PA-02, R-08, X-03, F-05 (17 pts de poids structurellement non
  fermables en clean-room — plafond honnête ≈ 96,8 % si W-01+W-10 promus).
  Suite : 233 tests verts (avec et sans fixtures), clippy/fmt propres.
- **2026-12-17 (round-7, W-01 REA)** : copie/collage réécrits fidèlement au
  rapport 15 (`FUN_14005cb80`/`FUN_14005f500`/`FUN_140076480`) : ancre = dernier
  élément, payload = enfants sélectionnés du groupe ancêtre en ordre du groupe,
  `ctx` = fold gauche sur toute la sélection, prémultiplication de **toutes** les
  frames à la copie (garde identité), collage = rebase `inverse(ctxBefore)` +
  prepend dans le groupe destination du dernier pré-sélectionné, échec sans
  groupe (clipboard intact), hauteur/cap du pré-filtre. Tests : capture par ancre
  dernière, échec racine, rebase inter-groupes aux valeurs exactes (−69/−68),
  double collage verbatim. `W-01` promu (D-08 révisée : politique deep/ref modèles).
  **Score : 252,0/263 ≈ 95,8 %**, 58/63 lignes, 42/46 critiques. Restent à 0,5 :
  W-10, PA-02, R-08, X-03, F-05 — plafond dur ≈ 96,8 % confirmé par le calcul
  (leur promotion conjointe + W-10 donnerait 254,5/263).
- **2026-12-17 (round-7, W-10 + arbitrage plafond)** : placement des drops au
  point sol du pointeur hover (même frame, `ground_point` testé) + insertion scène
  testée via `onewpatt`/`load_pattern_file_from` ; glue event egui seule non testée
  (même standard que les lignes UI extraites promues avant). `W-10` promu.
  **Arbitrage utilisateur (2026-12-17) : score strict conservé** — PA-02, R-08,
  X-03, F-05 restent dans le score à 0,5 malgré leur plafond structurel clean-room.
  **Score final de cette passe : 254,5/263 ≈ 96,8 %**, 59/63 lignes à 1,0,
  43/46 critiques. Le seuil ≥97 % toutes critiques à 1,0 est **mathématiquement
  inatteignable** sous les contraintes clean-room/licence données (PA-02 egui,
  R-08 DLL absente, X-03 goldens non committables, F-05 octets [U]) ; ce plafond
  est assumé et documenté plutôt que contourné par reclassification.
