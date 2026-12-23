<!-- mots: vps plan work operations brut simulation fiche reglage setup sheet plusieurs outils m1 option stop vps fichier collision porte-outil er goujures sortie queue -->
# WORK PLAN : toute la pièce, un seul programme

Une vraie pièce demande plusieurs usinages : aplanir, vider, percer, casser les arêtes. Le **plan** les garde dans l'ordre, montre la pièce finie et écrit **un seul programme** avec les changements d'outil.

![L'onglet WORK PLAN](../img/fr-vps-plan.png)

1. Les **opérations**, dans l'ordre. La couleur est la même sur la pièce. Touche le numéro pour **sauter** une opération sans l'enlever.
2. Les **flèches** changent l'ordre, **EDIT** rouvre l'opération, **COPY** en fait une autre juste après, **×** l'enlève.
3. Le **BRUT** : ton bloc de matière, puis ce que tout le plan partage.
4. La **pièce**. Glisse pour tourner, molette ou deux doigts pour zoomer.
5. **PLAY** montre la matière s'enlever. La glissière va à un moment précis.
6. Les **avertissements**, avec le numéro de l'opération.
7. **OPEN PLAN**, **SAVE PLAN**, **NEW PLAN**, **SETUP SHEET**.
8. **PROGRAM TO LIST PROG** : le programme complet.

![La matière s'enlève, l'outil dans son porte-outil](../img/fr-vps-plan-sim.png)

Pendant PLAY, l'outil est **translucide** : tu vois la coupe à travers. Il est dessiné dans son **porte-outil ER**, à la vraie taille de l'écrou. **Porte-outil (simulation)**, dans COMMUN À TOUT LE PLAN, va de **ER8** à **ER40** ; **AUTO** prend le plus petit qui serre l'outil.

## Ton premier plan

1. Dans **b) TOOLPATHS**, règle un premier usinage, par exemple FACING.
2. Touche **ADD TO PLAN** : tu arrives dans **c) WORK PLAN**.
3. Donne la taille du **BRUT** : longueur, largeur, épaisseur, et le point qui est au zéro.
4. Retourne dans **b) TOOLPATHS** pour l'opération suivante, avec son outil. Recommence.
5. Touche **PLAY** et regarde. Corrige avec **EDIT**, puis **UPDATE OP**.
6. **PROGRAM TO LIST PROG**, puis essaie d'abord **à vide**, outil levé.

Astuce : regroupe les opérations du même outil : chaque changement prend du temps.

## L'ordre qui marche presque toujours

| Ordre | Quoi | Pourquoi |
|---|---|---|
| 1 | Surfaçage | Z0 devient plat |
| 2 | Bossages et poches | le gros de la matière |
| 3 | Trous | dans une surface déjà finie |
| 4 | Chanfreins | l'arête doit déjà exister |
| 5 | Contour extérieur | la pièce se libère à la fin seulement |

Pour percer **au fond d'une poche**, mets **Départ (sous Z0)** à la profondeur de la poche : l'outil descend vite jusque-là, au lieu de percer de l'air.

## Ce que disent les avertissements

| Message | Quoi faire |
|---|---|
| ⚠ **déplacement rapide dans la matière** (rouge) | l'outil casserait. Vérifie l'ordre, le **Départ (sous Z0)**, le Z sécuritaire |
| **descend sous le brut** | normal pour percer à travers. Protège ta table |
| **enlève trop d'un coup** (plus de 2 × Ø) | baisse la **Passe en Z** |
| **l'outil n'est plus dans la table** | remets-le dans [TOOL](ecran-tool.md), ou choisis-en un autre avec EDIT |

La simulation ne connaît **pas** tes brides ni ton étau. Regarde-les toi-même.

## Les collisions du porte-outil

1. Mesure ton outil monté : du **bout** jusqu'à l'**écrou** (la sortie), et la longueur des **goujures**.
2. Écris-les dans [TOOL](ecran-tool.md), sous **DANS LE PORTE-OUTIL**.
3. Choisis la grandeur **ER** dans le plan, puis **PLAY**.

| Message | Quoi faire |
|---|---|
| ⚠ **COLLISION du porte-outil** (rouge) | l'écrou entre dans la matière. Sors l'outil de la longueur indiquée, ou prends un ER plus petit |
| **la queue frotte** | la matière est plus haute que les goujures. Prends un outil à coupe plus longue |
| **porte-outil non vérifié** | la sortie de cet outil manque dans TOOL |

Pendant une collision, le porte-outil devient **rouge**. Seules la pièce et l'écrou sont comparés : garde une marge de quelques millimètres. Sans les longueurs, le dessin est une **estimation** et rien n'est vérifié.

## Le programme

- L'outil est appelé (**M6**) seulement quand il change ; la broche s'arrête et l'outil monte avant.
- **Arrêt M1 après chaque outil** : la machine s'arrête pour te laisser vérifier, seulement si **OPTION STOP** est allumé en haut de l'écran.
- Le **repère pièce** et le **Z sécuritaire** du plan servent à toutes les opérations.
- Chaque opération commence par son nom, facile à trouver dans [EDIT](ecran-edit.md).

## Garder et imprimer

- Le plan à l'écran est gardé quand tu fermes VANADIUM.
- **SAVE PLAN** écrit un fichier **.vps** que tu peux rouvrir et changer. Le programme, lui, ne redevient pas un plan. Les dessins importés sont dans le fichier ; les **diamètres** viennent toujours de la table TOOL de la machine.
- **SETUP SHEET** fait une fiche de réglage en PDF : la pièce, le brut, le zéro, les outils à préparer, les opérations et leur durée.

Le plan n'existe pas en [plasma](type-plasma.md) ni en [tour](type-tour.md).

Voir aussi : [VPS](ecran-vps.md), [les 14 gabarits](vps-parcours.md), [TOOL](ecran-tool.md), [LIST PROG](ecran-listprog.md), [Sécurité](securite.md).
