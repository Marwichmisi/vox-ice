# Architecture Vox Ice

## Principe directeur

`vox-core` est **headless** : toute mutation passe par une `Command`
sérialisable appliquée à un `Document`, journalisée avec son before-image
(undo/redo symétriques, rejeu vérifiable `replay(∅, journal) = document`).
L’UI, la CLI, les importateurs — et le futur serveur MCP — émettent les
mêmes commandes. Aucun mutateur hors journal.

## Crates

```
vox-app ──► vox-ui ──► vox-render (snapshot du document)
   │           │
   ├─► vox-formats ──► vox-core ◄── vox-ice
   └─► vox-cli ──────► (même core, sans fenêtre)
```

- **vox-core** (`crates/vox-core`) : `Model` dense borné 256³, `Palette`
  256 entrées (0 = vide), `Material` (DICT préservé verbatim), `Document`
  (modèles + palette + matériaux + chunks bruts préservés + notes +
  révision monotone), `Command`/`Journal`.
- **vox-formats** : parseurs bornés validant-avant-allocation ; rejet
  atomique ; inconnu = préservé + warning, jamais perdu en silence.
- **vox-ice** : conteneur v1 en-tête 48 o + sections CRC-32 (`PAL1/MDL1/MAT1/RAW1/IMP1/NOTE/META`).
- **vox-render** (Phase 5) : wgpu ; consomme un snapshot, ne mute rien.
- **vox-ui** (Phase 6) : egui ; traduit les gestes en `Command`.
- **vox-app** : composition eframe (Phase 6). **vox-cli** : headless dès maintenant.

## Invariants (partagés avec la future surface MCP)

1. Commande versionnée, voie unique de mutation.
2. Journal + undo groupé ; commande sans effet ⇒ pas de groupe.
3. Atomicité : validation complète avant application.
4. Révision monotone + écritures à révision attendue (base du refus atomique en cas d’édition concurrente).
5. Déterminisme : hasard uniquement via graine explicite.
6. Bornes dures chiffrées refusées avant mutation, messages actionnables.

## Qualité

Fichiers ≤ ~400 lignes, fonctions ≤ ~50 lignes (règle de revue) ;
`cargo clippy -- -D warnings`, `cargo fmt`, tests unitaires + intégration
sur fixtures réelles, benchmarks criterion sur les chemins critiques
(Phase 5). Rustdoc sur toute API publique.
