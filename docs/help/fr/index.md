<!-- mots: aide accueil sommaire -->
# Aide VANADIUM NC

Appuie sur **HELP** sur n'importe quel écran : l'aide s'ouvre sur cet écran. Dans **EDIT** et **MEMORY**, HELP ouvre la fiche du code de la ligne du curseur (G83, M6…). Cherche un code ou un mot dans le champ en haut : « 83 », « G83 » ou « débourrage » trouvent G83.

## Écrans

- [MEMORY](ecran-memory.md) : lancer, suivre et reprendre un programme
- [EDIT](ecran-edit.md) : écrire et vérifier un programme
- [MDI](ecran-mdi.md) : quelques lignes à la main
- [JOG](ecran-jog.md) : déplacer la machine, manivelle, ZERO RET
- [OFFSET](ecran-offset.md) : zéros pièce G54 à G59
- [TOOL](ecran-tool.md) : table d'outils, longueurs, usure

## Codes G

| Code | Rôle |
|---|---|
| [G0](g00.md) | Déplacement rapide |
| [G1](g01.md) | Avance en ligne droite |
| [G2 / G3](g02.md) | Arc horaire / antihoraire |
| [G81](g81.md) | Perçage simple |
| [G82](g82.md) | Perçage avec temporisation |
| [G83](g83.md) | Perçage avec débourrage |

## Codes M

| Code | Rôle |
|---|---|
| [M3 / M4 / M5](m03.md) | Broche horaire / antihoraire / arrêt |
| [M6](m06.md) | Changement d'outil |

## Quand ça va mal

- [Alarmes et erreurs](alarmes.md) : ALARM:1, error:33… ce que ça veut dire et quoi faire
- **FEED HOLD** arrête net. Une fois arrêté, tu peux jogger ; CYCLE START revient au point d'arrêt et reprend.
- **RESET** arrête tout et annule le programme.

---
*GRBL ne connaît pas tous les codes d'une Haas : VANADIUM en émule une partie (cycles de perçage, M6, compensation…). Chaque fiche dit ce qui se passe vraiment sur ta carte.*
