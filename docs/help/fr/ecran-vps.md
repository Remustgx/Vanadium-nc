<!-- mots: vps gabarit assistant palpage probing toolpaths poche surfacage contour rainure percage gravure dxf svg import attaches -->
# Écran VPS

Programmer sans écrire de G-code. Deux onglets : **a) PROBING** (palper la pièce) et **b) TOOLPATHS** (parcours d'usinage).

## a) PROBING

Cycles en 2 passes (rapide, puis lente) qui écrivent le zéro pièce dans le **repère à écrire** (G54 à G59) :

- **SURFACE Z** : Z0 sur le dessus (moins l'épaisseur de plaque).
- **ARÊTE SIMPLE** X+ X− Y+ Y− : le zéro d'un seul axe.
- **COIN EXTÉRIEUR** : X, Y et Z d'un coup.
- **CENTRES** : **BORE** (alésage), **BOSS** (bossage), X et Y au centre.

1. Vérifie le témoin : touche le palpeur à la main, il doit passer à **Palpeur DÉCLENCHÉ**, puis revenir à **Palpeur libre**.
2. Règle les paramètres (bille, plaque, distance max, dégagements) et place le palpeur comme l'indique le texte.
3. **RUN PROBE CYCLE** : seulement machine au repos, sans programme en cours. Le cycle part **sans autre question**.

## b) TOOLPATHS

1. Choisis un gabarit : FACING, RECT POCKET, CIRC POCKET, RECT CONTOUR, CIRC CONTOUR, SLOT, DRILL GRID, BOLT CIRCLE, ENGRAVE ou IMPORT DXF/SVG.
2. Remplis les cotes, puis les **PARAMÈTRES COMMUNS** : outil (table [TOOL](ecran-tool.md)), vitesse, avances, profondeur, passe en Z, Z sécuritaire, repère. Toucher le nom d'un paramètre commun montre ce qu'il veut dire.
3. Regarde **SCHÉMA** et **APERÇU**, et lis les avertissements.
4. Envoie le parcours :
  - **ADD TO PROGRAM** : le placer dans le programme d'EDIT (flèches ou clic, ENTRÉE pour accepter).
  - **TO MDI** : remplace le programme MDI ; CYCLE START le lance.
  - **TO LIST PROG** : nouveau fichier dans [LIST PROG](ecran-listprog.md) ; un fichier existant n'est pas écrasé.

Aucun de ces trois boutons ne fait bouger la machine.

## IMPORT DXF/SVG

**OPEN FILE…**, puis vérifie les unités et la taille. Chaque contour a un rôle : OUTSIDE, INSIDE, POCKET, ON LINE ou IGNORE. Un contour ouvert accepte seulement ON LINE ou IGNORE. Les **attaches** retiennent la pièce découpée.

## Pièges

- **Z0 = dessus de la pièce** pour tous les parcours.
- Si le homing est activé sur la carte, le programme commence et finit en haut de la machine (G53) : fais ZERO RET d'abord. Sans homing, il reste au Z sécuritaire : attention aux brides.
- Pendant un programme, la page est bloquée.

Voir aussi : [plasma](type-plasma.md), [tour](type-tour.md), [Sécurité](securite.md), [G38](g38.md), [OFFSET](ecran-offset.md), [EDIT](ecran-edit.md).
