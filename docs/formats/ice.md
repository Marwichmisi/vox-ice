# Format `.ice` — spécification v1

Plateforme : little-endian partout. Tous les entiers sont non signés sauf mention contraire.

## En-tête (48 octets)

| Offset | Champ | Valeur v1 |
|---:|---|---|
| 0 | magic | `ICE\0` (4 o) |
| 4 | header_len u32 | 48 |
| 8 | format_version u32 | 1 |
| 12 | section_count u32 | nombre de sections suivant l’en-tête |
| 16..48 | réservé | zéros en v1 (doit être lu sans exigence) |

## Sections

Chaque section : `id[4] ASCII` · `payload_len u64` · `crc32 u32` (IEEE du payload) · payload.
Le lecteur **doit** vérifier le CRC de chaque section avant interprétation, borner chaque
longueur à la taille restante du fichier, et rejeter les sections connues dupliquées.

| Id | Contenu |
|---|---|
| `PAL1` | 1024 octets : 256 × {R,G,B,A}, ordre interne Vox Ice (index 0 = vide/transparent) |
| `MDL1` | u32 nb_modèles, puis par modèle : 3×u32 (sx,sy,sz ∈ 1..=256), u32 nb_voxels, nb×{u8 x,u8 y,u8 z,u8 index} (index ≠ 0) |
| `MAT1` | u32 nb_matériaux (256 attendu), puis par matériau : u32 len_rec, u16 id, DICT (même format que `.vox` : i32 compte puis couples len+octets, sans `\0`) |
| `RAW1` | u32 nb_chunks, puis par chunk : id[4], u32 len_contenu, contenu, u32 len_enfants, enfants — chunks `.vox` préservés non modélisés (`nTRN`…) |
| `IMP1` | optionnel, 256 octets : payload `IMAP` `.vox` préservé verbatim |
| `NOTE` | u32 nb_notes, puis par note u32 len + octets UTF-8 |
| `META` | u64 revision du document |
| `ARG1` | optionnel (omis si vide) : DICT XS args (même encodage que `MAT1`) |

Sections **inconnues** : le lecteur les préserve (id + payload) et les réémet à l’écriture
(convention : préfixe `X` pour les extensions futures ; toute section inconnue est conservée
en v1, avec warning remonté à l’appelant). Aucune perte silencieuse n’est acceptable.

## Invariants vérifiés à la lecture

- `format_version` ∈ 1..=1 en v1 (versions futures : migration explicite, jamais de lecture « best effort »).
- Dimensions modèles ≤ 256/axe ; nb_voxels ≤ produit des dimensions ; coordonnées < dimensions.
- CRC de **chaque** section correct ; longueurs bornées par la taille réelle du fichier.
- Refus atomique : un fichier invalide ne produit aucun document partiel.

## Versioning

`format_version` incrémente à chaque rupture de compatibilité ; les ajouts compatibles
préfèrent de nouvelles sections (préfixe `X`) plutôt qu’une réutilisation d’existantes.
