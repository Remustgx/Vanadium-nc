<!-- mots: offset zero piece G54 G55 G56 G57 G58 G59 repere origine G92 G28 G30 -->
# Écran OFFSET

Les **zéros pièce** G54 à G59 : où est X0 Y0 Z0 de chaque pièce.

- **Zéro ici sur** X / Y / Z / XYZ / TOUS : la position actuelle devient 0 dans le repère choisi (G10 L20).
- **SET G… HERE** : tout le repère à la position actuelle. **Activer ce repère** : le programme suivant l'utilise par défaut.
- **READ ($#)** relit les valeurs de la carte ; **WRITE** écrit une valeur tapée.
- **G28 / G30** : positions de retour enregistrées (SET = position actuelle, G28.1 / G30.1).
- **CLEAR G92** : enlève un décalage G92 temporaire.

## Pièges

- Un zéro pris **sans homing** est perdu si la machine perd sa position.
- Le Z0 dépend de l'outil : avec une table [TOOL](ecran-tool.md), prends le Z0 avec l'outil de référence.

Voir aussi : [JOG](ecran-jog.md).
