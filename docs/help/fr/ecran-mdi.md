<!-- mots: mdi manuel ligne commande saisie -->
# Écran MDI

Quelques lignes tapées à la main, lancées par **CYCLE START**.

- Écris une ou plusieurs lignes, puis CYCLE START. **CLEAR** efface.
- **HISTORIQUE** : les lignes déjà envoyées, à reprendre d'un toucher.
- **COMMANDES GRBL** : boutons $$, $#, $G, $I, $C, et G28 qui **bouge la machine**. Voir [Commandes $](commandes.md).
- Le bouton **COPIER EN MDI** d'une fiche d'aide met son exemple ici : essaie-le d'abord en simulation ou en DRY RUN.

## Exemple

```gcode
G21 G90 G54
G0 Z10
G0 X0 Y0
```

Voir aussi : [G0](g00.md), [JOG](ecran-jog.md).
