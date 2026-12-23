<!-- mots: vps gabarit cotes facing rect circ pocket contour slot drill grid bolt circle engrave import pas lateral stepover helix plunge peck attaches climb conventional passe profondeur reference -->
# VPS : les 10 gabarits, cote par cote

Un **gabarit** écrit le programme à ta place : tu remplis les cotes à gauche, le dessin montre le résultat à droite. Les boutons et les étapes sont dans [VPS](ecran-vps.md).

## Quel gabarit choisir

| Je veux… | Gabarit |
|---|---|
| Rendre le dessus plat | [FACING](vps-parcours.md#facing) |
| Creuser un rectangle | [RECT POCKET](vps-parcours.md#rect-pocket) |
| Creuser un rond | [CIRC POCKET](vps-parcours.md#circ-pocket) |
| Suivre le tour d'un rectangle | [RECT CONTOUR](vps-parcours.md#rect-contour) |
| Suivre le tour d'un cercle | [CIRC CONTOUR](vps-parcours.md#circ-contour) |
| Faire une rainure droite | [SLOT](vps-parcours.md#slot) |
| Percer des trous en rangées | [DRILL GRID](vps-parcours.md#drill-grid) |
| Percer des trous en cercle | [BOLT CIRCLE](vps-parcours.md#bolt-circle) |
| Écrire un texte, un numéro | [ENGRAVE](vps-parcours.md#engrave) |
| Usiner mon propre dessin | [IMPORT DXF/SVG](vps-parcours.md#import-dxfsvg) |

## Trois cotes qui reviennent souvent

![Référence X Y, pas latéral et rayon de coin](../img/fr-cotes.png)

1. **Référence X Y** : quel point de la forme tombe sur X et Y. Neuf choix : les coins, les milieux, le centre. Zéro au coin de la pièce : prends le coin. Zéro au centre : prends le centre.
2. **Pas latéral** : de combien l'outil se décale à chaque passage, en % de son diamètre. Petit = plus long et plus doux. Grand = plus rapide et plus dur pour l'outil. De 10 à 95 % ; 85 % au plus pour les poches et SPIRAL ; 50 % au plus pour POCKET d'un dessin importé.
3. **Rayon de coin** : l'arrondi des coins, 0 = coin vif. Une fraise ronde ne fait jamais un coin intérieur plus petit que son propre rayon.

## FACING

![Surfaçage](../img/fr-vps-facing.png)

Enlève une couche sur tout le dessus. L'outil dépasse un peu les bords : dégage les brides.

- **Longueur (X)**, **Largeur (Y)** : la surface à couvrir.
- **Parcours** : **ZIGZAG X** ou **ZIGZAG Y** (aller-retour, le plus rapide), **ONE WAY** (coupe toujours vers X+, revient en l'air), **SPIRAL** (de l'extérieur vers le centre, toujours dans le même sens de coupe).

## RECT POCKET

![Poche rectangulaire](../img/fr-vps-rectpocket.png)

Vide un rectangle, du centre vers les parois.

- **Longueur (X)**, **Largeur (Y)** : la taille finie de la poche. Le diamètre d'outil est déjà compté.
- **Rayon de coin** et **Pas latéral** : voir plus haut.
- ⚠ L'outil **plonge tout droit au centre** : il faut une fraise qui coupe au centre.

## CIRC POCKET

![Poche circulaire](../img/fr-vps-circpocket.png)

Vide un cercle, du centre vers la paroi.

- **X du centre**, **Y du centre**, **Diamètre** : la taille finie.
- **Entrée** : **HELIX** descend en tournant, plus doux ; **PLUNGE** descend tout droit et demande une fraise qui coupe au centre.

## RECT CONTOUR

![Contour rectangle](../img/fr-vps-rectcontour.png)

Suit le bord d'un rectangle, sans vider l'intérieur.

![Le côté de l'outil, et l'entrée en arc](../img/fr-cotes-outil.png)

- **Outil** : **OUTSIDE** = la cote est la pièce qui reste. **INSIDE** = la cote est l'ouverture. **ON LINE** = le centre de l'outil suit la ligne.
- **Entrée / sortie (arc)** : **ON** entre et sort en courbe, sans marque sur la pièce. **OFF** plonge sur le contour. Absent en ON LINE.
- **Rayon de l'arc** : 0 = le rayon de l'outil. Il est réduit tout seul s'il manque de place.

⚠ Pas d'attaches ici : si tu coupes toute l'épaisseur, la pièce se libère à la fin. Laisse un fond mince, colle la pièce, ou passe par IMPORT DXF/SVG, qui a des attaches.

## CIRC CONTOUR

![Contour cercle](../img/fr-vps-circcontour.png)

Comme RECT CONTOUR, autour d'un cercle : **X du centre**, **Y du centre**, **Diamètre**, puis le même choix **Outil** et la même entrée en arc. La même précaution vaut pour la pièce qui se libère.

## SLOT

![Rainure](../img/fr-vps-slot.png)

Une rainure droite du point A au point B.

- **Point A** et **Point B** : le centre de l'outil au début et à la fin. La rainure dépasse chaque point d'un rayon d'outil.
- **Largeur** : toujours le diamètre de l'outil. Plus large ? Prends RECT POCKET.
- L'outil coupe sur toute sa largeur : baisse l'avance ou la passe en Z.

## DRILL GRID

![Perçage en grille](../img/fr-vps-drillgrid.png)

Des trous en rangées et en colonnes.

- **Référence X Y** : ici, un point de la grille des **centres** de trous.
- **Trous en X**, **Trous en Y** : combien. **Pas en X**, **Pas en Y** : la distance de centre à centre.

![Percer d'un coup, par coups, ou en tournant](../img/fr-vps-trous.png)

- **Perçage** **SIMPLE** : un seul coup, trous peu profonds.
- **PECK** : remonte vider les copeaux entre deux coups. La hauteur d'un coup est **Débourrage (par coup)**.
- **HELIX** : une fraise tourne pour faire un trou **plus grand qu'elle**. Donne **Ø du trou** et **Profondeur par tour**.
- **Passe de finition** (HELIX) : **ON** laisse la **Surépaisseur (rayon)**, puis l'enlève en un tour au fond, à l'**Avance de finition**.

## BOLT CIRCLE

![Cercle de trous](../img/fr-vps-boltcircle.png)

Des trous répartis également sur un cercle, comme pour une bride.

- **Diamètre du cercle** : celui qui passe par les **centres** des trous, pas celui des trous.
- **Nombre de trous** et **Angle du 1er trou** : 0° = à droite (X+), 90° = en haut (Y+). Les autres suivent dans le sens antihoraire.
- **Perçage** : comme DRILL GRID.

## ENGRAVE

![Gravure](../img/fr-vps-engrave.png)

Un texte en lettres à un seul trait.

- **Graver** : **TEXT**, ou **SERIAL NO.** (un numéro qui avance à chaque gravure).
- **Nombre de chiffres**, **Prochain numéro** : pour SERIAL NO.
- **Hauteur des lettres** et **Angle** : le texte tourne autour du point X Y.
- ⚠ **Profondeur totale** : la gravure se fait en **une seule passe**. Mets une petite valeur, par exemple 0.2 mm.
- Sans accents ni parenthèses. Détails : [G47](g47.md).

## IMPORT DXF/SVG

![Import d'un dessin](../img/fr-vps-import.png)

### 1. Ouvrir et vérifier la taille

**OPEN FILE…**, puis regarde **Taille**. Si elle est fausse, change **Unités du dessin**. Un texte de DXF est ignoré : convertis-le en contours dans ton logiciel de dessin.

### 2. Donner un rôle à chaque contour

VANADIUM propose les rôles ; la couleur du dessin les montre. Sous **CONTOURS**, **+** ouvre un groupe. **Tout le groupe :** change tout d'un coup, ou change un seul contour par son numéro.

| Rôle | Ce que fait l'outil |
|---|---|
| OUTSIDE | passe à l'extérieur : la pièce reste |
| INSIDE | passe à l'intérieur : un trou découpé |
| POCKET | vide tout l'intérieur, sauf les îlots |
| ON LINE | suit la ligne, à sa propre **Profondeur ON LINE** |
| IGNORE | rien |

Un contour **ouvert** accepte seulement ON LINE ou IGNORE. L'ordre est automatique : l'intérieur d'abord, le tour de la pièce à la fin.

### 3. Régler les attaches

![Les attaches, vues de côté](../img/fr-attaches.png)

Les **attaches** sont de petits ponts qui retiennent la pièce. Tu les coupes à la main après.

- **Attaches par défaut (OUTSIDE)** : combien par contour extérieur. Chaque contour a aussi son propre nombre.
- **Largeur d'attache** : la longueur du pont. **Hauteur d'attache** : l'épaisseur qui reste au fond, plus petite que la profondeur.
- **Forme d'attache** : **TRAPEZOID** monte en pente, plus doux ; **RECT** monte tout droit.

### 4. Choisir la descente

**PASSES** : des tours à plat, une passe en Z à la fois. **HELIX** : descend sans arrêt le long du contour, puis finit par un tour à plat. En HELIX, il n'y a pas d'arc d'entrée.

## Paramètres communs

![Les réglages qui se voient en image](../img/fr-vps-params.png)

Touche le nom d'un paramètre dans VPS pour voir ces images avec **tes** valeurs. Ils sont **partagés** : la profondeur mise pour une poche reste quand tu passes à la gravure.

| Paramètre | Ce qu'il fait |
|---|---|
| **Outil (table TOOL)** | donne le diamètre ; il se change dans [TOOL](ecran-tool.md) |
| **Vitesse de broche** | tours par minute, selon la fraise et la matière |
| 1. **Avance** | vitesse en X Y pendant la coupe |
| 2. **Avance de plongée** | vitesse en Z dans la matière, plus lente. **Avance de perçage** pour un foret |
| 3. **Profondeur totale** | le fond, mesuré depuis Z0. Tape une valeur positive |
| 4. **Passe en Z** | l'épaisseur enlevée à chaque tour. Commence petit : la moitié du diamètre ou moins |
| 5. **Z sécuritaire** | la hauteur des déplacements rapides : plus haut que les brides |
| 6. **Sens d'usinage** | **CLIMB** : meilleur fini, machine rigide. **CONVENTIONAL** : machine avec du jeu |
| **Repère pièce** | G54 à G59 : le zéro utilisé. Le même que dans [OFFSET](ecran-offset.md) |
| **Unités du programme** | MM ou INCH ; les cotes sont converties |

Certains disparaissent quand ils ne servent pas : pas de passe en Z pour ENGRAVE, pas de sens d'usinage pour SLOT.

En [plasma](type-plasma.md), il reste RECT CONTOUR, CIRC CONTOUR et IMPORT DXF/SVG ; l'avance et les hauteurs viennent de la charte TOOL.

## Un message s'affiche

| Message | Quoi faire |
|---|---|
| outil trop gros | prends une fraise plus petite que la poche ou l'ouverture |
| entrée en plongée au centre | vérifie que ta fraise coupe au centre |
| les coins auront le rayon de l'outil | normal ; pour un coin plus serré, prends une fraise plus petite |
| rainure pleine largeur | baisse l'avance ou la passe en Z |
| hélice à plus de 3° | baisse **Profondeur par tour** à la valeur conseillée |
| attache impossible (trop près des coins) | mets moins d'attaches, ou des plus étroites |
| le fichier ne dit pas ses unités | vérifie **Taille**, change **Unités du dessin** |
| pas de homing | le programme reste au Z sécuritaire : attention aux brides |

En **rouge**, aucun parcours n'est créé. En **jaune**, il est créé : lis, puis décide.

Voir aussi : [VPS](ecran-vps.md), [TOOL](ecran-tool.md), [OFFSET](ecran-offset.md), [Ta première pièce](demarrage.md).
