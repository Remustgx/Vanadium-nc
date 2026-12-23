<!-- mots: memory programme lancer cycle start restart reprise graphics follow -->
# Écran MEMORY

Le programme chargé, prêt à usiner. **CYCLE START** le lance seulement depuis MEMORY (ou MDI).

## En haut

- **LIGNE / ÉCOULÉ / RESTANT / PIÈCES** : où on en est.
- **LIST PROG** : choisir un autre programme. **RELOAD** : relire le fichier après une modification.

## Vues

- **PROGRAM** : le texte, la ligne en cours suit. Le champ de recherche trouve un code (T6 ne trouve pas T60).
- **GRAPHICS** : le parcours en 3D. TOP / FRONT / SIDE / ISO, − / +, PART (cadrer sur la pièce), **RESET ISO** dans le coin (vue ISO et tout le parcours cadré), FOLLOW (suivre l'outil).
- **PROGRAM CHECK** : avance réelle, vitesse, distance restante.

## Reprendre au milieu

Tape le numéro dans **Ligne N**, puis **RESTART…** : la fenêtre montre le préambule (Z sûr, outil, broche, approche) avant de confirmer.

RESTART demande le homing. Il est refusé tant que la position d'un axe est inconnue : après un G53, un G28, un G30, un palpage ou un changement d'outil, jusqu'à ce que le programme redonne cet axe en G90. Le message donne la prochaine ligne possible quand il la trouve. Pour reprendre à un changement d'outil, choisis la ligne du M6 elle-même.

## Pendant l'usinage

- **SINGLE BLOCK** : une ligne par CYCLE START. **OPTION STOP** : s'arrête sur M1. **BLOCK DELETE** : saute les lignes qui commencent par /.
- **FEED HOLD** : arrêt net. Une fois arrêté, un jog est permis ; CYCLE START revient au point d'arrêt (Z d'abord) et reprend.
- **DRY RUN** : passe à vide, Z décalé vers le haut.

Voir aussi : [Sécurité](securite.md), [EDIT](ecran-edit.md), [alarmes](alarmes.md).
