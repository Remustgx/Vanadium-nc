<!-- mots: jog manivelle deplacer homing zero ret unlock pas continu go to -->
# Écran JOG

Déplacer la machine à la main.

## Positions

**OPERATOR** (remise à zéro libre, pour mesurer), **WORK** (repère pièce actif, ex. G54), **MACHINE** (depuis le homing). ZERO / SET sur la colonne OPERATOR.

## Boutons

- **ZERO RET $H** : homing, prise d'origine machine. À faire après chaque mise sous tension.
- **UNLOCK $X** : sortir d'une alarme sans homing (la position peut être fausse).
- **NEXT TOOL** : changement d'outil vers l'outil suivant.
- **GO TO** : coins de la machine (BACK LEFT…), Z monte d'abord, 2 mm des limites. Demande le homing.

## Jog

- **Pas** 0.001 / 0.01 / 0.1 / 1 / 10 mm ; **CONTINUOUS** : bouge tant que le bouton est tenu.
- Clavier : flèches X Y, Page Up / Page Down pour Z. Sur un [tour](type-tour.md) : gauche-droite pour Z, haut-bas pour X.
- **MANIVELLE** : choisir l'axe, tourner la roue ; le petit pas est exact clic par clic.

## Pendant un FEED HOLD

Une fois la machine arrêtée, le jog est permis : VANADIUM retient le point d'arrêt. Si la broche ou l'arrosage doit repartir, il demande d'abord une confirmation, puis il faut refaire le jog. CYCLE START revient au point et reprend.

Voir aussi : [Sécurité](securite.md), [Commandes $](commandes.md), [OFFSET](ecran-offset.md), [alarmes](alarmes.md).
