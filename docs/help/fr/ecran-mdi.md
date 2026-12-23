<!-- mots: mdi manuel ligne commande saisie -->
# Écran MDI

Quelques lignes tapées à la main, pour un petit travail.

![L'écran MDI](../img/fr-mdi.png)

1. **Écris** une ou plusieurs lignes.
2. **CYCLE START** les lance, **CLEAR** efface.
3. Le **clavier**, si tu travailles au toucher.
4. Les **commandes GRBL**. ⚠ **G28 RETURN** fait **bouger la machine** tout de suite. Voir [Commandes $](commandes.md).
5. L'**historique** : touche un ancien programme pour le reprendre.
6. Les **réponses** de la carte.

⚠ **Pas de DRY RUN ici** : les lignes partent pour de vrai. Le bouton **COPIER EN MDI** d'une fiche d'aide met son exemple ici : essaie-le d'abord avec une SIMULATION, ou outil levé et zéro pièce pris bien plus haut.

## Exemple

Monter, puis aller au zéro pièce :

```gcode
G21 G90 G54
G0 Z10
G0 X0 Y0
```

Voir aussi : [G0](g00.md), [JOG](ecran-jog.md).
