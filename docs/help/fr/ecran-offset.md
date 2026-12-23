<!-- mots: offset zero piece G54 G55 G56 G57 G58 G59 repere origine G92 G28 G30 papier rayon toucher origine work -->
# Écran OFFSET

Dire à la machine **où est la pièce**.

![Machine et pièce ont chacune leur zéro](../img/fr-zeros.png)

## Faire le zéro pièce

Le plus courant : le coin **avant gauche**, sur le **dessus**. Le palpeur le fait tout seul dans [VPS](ecran-vps.md#a-probing). À la main :

![Toucher à gauche, à l'avant, puis dessus](../img/fr-zeropiece.png)

1. ZERO RET d'abord, si tu as des capteurs. Monte l'outil.
2. **X** : approche l'outil du côté **gauche** en JOG, par petits pas, broche arrêtée. Une feuille de papier entre les deux frotte à peine : tu y es.
3. Le centre de l'outil est à **un rayon** à gauche du bord. Fraise de 6 mm : WORK X, **SET**, tape **-3**.
4. **Y** : pareil du côté **avant**. WORK Y, **SET**, tape **-3**.
5. **Z** : remonte, passe au-dessus de la pièce, descends jusqu'au papier. WORK Z, **ZERO**.
6. Vérifie : remonte Z, va à X0 Y0. L'outil est au-dessus du coin.

Le papier fait environ 0.1 mm. Pour être plus précis, tiens-en compte.

⚠ Les boutons **WORK** changent la pièce. Ceux d'**OPERATOR** ne changent rien au programme.

## La page

![L'écran OFFSET](../img/fr-offset.png)

1. **OPERATOR** : ton compteur, sans effet sur la pièce.
2. **WORK** : le zéro pièce. **ZERO** : ici, c'est 0. **SET** : ici, c'est la valeur tapée.
3. **MACHINE** : la position depuis le homing.
4. **Zéro ici sur** : les axes que les boutons de droite (7) mettront à zéro.
5. Les **repères** G54 à G59, un par pièce sur la table. Touche son nom pour l'activer.
6. **WRITE** : écrire une valeur tapée dans le tableau.
7. Mettre ce repère à zéro **à la position actuelle**.
8. Les **autres positions**. **READ** relit la carte. **CLEAR G92** enlève un décalage temporaire oublié.
9. **SET G28 / G30 HERE** : retenir la position actuelle comme point de retour.

## Pièges

- La pièce sort décalée d'un rayon d'outil : tu as fait ZERO au lieu de SET -3.
- Un zéro pris **sans homing** est perdu si la machine perd sa position.
- Le Z0 dépend de l'outil : avec plusieurs outils mesurés, voir [TOOL](ecran-tool.md).

Voir aussi : [G54…G59](g54.md), [JOG](ecran-jog.md), [Ta première pièce](demarrage.md).
