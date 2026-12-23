<!-- mots: tool outil table longueur H diametre usure wear dents duree de vie measure -->
# Écran TOOL

La table d'outils.

| Colonne | Rôle |
|---|---|
| T | Numéro (celui du programme : T3 M6) |
| H | Longueur de l'outil, appliquée au changement (G43.1) |
| Ø | Diamètre (simulation, VPS, compensation G41 / G42) |
| Usure Ø | Ajoutée au diamètre pour G41 / G42 |
| Usure longueur | Ajoutée à H |
| Dents | Nombre de dents de l'outil |
| Durée de vie | Limite en minutes de coupe ou en utilisations ; alerte à l'approche |

## Boutons

- **+ ADD TOOL** : nouvelle ligne.
- **MEASURE** : amène le bout de l'outil sur une surface de référence (jog), puis MEASURE. Le premier outil mesuré fixe la référence (H = 0) ; les suivants reçoivent leur H par rapport à lui. **RESET REFERENCE** recommence.
- **LOAD M6** : charger cet outil (changement guidé).
- **RESET** (durée de vie) : outil neuf.

Voir aussi : [plasma](type-plasma.md), [changeur](type-atc.md), [M6](m06.md), [OFFSET](ecran-offset.md).
