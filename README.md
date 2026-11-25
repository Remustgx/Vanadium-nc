# GRBL — commande style industriel (Rust)

Programme pour piloter une fraiseuse CNC sous GRBL 1.1 depuis Linux, avec une interface inspirée de la commande commande industrielle, pensée pour un **écran tactile** (cibles de 40 px et plus, pavé numérique à l'écran, aucune touche F).

## Installation (Ubuntu)
```bash
sudo apt install libudev-dev pkg-config      # requis par la crate serialport
sudo usermod -aG dialout $USER               # accès au port série (se reconnecter ensuite)
cargo run --release
```
Pour essayer sans machine, choisis le port **SIMULATION** puis **Connecter**. Le simulateur démarre en alarme comme un vrai GRBL : fais ZERO RETURN ($H) ou $X.

## Structure
```
src/
├── main.rs      démarrage
├── ui.rs        interface (écran MEM, écrans, panneau, manivelle)
├── touch.rs     composants tactiles : pavé numérique, boutons, cartes, coloration G-code
├── link.rs      fil série : tampon GRBL, envoi de programme, SB / M01 / / / M6
├── sim.rs       simulateur GRBL
├── gcode.rs     analyse G-code : graphique, étendue, temps, reprise
├── routines.rs  changement d'outil et palpage type palpage 2 passes
├── protocol.rs  messages GRBL, alarmes et erreurs en français
└── config.rs    réglages et table d'outils (~/.config/grbl-sender/)
```

## Fonctions
| industrielle | Ici |
|---|---|
| MEM (exécution) | Écran par défaut : code en lecture centré sur le bloc **réellement exécuté** (coloré), **distance restante** par axe avec jauge, position pièce, broche (réelle / programmée / correcteur), avance, outil et outil suivant, temps restant, codes actifs, aperçu 3D du parcours avec le bloc en cours en blanc |
| SINGLE BLOCK | Une ligne à la fois ; CYCLE START pour la suivante (attend la fin du mouvement) |
| OPTION STOP | M01 devient M0 quand c'est actif ; sinon il est ignoré |
| BLOCK DELETE | Les lignes qui commencent par `/` sont sautées quand c'est actif |
| PROGRAM | Liste du G-code, ligne active, progression, temps restant |
| GRAPHICS | Parcours 3D (dessus, face, côté, iso), rapides en pointillé, outil en direct |
| CURRENT COMMANDS | Codes modaux ($G), minuteries, compteur de pièces, broche, arrosage |
| OFFSET | G54 à G59 éditables (G10 L2), PART ZERO SET (G10 L20), G28, G30, G92 |
| TOOL OFFSET MEASURE | Table d'outils ; la longueur H est appliquée par G43.1 à chaque changement |
| NEXT TOOL / M6 | Arrêt de la broche, va à la position de changement, attend CYCLE START, applique H |
| palpage 2 passes | Surface Z, arête X±/Y±, coin extérieur, centre d'alésage, centre de bossage (2 touches : rapide puis lente) |
| ALARMS / MESSAGES | Historique, codes ALARM et error expliqués en français |
| HANDLE JOG | Manivelle (tourner du doigt ou molette), pas .001 à 10 mm ou .0001 à 1 po ; jog CONTINU « homme mort » : bouge tant que le bouton est maintenu |
| SPINDLE / COOLANT | FWD (M3), REV (M4), STOP (M5), M8, M7, M9 |
| Reprise de programme | Démarrer à la ligne N : dégagement Z, modes, outil, broche, arrosage, approche |
| SETTING | Page SETTING LOGICIEL : unités, course, position de changement d'outil, avances, raccourcis |
| PARAMETERS | Page PARAMÈTRES MACHINE : tous les $$ de GRBL expliqués, modifiables, avec export d'une copie |
| Setting 9 | Affichage en mm ou en pouces |

## Écran tactile
- Toucher un champ numérique ouvre un **pavé** (OK, ANNULER, + AJOUTER pour ajouter à la valeur actuelle). Une valeur ne change jamais par un glisser accidentel.
- MDI : clavier G-code à l'écran (lettres, chiffres, effacer, envoyer).
- GRAPHIQUE : un doigt tourne, deux doigts zooment et déplacent, double-toucher recadre.
- Tout l'affichage peut être agrandi ou réduit avec Ctrl + / Ctrl − si l'écran est petit.

## Clavier (facultatif)
Aucune touche F. Avec un clavier branché :

| Touche | Action |
|---|---|
| Espace | FEED HOLD |
| Échap | RESET |
| Flèches, Page Haut / Bas | Jog X Y, jog Z (par pas, ou continu si CONTINU est actif) |
| + / − | Pas de jog |
| X / Y / Z | Axe de la manivelle |
| Ctrl + 1 à 0 | Écrans MEM à SETTING |

## Notes importantes
- **GRBL n'a pas de table d'outils.** Le programme garde la table et envoie `G43.1 Z<H>`. Après un reset, GRBL efface la correction ; le programme la réapplique dès que la machine est au repos (Idle).
- **Longueurs d'outils sans capteur :** descends chaque outil sur la même surface (cale ou papier), puis MESURE. Le premier outil mesuré sert de référence (H = 0). Fais le Z0 de la pièce avec un outil déjà mesuré.
- **Palpage :** il faut un palpeur branché sur l'entrée « probe » de GRBL. Teste d'abord à la main que l'écran PALPAGE affiche « DÉCLENCHÉ » quand tu touches la bille.
- **Vérification de course :** avant CYCLE START, l'étendue du programme est comparée à la course définie dans SETTING (bouton « Lire la course de GRBL »).
- **Bloc en cours et distance restante :** GRBL ne dit pas quelle ligne il exécute (il a une quinzaine de blocs d'avance). Le programme la retrouve d'après la position de l'outil sur le parcours ; la distance restante est calculée jusqu'à la fin de ce bloc.
- **Fin de programme :** elle est détectée quand la machine a vraiment fini de bouger, pas seulement quand la dernière ligne est envoyée.
- Les mouvements sont envoyés en mm (G21) pour les commandes internes, puis G20 est remis si le programme est en pouces.
