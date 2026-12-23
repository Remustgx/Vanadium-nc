<!-- mots: tool outil table longueur H diametre usure wear dents duree de vie measure reference mesurer collision porte-outil er goujures sortie queue -->
# Écran TOOL

La table d'outils : combien mesure chaque outil.

![L'écran TOOL](../img/fr-tool.png)

1. Le **numéro** : celui du programme. T3 dans le programme = la ligne 3.
2. Le **diamètre** et son **usure** : pour le dessin, VPS et G41 / G42.
3. La **longueur H** par rapport à l'outil de référence, et son usure.
4. **MEASURE** : mesurer la longueur.
5. **LOAD M6** : monter cet outil, avec un changement guidé.
6. L'outil **dans la broche**.
7. **+ ADD TOOL** : nouvelle ligne.
8. La **durée de vie** : une limite en minutes ou en utilisations. **RESET** : outil neuf.
9. **RESET REFERENCE** : recommencer toutes les mesures.
10. **DANS LE PORTE-OUTIL** : longueur des **goujures** et **sortie** de l'outil, du bout jusqu'à l'écrou. Seul [WORK PLAN](vps-plan.md#les-collisions-du-porte-outil) s'en sert ; la machine et G43 ne les utilisent pas. 0 = pas vérifié.

## Mesurer les outils

![H est la différence avec l'outil de référence](../img/fr-longueur.png)

Prends **toujours la même surface** : une cale, ou la table avec un papier.

1. Monte le premier outil. Descends-le en JOG jusqu'à toucher, puis **MEASURE** sur sa ligne. Il devient la référence : H = 0.
2. Remonte, monte l'outil suivant avec **LOAD M6**, touche la **même** surface, **MEASURE**.
3. Continue avec les autres.
4. Fais ensuite le Z0 de la pièce avec **un seul** outil déjà mesuré : voir [OFFSET](ecran-offset.md#faire-le-zéro-pièce).

⚠ Si un outil bouge dans la pince, refais sa mesure. Sinon il coupe trop profond ou pas assez.

Un seul outil dans ton programme ? Pas besoin de mesurer : fais seulement le Z0 avec lui.

Voir aussi : [G43](g43.md), [M6](m06.md), [plasma](type-plasma.md), [changeur](type-atc.md).
