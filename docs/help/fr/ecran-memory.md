<!-- mots: memory programme lancer cycle start restart reprise graphics follow dry run essai -->
# Écran MEMORY

Le programme chargé, prêt à usiner.

L'image de l'écran, avec chaque bouton numéroté, est dans [Lire l'écran](interface.md#lécran-morceau-par-morceau).

## Lancer un programme

1. **LIST PROG** : choisis le programme.
2. Regarde le dessin et les messages du haut.
3. Fais un **DRY RUN**.
4. **CYCLE START**. Il marche seulement depuis MEMORY ou MDI.

Tu as modifié le fichier ailleurs ? **RELOAD** le relit.

## Vues

- **PROGRAM** : le texte, la ligne en cours suit. La recherche de T6 ne trouve pas T60.
- **GRAPHICS** : le dessin en 3D. TOP / FRONT / SIDE / ISO changent l'angle, − / + la taille. MACHINE / PART cadre la machine ou la pièce. **RESET ISO** remet tout en place.
- **PROGRAM CHECK** : avance réelle, vitesse, distance restante.

## DRY RUN : essayer en l'air

![Le trajet du DRY RUN passe au-dessus de la pièce](../img/fr-dryrun.png)

1. Touche **DRY RUN**.
2. Donne la hauteur ajoutée : 10 mm par défaut. Elle doit dépasser la passe **la plus profonde**, sinon l'outil touche.
3. **START**. Regarde si l'outil passe au-dessus des brides, et si la pièce est à la bonne place.

⚠ La **broche tourne** et les axes vont à la vraie vitesse. Les lignes **G53** et **G91** ne sont **pas** remontées.

DRY RUN est refusé si le programme contient un palpage (G38), G10, G92, G65 ou M98 : la hauteur ne serait plus sûre.

## Pendant l'usinage

- **FEED HOLD** : pause. Une fois arrêté, tu peux jogger pour regarder ; CYCLE START revient au point d'arrêt et reprend.
- **SINGLE BLOCK** : une ligne par CYCLE START. **OPTION STOP** : s'arrête sur M1. **BLOCK DELETE** : saute les lignes qui commencent par /.

## Reprendre au milieu

Tape le numéro dans **Ligne N**, puis **RESTART…** : la fenêtre montre ce qui sera fait (Z sûr, outil, broche, approche) avant de confirmer.

- Il faut le homing.
- C'est refusé si la position d'un axe est inconnue à cette ligne : après un G53, un G28, un G30, un palpage ou un changement d'outil. Le message donne la prochaine ligne possible.
- Pour reprendre à un changement d'outil, choisis la ligne du M6 elle-même.

Voir aussi : [Ta première pièce](demarrage.md), [Sécurité](securite.md), [EDIT](ecran-edit.md), [alarmes](alarmes.md).
