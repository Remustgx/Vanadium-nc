<!-- mots: demarrage debut commencer premier premiere piece etapes pas a pas connexion connecter debutant procedure -->
# Ta première pièce, pas à pas

![Les sept étapes, de CONNECT à CYCLE START](../img/fr-etapes.png)

Sans machine, choisis **SIMULATION** à l'étape 1 : tout se fait pareil, sans aucun risque.

## 1. Connecter la carte

![La page d'accueil](../img/fr-start.png)

1. Le port : ta carte apparaît dans la liste quand elle est branchée. **MORE…** montre le réseau et les simulateurs.
2. La vitesse : 115200 pour presque toutes les cartes.
3. **CONNECT**.
4. **CONTINUE OFFLINE** : entrer sans machine, pour écrire un programme.

La première fois, choisis le type de machine : FRAISEUSE, PLASMA ou TOUR.

## 2. Trouver l'origine : ZERO RET

Page [JOG](ecran-jog.md), bouton **ZERO RET**. La machine va toucher ses capteurs. ⚠ Elle part tout de suite : dégage la table avant.

Pas de capteurs ? Saute cette étape. Rien n'arrête alors un axe au bout de sa course.

## 3. Monter l'outil

Page [TOOL](ecran-tool.md) : vérifie le numéro et le diamètre de l'outil. S'il y a plusieurs outils dans le programme, mesure-les tous avec **MEASURE**.

## 4. Dire où est la pièce

Page [OFFSET](ecran-offset.md#faire-le-zéro-pièce) : c'est le **zéro pièce**.

![Machine et pièce ont chacune leur zéro](../img/fr-zeros.png)

## 5. Charger le programme

Page [LIST PROG](ecran-listprog.md) : **COPY IN…** depuis la clé USB, choisis le fichier, puis **LOAD MEMORY**. Regarde le dessin : la pièce est-elle à la bonne place, dans le bon sens ?

## 6. Essayer en l'air : DRY RUN

Page [MEMORY](ecran-memory.md#dry-run--essayer-en-lair), bouton **DRY RUN**. La machine fait tout le trajet au-dessus de la pièce. ⚠ La broche tourne.

## 7. Usiner

Mets les RAPIDES à 25 %, garde la main près de l'arrêt d'urgence, puis **CYCLE START**.

- Quelque chose t'inquiète : **FEED HOLD**.
- Un danger : le bouton **E-STOP** de la machine. Voir [Sécurité](securite.md).

Voir aussi : [Lire l'écran](interface.md).
