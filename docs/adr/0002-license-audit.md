# ADR-0002 — Audit de licences des dépendances (release MIT)

Statut : acceptée (2026-12-16). Générée depuis `Cargo.lock` par
`packaging/gen_third_party.py` (478 crates externes au premier passage).

## Politique

Compatible MIT : au moins une branche permissive dans l’expression
SPDX (`MIT`, `Apache-2.0`, BSD…, ISC, Zlib, 0BSD, Unlicense).
Les crates sans branche permissive bloquent la release.

## Cas particuliers relevés

| Crate | Licence déclarée | Décision |
|---|---|---|
| `r-efi` 7.2.0 | `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | Utilisé sous branche MIT (choix licence à l’usage) |
| `self_cell` 1.3.0 | `Apache-2.0 OR GPL-2.0-only` | Utilisé sous branche Apache-2.0 |
| `image` 0.25.x | `MIT OR Apache-2.0` | Compatible (vérifié dans son Cargo.toml registry en Phase 3) |
| crates du workspace `vox-*` | MIT (LICENSE du repo) | Exclues du tableau tiers |

Aucun crate sans branche permissive détecté au 2026-12-16.
Re-générer avant chaque release ; tout nouvel échec doit être
tranché par un ADR explicite avant merge.
