# Composants texte (IO panel)

La référence exporte/importe les composants d’un projet en fichiers
texte (depuis 0.99.5 : palette, matériaux, rendu, caméra, notes).
L’extension et la sérialisation exactes ne sont pas documentées
publiquement ; Vox Ice définit le format suivant, implémenté dans
`vox-formats::textcomp` :

- Une ligne par paire `clé = valeur`, commentaires `#` en tête de ligne.
- Les valeurs sont le reste de la ligne (trim), comme les DICT `.vox`.

| Kind | Clés | Cible à l’import |
|---|---|---|
| `mtl` | `mat.<id>.<prop>` | propriétés des matériaux 1..256 |
| `render` | `<clé DICT rOBJ>` | dicts des chunks `rOBJ` (par `_type`) |
| `camera` | `<clé DICT rCAM>` | dicts des chunks `rCAM` (par slot) |
| `note` | `note.<0..31>` | notes de palette |
| `arg` | `arg.<nom>` | arguments XS du document (`Document.xs_args`, section `.ice` `ARG1`) |

CLI :

```bash
vox-cli export-component model.vox mtl materials.txt
vox-cli import-component model.vox render dist/render.txt out.ice
```

Écart documenté : les noms de fichiers/extensions d’origine sont
inconnus ; Vox Ice choisit `*.txt` libre côté utilisateur (le kind est
un argument explicite, pas une extension).
