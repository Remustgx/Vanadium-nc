<!-- codes: G84 G87 G88 G12 G13 G15 G16 G52 G64 G68 G69 G74 G90.1 | mots: non supporte refuse erreur impossible taraudage tarauder polaire rotation -->
# Codes non supportés

Ces codes existent sur une Haas, une Fanuc ou LinuxCNC, mais **ni la carte ni VANADIUM** ne les exécutent. PROGRAM CHECK les signale en rouge et CYCLE START est bloqué. Voici quoi faire à la place.

| Code | Ce que c'est | À la place |
|---|---|---|
| G84 / G74 | taraudage (droite / gauche) | taraudage à la main, ou un tour / grblHAL avec synchro broche ([G33](g33.md)) ; fraise à fileter en hélice ([G2 / G3](g02.md)) |
| G87 | alésage arrière | non émulé : usiner par-dessus, ou un contrôleur avec cycles natifs |
| G88 | alésage avec arrêt manuel | [G86](g85.md) puis [M0](m00.md) |
| G12 / G13 | poche circulaire (Haas) | VPS › **CIRC POCKET** |
| G15 / G16 | coordonnées polaires | VPS › **BOLT CIRCLE**, ou calculer les X Y |
| G52 | repère local | [G92](g92.md) ou un repère [G55…](g54.md) |
| G64 | trajectoire continue avec tolérance | rien : GRBL est toujours en [G61](g61.md) |
| G68 / G69 | rotation de repère | refaire le programme tourné dans la CAO |
| G90.1 | centres d'arc absolus | I J K **relatifs** ([G91.1](g90.md)) |
| G50 / G51 (sur GRBL) | mise à l'échelle | grblHAL seulement : voir [G50 / G51](g50.md) |
| M98 | appel de sous-programme | copier le sous-programme dans le programme, ou une macro [M100…](m100.md) |
| O…, #1, [ ] | numéro de programme, variables | retirer le O ; calculer les valeurs dans la CAO |

## Comment les repérer

Ouvre le programme dans **EDIT** puis **PROGRAM CHECK** : chaque ligne refusée est listée avec la raison. Avec une carte grblHAL, la liste suit ce que **ta** carte sait faire.

## Pourquoi pas émulés ?

VANADIUM émule ce qui se traduit sans risque en G0 / G1 / G2 / G3 / G4 : les cycles de perçage, la gravure G47, la compensation G41/G42, M6 et les macros M100+. Le taraudage, lui, a besoin que l'avance suive **exactement** la broche : impossible sans synchronisation.

Voir aussi : [index](index.md), [alarmes et erreurs](alarmes.md).
