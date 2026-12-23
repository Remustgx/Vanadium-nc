<!-- mots: vps gabarit assistant palpage probing toolpaths poche surfacage contour rainure percage gravure dxf svg import attaches -->
# Écran VPS

Programmer sans écrire de G-code. Deux onglets : **a) PROBING** (palper la pièce) et **b) TOOLPATHS** (parcours d'usinage).

## a) PROBING

![Les cinq palpages, et ce que chacun donne](../img/fr-palpage.png)

![L'onglet PROBING](../img/fr-probe.png)

1. **SURFACE Z** : Z0 sur le dessus (moins l'épaisseur de plaque).
2. **ARÊTE SIMPLE** X+ X− Y+ Y− : le zéro d'un seul axe.
3. **COIN EXTÉRIEUR** : X, Y et Z d'un coup.
4. **CENTRES** : **BORE** (alésage), **BOSS** (bossage), X et Y au centre.
5. Le **témoin** du palpeur.
6. Le **repère à écrire** : G54 à G59.
7. Les **paramètres** : bille, plaque, distance max, dégagements.

Chaque palpage touche deux fois : vite, puis lentement.

### Palper, pas à pas

1. Vérifie le témoin : touche le palpeur à la main, il doit passer à **Palpeur DÉCLENCHÉ**, puis revenir à **Palpeur libre**.
2. Règle les paramètres (bille, plaque, distance max, dégagements) et place le palpeur comme l'indique le texte.
3. **RUN PROBE CYCLE** : seulement machine au repos, sans programme en cours. Le cycle part **sans autre question**.

## b) TOOLPATHS

![L'onglet TOOLPATHS](../img/fr-vps.png)

1. Choisis un **gabarit** : FACING, RECT POCKET, CIRC POCKET, RECT CONTOUR, CIRC CONTOUR, SLOT, DRILL GRID, BOLT CIRCLE, ENGRAVE ou IMPORT DXF/SVG.
2. Remplis les **cotes**, puis les **PARAMÈTRES COMMUNS** : outil (table [TOOL](ecran-tool.md)), vitesse, avances, profondeur, passe en Z, Z sécuritaire, repère. Toucher le nom d'un paramètre commun montre ce qu'il veut dire.
3. **SCHÉMA** montre ce que veut dire chaque cote, **APERÇU** le vrai trajet.
4. Regarde le **dessin** et lis les avertissements en jaune.
5. **ADD TO PROGRAM** : le placer dans le programme d'EDIT (flèches ou clic, ENTRÉE pour accepter).
6. **TO MDI** : remplace le programme MDI ; CYCLE START le lance.
7. **TO LIST PROG** : nouveau fichier dans [LIST PROG](ecran-listprog.md) ; un fichier existant n'est pas écrasé.

Aucun de ces trois boutons ne fait bouger la machine.

## IMPORT DXF/SVG

**OPEN FILE…**, puis vérifie les unités et la taille. Chaque contour a un rôle : OUTSIDE, INSIDE, POCKET, ON LINE ou IGNORE. Un contour ouvert accepte seulement ON LINE ou IGNORE. Les **attaches** retiennent la pièce découpée.

## Pièges

- **Z0 = dessus de la pièce** pour tous les parcours.
- Si le homing est activé sur la carte, le programme commence et finit en haut de la machine (G53) : fais ZERO RET d'abord. Sans homing, il reste au Z sécuritaire : attention aux brides.
- Pendant un programme, la page est bloquée.

Voir aussi : [plasma](type-plasma.md), [tour](type-tour.md), [Sécurité](securite.md), [G38](g38.md), [OFFSET](ecran-offset.md), [EDIT](ecran-edit.md).
