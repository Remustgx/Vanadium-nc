# Zone de messages fixe (#36) — design court

## Intention
Toutes les erreurs, alarmes, avertissements et messages au même endroit : une zone fixe dans la barre du haut, à droite de BLOCK DELETE. Les pages ne bougent plus quand un message apparaît. On efface avec **RESET** (comme une Haas), plus de bouton OK.

## Approches
- **A — Zone + clic = détails (choisie par l'utilisateur).** La zone montre le message le plus important, en couleur, avec « +N » s'il y en a d'autres. Un clic ouvre une petite fenêtre avec tous les messages et leurs boutons.
- B — Texte seul. Les boutons d'action disparaissent. Plus simple, mais on perd des raccourcis utiles ($X, M5/M9 en pause).

## Ce qui est décidé
- **Emplacement** : rangée 2 de la barre du haut, après BLOCK DELETE, toute la largeur qui reste (≈ 320 px avec la fenêtre la plus petite), hauteur 40 px, une ligne, coupée avec « … ».
- **Contenu** : la liste des messages est **calculée à chaque image** à partir de l'état qui existe déjà. Pas de nouvelle file de messages, sauf pour les messages du firmware.
  - Rouge : `fault`, `alarm` (ALARM:n + texte), programme bloqué (`blocked()`), retour de pause non fiable.
  - Orange : invite de routine (PROMPT), routine en cours, PAUSE + JOG, PAUSE demandée, SINGLE BLOCK en attente, DRY RUN, CYCLE START refusé (`start_note`), entretien dû, « programme en cours : modifications bloquées ».
  - Vert / bleu (info) : rapport envoyé (`report_note`), messages `[MSG:…]` du firmware (nouveau, aujourd'hui seulement dans l'historique).
  - Ordre : rouge, puis orange, puis info ; la zone prend la couleur du premier. Vide : zone sombre neutre, sans texte.
- **Clic sur la zone** → fenêtre « MESSAGES » sous la zone : chaque message en entier avec ses boutons d'aujourd'hui, déplacés tels quels : `$H HOMING` / `$X UNLOCK`, `MEMORY`, `OPEN` (rapport), `CANCEL (RESET)` (routine), `MAINTENANCE` / `LATER`, `SPINDLE STOP (M5)` / `COOLANT OFF (M9)`, la liste cliquable des lignes fautives.
- **Effacer** : les boutons OK disparaissent. RESET efface les messages « à lire » : `fault`, `start_note`, `report_note`, messages firmware, entretien (comme LATER). Ils **restent jusqu'au RESET** (plus de disparition après 5 s / 10 s). Les messages d'état (alarme, DRY RUN, pause, routine, bloqué…) restent tant que leur état dure.
- **Sans homing** (demande de l'utilisateur) : RESET machine à l'arrêt ne demande pas de homing (GRBL reste Idle, le logiciel garde « homé » ; vérifié dans le code et le simulateur). Seul un RESET **pendant un mouvement** donne ALARM:3, comme aujourd'hui. Pour ne jamais devoir envoyer un RESET juste pour effacer un message (ex. pendant un programme), la fenêtre MESSAGES a un bouton **CLEAR** qui efface les mêmes messages sans rien envoyer à la machine.
- **Tous les bandeaux du haut des pages disparaissent** (`banner()`), ainsi que la ligne 🔒 au-dessus des pages verrouillées.

## Contraintes
- RESET envoie toujours le reset au contrôleur (rien ne change là) : pendant un programme, effacer un message l'arrête aussi, comme sur une Haas.
- Textes FR/EN par `tr()` / `t!` ; le test des traductions doit rester vert.
- Vérifier les écrans par captures avant de proposer la fusion.

## Laissé au constructeur
- Couleurs exactes (reprendre celles des bandeaux actuels).
- Le texte court de chaque message dans la zone (reprendre la première ligne des bandeaux).
- Messages firmware à ignorer s'ils sont du bruit (ex. `Pgm End`) — à juger sur le simulateur.
