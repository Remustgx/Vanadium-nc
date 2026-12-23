<!-- mots: vps gabarit assistant palpage probing toolpaths poche surfacage contour rainure percage gravure dxf svg import attaches plan work simulation collision porte-outil er -->
# Écran VPS

Programmer sans écrire de G-code. Trois onglets : **a) PROBING** (palper la pièce), **b) TOOLPATHS** (un usinage à la fois) et **c) WORK PLAN** (toute la pièce, avec plusieurs outils).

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

### Où placer le palpeur

| Palpage | Départ |
|---|---|
| SURFACE Z | au-dessus de la surface |
| ARÊTE SIMPLE | à côté de la paroi, plus bas que le dessus. **X+** = le palpeur avance vers X+ |
| COIN EXTÉRIEUR | au-dessus de la pièce, près du coin choisi |
| BORE | dans le trou, à peu près au centre, plus bas que le dessus |
| BOSS | au-dessus du centre, à la hauteur **Dégagement Z** |

Le coin se choisit vu du dessus : **FRONT LEFT** = devant à gauche, **BACK RIGHT** = derrière à droite.

### Chaque paramètre

![Les distances du palpage, vues de côté](../img/fr-palpage-cotes.png)

| Paramètre | Ce qu'il fait |
|---|---|
| **Repère à écrire** | où le zéro trouvé est enregistré, G54 à G59 |
| **Diamètre de bille** | la moitié est retirée de la mesure en X et Y. Mesure-le bien : une erreur ici fausse le zéro |
| **Épaisseur de plaque (Z)** | la plaque posée sur la pièce. 0 si le palpeur touche la pièce |
| 1. **Distance max de palpage** | rien touché après cette distance : la carte s'arrête en alarme. Départ plus près que ça |
| **Avance rapide / lente** | la première touche cherche, la deuxième mesure. La lente fait la précision |
| 2. **Recul entre 2 touches** | de combien il s'éloigne avant de retoucher |
| 3. **Dégagement Z** | la hauteur au-dessus de la pièce pour passer d'un côté à l'autre |
| 4. **Profondeur des côtés** | de combien il descend sous le dessus pour toucher une paroi (COIN, BOSS) |
| 5. **Dégagement XY** | de combien il s'écarte de la pièce avant de descendre (COIN, BOSS) |
| **Diamètre approx. (centres)** | la taille du trou ou du bossage, à peu près (BORE, BOSS) |

### Palper, pas à pas

1. Vérifie le témoin : touche le palpeur à la main, il doit passer à **Palpeur DÉCLENCHÉ**, puis revenir à **Palpeur libre**.
2. Règle les paramètres et place le palpeur comme dans le tableau.
3. **RUN PROBE CYCLE** : seulement machine au repos, sans programme en cours. Le cycle part **sans autre question**.

## b) TOOLPATHS

![L'onglet TOOLPATHS](../img/fr-vps.png)

1. Choisis un **gabarit** : FACING, RECT POCKET, CIRC POCKET, RECT CONTOUR, CIRC CONTOUR, RECT BOSS, CIRC BOSS, SLOT, CHAMFER, DRILL GRID, BOLT CIRCLE, HOLE LIST, ENGRAVE ou IMPORT DXF/SVG.
2. Remplis les **cotes**, puis les **PARAMÈTRES COMMUNS** : outil (table [TOOL](ecran-tool.md)), vitesse, avances, profondeur, passe en Z, Z sécuritaire, repère. Toucher le nom d'un paramètre commun montre ce qu'il veut dire.
3. **SCHÉMA** montre ce que veut dire chaque cote, **APERÇU** le vrai trajet.
4. Regarde le **dessin** et lis les avertissements en jaune.
5. **ADD TO PLAN** : l'ajouter au [plan d'usinage](vps-plan.md), pour une pièce à plusieurs opérations.
6. **ADD TO PROGRAM** : le placer dans le programme d'EDIT (flèches ou clic, ENTRÉE pour accepter).
7. **TO MDI** : remplace le programme MDI ; CYCLE START le lance.
8. **TO LIST PROG** : nouveau fichier dans [LIST PROG](ecran-listprog.md) ; un fichier existant n'est pas écrasé.

Aucun de ces quatre boutons ne fait bouger la machine.

Chaque gabarit, chaque cote et chaque paramètre, en images : [VPS : les 14 gabarits](vps-parcours.md).

## c) WORK PLAN

![L'onglet WORK PLAN](../img/fr-vps-plan.png)

Les opérations d'une pièce, dans l'ordre, avec leurs outils : la pièce se dessine à droite et **un seul programme** en sort. Chaque bouton est expliqué dans [WORK PLAN](vps-plan.md).

![PLAY : l'outil translucide dans son porte-outil ER](../img/fr-vps-plan-sim.png)

**PLAY** montre l'outil enlever la matière. Avec les longueurs de l'outil dans [TOOL](ecran-tool.md), la simulation avertit aussi quand le **porte-outil** touche la pièce : [collisions](vps-plan.md#les-collisions-du-porte-outil).

## Pièges

- **Z0 = dessus de la pièce** pour tous les parcours.
- Si le homing est activé sur la carte, le programme commence et finit en haut de la machine (G53) : fais ZERO RET d'abord. Sans homing, il reste au Z sécuritaire : attention aux brides.
- Pendant un programme, la page est bloquée.

Voir aussi : [plasma](type-plasma.md), [tour](type-tour.md), [Sécurité](securite.md), [G38](g38.md), [OFFSET](ecran-offset.md), [EDIT](ecran-edit.md).
