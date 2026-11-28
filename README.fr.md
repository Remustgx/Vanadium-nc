# VANADIUM NC — commande CNC style industriel (Rust)

![VANADIUM NC](assets/vanadium-bandeau-sombre.png)

🇬🇧 [English version](README.md)

> [!WARNING]
> **VANADIUM NC fait bouger une vraie machine qui coupe.** Logiciel en développement (version 0.x), fourni **sans aucune garantie** (licence GPL-3.0). Teste toujours **à vide** d'abord (outil levé, sans pièce), garde un **arrêt d'urgence matériel** à portée de main et ne laisse jamais la machine sans surveillance. Voir [Sécurité](#securite).

![VANADIUM NC : toutes les pages, de POWER UP à MACHINE › CALIBRATION](docs/screenshots/tour.gif)

<details>
<summary><b>Captures en grand</b> (toutes les pages, dans l'ordre des touches de mode)</summary>

**POWER UP (homing)**
![POWER UP (homing)](docs/screenshots/01-powerup.png)

**EDIT**
![EDIT](docs/screenshots/02-edit.png)

**MEMORY · PROGRAM**
![MEMORY · PROGRAM](docs/screenshots/03-mem-prog.png)

**MEMORY · GRAPHICS**
![MEMORY · GRAPHICS](docs/screenshots/04-mem-gfx.png)

**MEMORY · PROGRAM CHECK**
![MEMORY · PROGRAM CHECK](docs/screenshots/05-mem-check.png)

**MDI**
![MDI](docs/screenshots/06-mdi.png)

**JOG**
![JOG](docs/screenshots/07-jog.png)

**JOG · 5 axes (X Y Z A C)** — A et C en degrés, rotation continue affichée modulo 360°
![JOG 5 axes](docs/screenshots/07b-jog-5-axes.png)

**OFFSET**
![OFFSET](docs/screenshots/08-offset.png)

**OFFSET · 6 axes** — sélecteur d'axe pour le zéro, A B C sur la ligne de chaque repère
![OFFSET 6 axes](docs/screenshots/08b-offset-6-axes.png)

**TOOL**
![TOOL](docs/screenshots/09-tool.png)

**VPS · PALPAGE**
![VPS · PROBING](docs/screenshots/10-vps-probe.png)

**VPS · PARCOURS**
![VPS · TOOLPATHS](docs/screenshots/11-vps-paths.png)

**LIST PROG**
![LIST PROG](docs/screenshots/12-listprog.png)

**MACHINE · CALIBRATION**
![MACHINE · CALIBRATION](docs/screenshots/13-m-calib.png)
</details>

### ⬇ Téléchargement (dernière version)
| Système | Installeur (raccourci dans le menu, désinstallation) | Sans installation |
|---|---|---|
| 🪟 Windows 10 / 11 | [vanadium-nc-windows-x86_64-setup.exe](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64-setup.exe) | [.zip](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64.zip) |
| 🐧 PC Linux (Ubuntu, Debian) | [vanadium-nc_amd64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_amd64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-x86_64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-x86_64.tar.gz) |
| 🍓 Raspberry Pi 4 / 5 (système 64 bits) | [vanadium-nc_arm64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_arm64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-aarch64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-arm64-raspberry-pi.tar.gz) |
| 🍎 macOS (Apple Silicon et Intel) | [vanadium-nc-macos-universal.dmg](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.dmg) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.tar.gz) |
| 🌐 Version test web (simulateurs seulement) | [▶ ouvrir dans le navigateur](https://remustgx.github.io/Vanadium-nc/) | [vanadium-nc-web.zip](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-web.zip) |

Toutes les versions : [Releases](https://github.com/Remustgx/Vanadium-nc/releases). Une fois installée, l'appli se met à jour toute seule (bouton **UPDATE**).

### 🧪 Teste ta carte et dis-nous si ça fonctionne !
VANADIUM NC parle à beaucoup de cartes (GRBL 1.1, grblHAL, grbl-Mega-5X, Grbl_ESP32, FluidNC, Smoothieware), mais une seule machine réelle l'a essayé pour l'instant. **Ton essai aide tout le monde** : même un simple « ça marche » est précieux.

1. Branche ta carte, fais CONNECT puis POWER UP (homing), essaie le jog et un petit programme **à vide** (outil levé, sans pièce).
2. Dis-nous le résultat : **[✍️ envoyer un rapport de carte](https://github.com/Remustgx/Vanadium-nc/issues/new?title=%5BCarte%5D%20&body=%2A%2ACarte%2A%2A%20%28ex.%20Arduino%20Mega%202560%2C%20BTT%20SKR%2C%20ESP32%E2%80%A6%29%20%3A%0A%0A%2A%2AFirmware%20et%20version%2A%2A%20%28ligne%20%C2%AB%20%5BContr%C3%B4leur%20%3A%20%E2%80%A6%5D%20%C2%BB%20de%20la%20console%20au%20branchement%29%20%3A%0A%0A%2A%2AMachine%2A%2A%20%28ex.%20MPCNC%2C%203018%2C%20fraiseuse%20maison%29%20et%20nombre%20d%27axes%20%3A%0A%0A%2A%2ASyst%C3%A8me%2A%2A%20%28Windows%2C%20Ubuntu%2C%20Raspberry%20Pi%2C%20macOS%29%20%3A%0A%0A%2A%2ACe%20qui%20a%20%C3%A9t%C3%A9%20essay%C3%A9%2A%2A%20%28cocher%29%20%3A%0A-%20%5B%20%5D%20Connexion%20et%20POWER%20UP%20%28homing%29%0A-%20%5B%20%5D%20Jog%20%28pav%C3%A9%2C%20manivelle%29%0A-%20%5B%20%5D%20Programme%20dans%20MEMORY%20jusqu%27au%20M30%0A-%20%5B%20%5D%20Palpage%0A-%20%5B%20%5D%20Changement%20d%27outil%20%28M6%29%0A-%20%5B%20%5D%20Axes%20A%20/%20B%20/%20C%0A%0A%2A%2AR%C3%A9sultat%2A%2A%20%3A%20%E2%9C%85%20tout%20fonctionne%20/%20%E2%9A%A0%EF%B8%8F%20fonctionne%20avec%20des%20remarques%20/%20%E2%9D%8C%20ne%20fonctionne%20pas%0A%0A%2A%2ARemarques%2A%2A%20%3A%0A)** (formulaire prérempli), ou dans l'appli **🐞 REPORT → REQUEST** (la version, le firmware et le système sont ajoutés tout seuls).
3. Ça ne marche pas ? **🐞 REPORT → BUG**, avec les 40 dernières lignes de la console.

| Carte · firmware | Machine | Résultat |
|---|---|---|
| Arduino Mega 2560 · grbl-Mega-5X (XYZXY) | MPCNC de l'auteur | ✅ utilisée tous les jours |
| Arduino Uno / Nano · GRBL 1.1 | — | 🧪 à tester par vous, j'attends votre retour |
| grblHAL (Teensy, STM32, ESP32…), 3 à 6 axes | — | 🧪 à tester par vous, j'attends votre retour |
| Grbl_ESP32 · FluidNC | — | 🧪 à tester par vous, j'attends votre retour |
| Smoothieboard · Smoothieware CNC | — | 🧪 à tester par vous, j'attends votre retour |

Chaque rapport « ça fonctionne » ajoute une ligne à ce tableau.

**En bref**
- GRBL 1.1, grblHAL et Smoothieware (USB, réseau, simulateurs intégrés), cartes détectées et nommées automatiquement.
- Vérification du programme selon ce que le contrôleur sait faire ; cycles de perçage G73/G81–G89 émulés sur GRBL 1.1.
- Fenêtre POWER UP (homing), page JOG avec positions OPERATOR / WORK / MACHINE, manivelle et GO TO aux coins.
- VPS : cycles de palpage et gabarits de parcours (poches, contours, surfaçage, perçage) avec schéma et aperçu 3D.
- Table d'outils, macros M6 et palpage, calibration pas/mm et équerrage, raccourcis modifiables.
- Fenêtre REPORT : bugs et demandes de fonction envoyés directement sur GitHub avec captures.

Programme pour piloter une fraiseuse CNC sous GRBL 1.1, grblHAL ou Smoothieware depuis Linux, avec une interface inspirée des commandes de centres d'usinage industriels, pensée pour un **écran tactile** (cibles de 40 px et plus, pavé numérique à l'écran, aucune touche F).

## Téléchargement
Installeurs dans les [Releases](https://github.com/Remustgx/Vanadium-nc/releases), avec raccourci dans le menu et désinstallation :
| Système | Installeur | Installation |
|---|---|---|
| **Windows** 10 / 11 | [`vanadium-nc-windows-x86_64-setup.exe`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64-setup.exe) | double-clic ; sans droits administrateur ; raccourcis menu Démarrer et bureau ; désinstaller dans Paramètres › Applications |
| **Ubuntu / Debian** (PC) | [`vanadium-nc_amd64.deb`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_amd64.deb) | `sudo apt install ./vanadium-nc_amd64.deb` (ou double-clic) ; menu des applications |
| **Raspberry Pi** 4 / 5 (64 bits) | [`vanadium-nc_arm64.deb`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_arm64.deb) | `sudo apt install ./vanadium-nc_arm64.deb` |
| **Linux**, tout système | [`VANADIUM_NC-x86_64.AppImage`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-x86_64.AppImage) / [`aarch64`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-aarch64.AppImage) | un seul fichier : `chmod +x`, puis le lancer |
| **macOS** 11+ | [`vanadium-nc-macos-universal.dmg`](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.dmg) | glisser VANADIUM NC dans Applications ; la 1re fois : clic droit › Ouvrir |

Les archives sans installation (`.tar.gz`, `.zip`) restent disponibles, chacune avec un `INSTALL.txt`. Le programme n'est pas signé : Windows SmartScreen et macOS demandent une confirmation la première fois. **Version test web** (simulateurs seulement, rien à installer) : `vanadium-nc-…-web.zip` dans la release, ou directement en ligne : [https://remustgx.github.io/Vanadium-nc/](https://remustgx.github.io/Vanadium-nc/).

**Mises à jour** : au démarrage, l'appli regarde la dernière release ; **UPDATE x.y.z** dans le bandeau (ou MACHINE > SETTING > UPDATES) télécharge le paquet de ton système, remplace le programme et redémarre (installé par `.deb` : installe le nouveau `.deb` après le mot de passe ; AppImage : remplace le fichier AppImage). Passe par `gh` s'il est connecté, sinon `curl`.

## Installation (Ubuntu)
```bash
sudo apt install libudev-dev pkg-config      # requis par la crate serialport
sudo usermod -aG dialout $USER               # accès au port série (se reconnecter ensuite)
cargo run --release
./install-desktop.sh                         # icône et nom « VANADIUM NC » dans le menu et le dock d'Ubuntu
```
Au lancement, l'écran de démarrage montre le logo, la version et le choix du port ; **CONTINUE OFFLINE** ouvre l'interface sans machine. Après CONNECT, la fenêtre **POWER UP — ZERO RETURN** (par-dessus l'interface assombrie, impossible à toucher tant qu'elle est ouverte) demande le retour machine (**HOME ALL**, `$H`) avant tout mouvement ; sans fins de course (`$22=0`), **UNLOCK ($X)** permet de continuer. La liste des ports ne montre que les cartes branchées en USB, avec leur nom (« Arduino Mega – GRBL · ttyACM0 », « Smoothieboard · ttyACM0 »…), mise à jour toutes les 2 s ; une carte seule est choisie d'office (CONNECT reste à faire à la main). **MORE…** montre aussi le réseau et les simulateurs (toujours montrés s'il n'y a aucune carte). Pour essayer sans machine, choisis **SIMULATION** dans MORE…, puis **CONNECT**. Carte grblHAL réseau : port **NETWORK (TCP)** et son adresse (ex. `192.168.5.1:23`). Le simulateur démarre en alarme comme un vrai GRBL : fais ZERO RETURN ($H) ou $X.

## Structure
```
src/
├── main.rs      démarrage (titre, icône, chargeurs d'images)
├── theme.rs     thème VANADIUM NC : couleurs, couleurs d'état
├── core/        sans egui : caps.rs (capacités lues par $I), axes.rs (X Y Z + A B C), transport.rs (série, TCP prévu),
│                translate.rs (traducteur, registre des fonctions étendues, vérification),
│                cycles.rs (état modal, émulation des cycles de perçage),
│                window.rs (tampon de réception selon les capacités)
├── ui.rs        interface (pages, panneau, page JOG avec manivelle et GO TO)
├── ui/vps_page.rs  page VPS « Toolpaths » : formulaire, schéma coté, aperçu
├── ui/listprog.rs  page LIST PROG
├── i18n.rs      langue des descriptions (table FR → EN)
├── keys.rs      raccourcis clavier modifiables
├── vps.rs       générateurs de parcours VPS (sans egui, testés)
├── touch.rs     composants tactiles : pavé numérique, boutons, cartes, coloration G-code
├── link.rs      fil série : tampon GRBL, envoi de programme, SB / M01 / / / M6
├── sim.rs       simulateur GRBL (3 à 6 axes)
├── capture.rs   mode capture : une image dessinée hors écran dans un PNG
├── backup.rs    export / import des paramètres du logiciel (.vanadium)
├── gcode.rs     analyse G-code : graphique, étendue, temps, reprise, vérification GRBL
├── routines.rs  changement d'outil et palpage en 2 passes
├── report.rs    tickets GitHub : bug / request, envoi de fichiers (gh ou formulaire pré-rempli)
├── protocol.rs  messages GRBL, textes des alarmes et des erreurs
└── config.rs    réglages et table d'outils (~/.config/grbl-sender/)
assets/          logos, icônes et bandeaux VANADIUM NC (sombre, clair, mono)
```

## Pages
Bouton **🐞 REPORT** dans le bandeau : un **BUG** ou une demande de fonction (**REQUEST**) part directement sur GitHub comme ticket (plus de liste locale). Titre, grande zone de texte, fichiers joints (captures et photos avec aperçu, tout fichier jusqu'à 25 Mo), 40 dernières lignes de la console au choix ; la version, le firmware vu au branchement et le système sont ajoutés automatiquement. **SEND** passe par `gh` (GitHub CLI connecté) : les fichiers vont dans la branche `attachments` du dépôt, au nom de l'adresse noreply du compte, et s'affichent dans le ticket. Sans droit d'écriture sur le dépôt, le texte part quand même et le ticket s'ouvre dans le navigateur pour y glisser les fichiers. **BROWSER FORM** ouvre le formulaire pré-rempli (`.github/ISSUE_TEMPLATE/bug_report.yml` ou `feature_request.yml`) sans `gh`. Le **temps estimé** suit le planificateur de GRBL : vitesses max ($110-$112), accélérations ($120-$122) et jonctions ($11) lues dans la carte (le moteur le plus lent d'un axe doublé limite l'axe). La **course machine** vient de $130-$132 et la **plage de la broche** de $30-$31 (SETTING : AUTO / MANUAL pour chacune) ; le graphique la dessine en pointillés et montre en rouge ce qui en sort. **MM / INCH** change l'affichage et envoie aussi `G21` / `G20` à la machine dès qu'elle est au repos (et à chaque connexion), jamais pendant un programme. Touches de mode en colonne à gauche (ou à droite : MACHINE > SETTING > Touches de mode), comme les touches de mode d’une commande industrielle (page active en acier, bordure vanadium). Le bandeau du haut montre le logo, la page active au centre, l'état machine (couleur selon Idle / Run / Hold / Alarm) et l'unité. Les boutons sont en anglais ; les descriptions en anglais (par défaut) ou en français (SETTING).

| Page | Raccourci par défaut | Contenu |
|---|---|---|
| EDIT | Ctrl+1 | Éditeur du programme de MEMORY : numéros de ligne, couleurs, SAVE, SAVE AS, UNDO / REDO, FIND / REPLACE, aller à la ligne N, **CHECK** (ce que GRBL ne supporte pas). SAVE recharge le programme dans MEMORY. Lecture seule pendant qu'un programme roule. |
| MEMORY | Ctrl+2 | Vues PROGRAM, GRAPHICS et PROGRAM CHECK (programme + graphique + distance to go), progression, temps restant, reprise à la ligne N |
| MDI | Ctrl+3 | Petit programme exécuté par CYCLE START, historique, $$ $# $G $I $C, console, option GRAPHICS |
| JOG | Ctrl+4 | **POSITIONS** X / Y / Z : **OPERATOR** (position libre d'affichage : ZERO ou SET d'une valeur tapée, rien ne change dans la machine), **WORK** (repère pièce actif, réglé dans la page OFFSET), **MACHINE** ; ZERO RET ($H), UNLOCK ($X), NEXT TOOL ; manivelle et pavé de jog (pas, axe, CONTINUOUS) ; **GO TO** aux 4 coins de la machine (BACK / FRONT, LEFT / RIGHT) ou à la limite d'un axe (X−, X+, Y−, Y+, Z−, Z+) en G53 G0, Z monte d'abord, arrêt à une marge dans la course (2 mm, SETTING) ; il faut un homing depuis la connexion ; Z− demande une confirmation |
| OFFSET | Ctrl+5 | POSITIONS (OPERATOR ZERO / SET, WORK ZERO / SET avec G10 L20, MACHINE) ; G54 à G59 (G10 L2), PART ZERO SET (G10 L20), G28, G30, G92 |
| TOOL | Ctrl+6 | Table d'outils (diamètre, dents, matériau, H) et TOOL OFFSET MEASURE |
| VPS | Ctrl+7 | a) Probing (cycles de palpage en 2 passes). b) Toolpaths : gabarits qui génèrent du G-code pour GRBL (GENERATE TO MDI ; TO LIST PROG qui l'enregistre dans le dossier machine ; INSERT AT Ln (ligne du curseur) / INSERT BEFORE M30 qui l'ajoute au programme de MEMORY dans EDIT, sans son M30, puis SAVE) |
| LIST PROG | Ctrl+8 | **Seule entrée des programmes.** Dossier de la machine (`~/grbl-programmes`) : NEW, COPY IN / COPY OUT (clé USB), LOAD MEMORY, OPEN EDIT, RENAME, DELETE |
| MACHINE | Ctrl+9 | **CALIBRATION** : pas par mm moteur par moteur (axes à 1 ou 2 moteurs, comme gSender) et équerrage X/Y par 3 points (écart à corriger sur la largeur du portique). **MACROS** : M6, PROBE START et PROBE END modifiables ; macro M6 modifiable (variables {T} {H} {DESC} {TC_X} {TC_Y} {TC_Z} {SAFE_Z}, lignes SYNC / PROMPT / MSG, enregistrée dans `macros/m6.nc`) et aperçu des palpages. PARAMETERS : tous les `$` de la carte (axes 4-5 nommés par `$I`, réglages grblHAL) et vérification des valeurs (2 moteurs d'un axe différents, $21, $30...).  PARAMETERS ($$), SETTING (réglages du logiciel, langue, raccourcis), ALARMS, CURRENT COMMANDS |

## VPS : parcours
Gabarits : surfaçage (zigzag), poche rectangulaire (coin ou centre, rayon de coin), poche circulaire (entrée en hélice), contour rectangle et cercle (intérieur / extérieur), rainure A → B, perçage en grille et cercle de trous (simple ou débourrage).

- Paramètres communs : outil choisi dans TOOL (diamètre repris automatiquement), broche, avance, plongée, profondeur totale, passe en Z, Z sécuritaire, repère G54 à G59, avalant / opposition, mm / po.
- GRBL n'a ni G41/G42 ni cycles G81-G83 : tout est développé en G0/G1/G2/G3 et la compensation de rayon est calculée par le logiciel.
- Programme : entête commentée, `T M6`, `S M3`, parcours, `M5`, `M30`. Z0 = dessus de la pièce.
- Chaque gabarit montre un schéma coté et un aperçu du parcours ; « GENERATE TO MDI » (petit programme prêt pour CYCLE START dans MDI) ou « GENERATE + LOAD MEMORY ».

## Smoothieware
Une Smoothieboard (Smoothieware **version CNC**) se branche en **USB** (reconnue à son identifiant USB 1d50:6015 : pas d'attente de 6 s) ou en **Ethernet** (port **NETWORK (TCP)**, adresse `IP:23` ; reconnue à sa réponse à `version`). Le port **SIMULATION Smoothie** en simule une.

- Envoi ligne par ligne (`ok` avant la suivante), statut lu dans les deux formats (`<Idle|MPos:…|WPos:…|F:…>` et l'ancien `<Idle,MPos:…,WPos:…>`), `!!` (carte arrêtée) arrête le programme comme une alarme ; `$X` / `$H` / `$G` / `$#` / `G38.2` comme sur GRBL.
- **Correction d'avance (FEED)** envoyée en `M220 S…` (pas instantanée) ; corrections BROCHE et RAPIDES grisées (pas de corrections en temps réel sur Smoothieware).
- **Jog** : Smoothieware n'a pas de `$J=` ; le jog part en petits `G1` (0,12 s de mouvement chacun), le jog CONTINU « homme mort » s'arrête donc à quelques millimètres près au relâchement ; G90, unités et F sont remis ensuite.
- **MACHINE > PARAMETERS** : valeurs de config.txt (`config-get`) : pas/mm, vitesses max, accélération, déviation de jonction, course (min / max), broche, palpeur… chacune modifiable avec **SET** (`config-set`, écrit dans config.txt, appliqué au prochain **RESET BOARD**) ; **Autre clé** lit n'importe quelle clé. Ces valeurs servent aussi au temps estimé, à la course machine et à la plage de broche en AUTO, et à CALIBRATION (APPLY écrit `alpha_steps_per_mm`…).
- **Fichier config.txt** : tout le fichier dans un éditeur, sur la carte SD de la Smoothieboard montée par l'ordinateur en USB (SAVE garde l'ancien fichier dans `config.txt.bak`) ; si la carte n'est pas montée, copie en lecture seule lue par le port (`cat`).
- À vérifier sur une vraie carte : longueur d'outil (`G43.1`) et cycles de perçage envoyés comme pour GRBL 1.1 (cycles émulés).

## GRBL 1.1 et grblHAL
Au branchement, `$I` remplit les **capacités** du contrôleur : firmware, nombre d'axes, taille du tampon de réception (128 sur GRBL 1.1, souvent 1024 sur grblHAL), M6 natif, table d'outils, cycles de perçage, synchro broche. Les décisions se prennent sur ces capacités, jamais sur la version. Le port **SIMULATION grblHAL** simule un grblHAL (tampon de 1024, M6 natif).

Chaque ligne du programme est **traduite au moment de l'envoyer** : elle part telle quelle (natif) ou devient plusieurs lignes (émulé). Les émulations s'ajoutent dans le registre `FEATURES` de `core/translate.rs`.

- **Vérification au chargement** (et à chaque connexion) : les lignes impossibles avec ce contrôleur (ex. « G76 : nécessite grblHAL avec synchro broche ») bloquent CYCLE START et RESTART. Un bandeau rouge les liste ; toucher une ligne l'ouvre dans EDIT, surlignée en rouge. EDIT se revérifie après chaque modification.
- **COMMENT LINE** (EDIT) : `G76 …` devient `(G76 … — désactivé)`. **VIEW EMULATION** montre les lignes qui seraient envoyées pour la ligne sous le curseur, sans rien envoyer.
- **Filet** : si une ligne impossible arrive en cours d'usinage (MDI par exemple), FEED HOLD et alarme avant de l'envoyer.
- **Cycles de perçage** : sur GRBL 1.1, G73, G81, G82, G83, G85, G86 et G89 (plan G17) sont émulés en G0/G1/G4, un trou = une expansion visible dans SOUS-PROGRAMME. Cycle modal (lignes « X20 » jusqu'à G80 ou G0/G1/G2/G3), G98 (Z initial) / G99 (R), G91 avec L, dégagement G73/G83 de 0,25 mm (G21) ou 0,010 po (G20). Vérifié au chargement : Z sous R, Q > 0 (G73/G83), F défini, plan G17. G84 (taraudage), G87 et G88 restent bloqués. Sur grblHAL avec cycles natifs, les lignes partent telles quelles. La reprise sur une ligne de trou reconstruit le cycle et refait le trou au complet.
- **SOUS-PROGRAMME** (MEMORY) : panneau à droite du programme quand la ligne en cours est émulée (ligne en cours surlignée, progression 5/40), native étendue (« exécuté par le contrôleur ») ou pendant un changement d'outil / palpage. SINGLE BLOCK : un CYCLE START = une ligne émulée. La reprise repart toujours au début d'une ligne du programme.

## Axes rotatifs A, B, C
Jusqu'à 6 axes : X, Y, Z (linéaires) et A, B, C (rotatifs autour de X, Y, Z). Les axes viennent des capacités (`[AXS:n:lettres]`, `[OPT:…,n,…]`), jamais codés en dur ; un 2e moteur d'axe (grbl-Mega-5X `XYZXY`, MPCNC) n'est pas un axe. Une machine 3 axes fonctionne exactement comme avant.
- **Positions** (JOG, OFFSET) : seulement les axes présents ; A B C en **degrés**, jamais convertis avec G20. À 5-6 axes, deux colonnes (X Y Z | A B C) quand une seule ne tient pas ; hauteur des lignes et chiffres suivent la place restante.
- **Jog** : boutons d'axe de la manivelle en grille (3 axes = 1 colonne, 6 axes = 2), pavé de jog avec A en 5e colonne (4 axes) ou une rangée [A][B][C] [−][+] (5-6 axes). Pas des rotatifs 0,1 / 1 / 10 / 45 / 90°. Boutons d'axe et de jog d'au moins **15 mm**, espacés de 3 mm (densité de l'écran dans SETTING, 3,87 px/mm par défaut : on ajoute des rangées plutôt que de rapetisser).
- **Décalages** : G54 à G59 (et G59.1-3 sur grblHAL) avec tous les axes sur la même ligne ; un sélecteur d'axe en haut (X, Y, Z, A, B, C, XYZ, TOUS) et un seul bouton ZÉRO par ligne (G10 L20) au lieu d'un bouton par axe ; ZERO / SET de WORK pour chaque axe, G28 / G30 / G92 avec A B C.
- **SETTING** : par axe rotatif, **CONTINUOUS** (affichage modulo 360°) ou **LIMITED** par butées logicielles (min / max, degrés machine) : un jog ou un tour de manivelle au-delà est refusé, avec la raison.
- **Vérification** : un programme qui utilise A, B ou C alors que l'axe n'existe pas est **BLOQUÉ** avec la ligne et la raison (« Axe B absent sur ce contrôleur ») ; la même vérification arrête la ligne avant l'envoi. **G93** (temps inverse) part tel quel si le contrôleur le supporte, sinon bloqué avec la raison (Smoothieware).
- **Reprise** à la ligne N : A B C sont reconstruits aussi (positionnés au Z sûr, en G21, avant l'approche XY) ; le **retour de pause** remet A B C à leur angle de la pause.
- **Aperçu** : pas encore de vraie cinématique 5 axes : la vue 3D montre les valeurs A B C de la ligne et l'avertissement « aperçu 3D sans rotation ».
- **Simulateurs** : SIMULATION grblHAL 4 axes (XYZA), 5 axes (XYZAC) et 6 axes (XYZABC), avec `$I`, rapports d'état et `$#` réalistes.

## Exporter / importer les paramètres
MACHINE › SETTING › **EXPORT** écrit tous les paramètres du logiciel dans un seul fichier texte `vanadium-parametres-<date>.vanadium` (dossier des réglages), puis propose de le copier ailleurs (clé USB) : réglages et préférences (palpage, clavier, axes rotatifs, densité de l'écran), table d'outils, macros modifiées, données d'atelier (compteurs, usure, entretien) et les décalages G54 à G59.3 lus dans le contrôleur. **IMPORT** ouvre un fichier `.vanadium`, montre ce qu'il contient avec une case par partie, puis applique. Avant d'appliquer, les paramètres actuels sont copiés dans `avant-import-<date>.vanadium` (retour en arrière possible). Le port série, le dernier dossier et les dossiers qui n'existent pas sur cet ordinateur sont gardés. Les décalages sont écrits dans le contrôleur (G10 L2) seulement si la case est cochée et la machine connectée, à l'arrêt.

## Mode capture
`vanadium-nc --capture <dossier>` dessine chaque écran (JOG, OFFSET, CURRENT COMMANDS, MEMORY) en 3, 4, 5 et 6 axes, en 800x480, 1024x600, 1280x800 et 1920x1080, dans des fichiers PNG, hors écran (sans fenêtre ni carte graphique), branché sur les simulateurs. `rapport.txt` donne, pour chaque image, le contrôle de mise en page (dans la page, aucun bouton tactile sous 15 mm, 3 mm entre eux, aucun chevauchement) et le temps d'une image. Rien n'est écrit dans les réglages ni dans les données d'atelier. L'interface demande au moins 1260x740 : 800x480 et 1024x600 sont signalés, pas encore mis en page (ticket séparé).

## Fonctions d'une commande industrielle
| Fonction | Ici |
|---|---|
| SINGLE BLOCK | Une ligne à la fois ; CYCLE START pour la suivante (attend la fin du mouvement) |
| OPTION STOP | M01 devient M0 quand c'est actif ; sinon il est ignoré |
| BLOCK DELETE | Les lignes qui commencent par `/` sont sautées quand c'est actif |
| NEXT TOOL / M6 | Arrêt de la broche, va à la position de changement, attend CYCLE START, applique H |
| PALPAGE | Surface Z, arête X±/Y±, coin extérieur, centre d'alésage, centre de bossage (2 touches : rapide puis lente) |
| HANDLE JOG | Manivelle (tourner du doigt ou molette), pas .001 à 10 mm ou .0001 à 1 po ; jog CONTINU « homme mort » : bouge tant que le bouton est maintenu |
| SPINDLE / COOLANT | FWD (M3), REV (M4), STOP (M5), M8, M7, M9 |
| UNITÉS | Affichage en mm ou en pouces |

## Corrections (overrides)
AVANCE et BROCHE : −10 / 100 / +10 % (de 10 à 200 %, les limites de la carte, instantané). RAPIDES : 100 / 50 / 25 % par la carte, plus **5 %** fait par le logiciel : à partir des lignes pas encore envoyées, chaque rapide (G0, du programme ou envoyé directement comme les GO TO) part en G1 à 5 % de la vitesse max de l'axe le plus lent, puis `G0 F<avance du programme>` remet l'état du programme ; les rapides déjà dans la carte passent tout de suite à 25 % (son minimum) ; 25 / 50 / 100 l'arrêtent.

## Écran tactile
- Toucher un champ numérique ouvre un **pavé** (OK, ANNULER, + AJOUTER pour ajouter à la valeur actuelle). Une valeur ne change jamais par un glisser accidentel.
- MDI : clavier G-code à l'écran (lettres, chiffres, retour à la ligne, effacer).
- GRAPHIQUE : un doigt tourne, deux doigts zooment et déplacent, double-toucher recadre. Les vues 3D (MEMORY, PROGRAM CHECK, MDI, LIST PROG, VPS) montrent toute la course de la machine (boîte en pointillés) avec le parcours à sa vraie place ; **PART** zoome sur le parcours, **MACHINE** revient à toute la machine.
- Tout l'affichage peut être agrandi ou réduit avec Ctrl + / Ctrl − si l'écran est petit.

## Clavier (facultatif)
Aucune touche F. Tous les raccourcis se modifient dans MACHINE → SETTING (2 combinaisons par action, conflits signalés, DEFAULTS pour revenir aux valeurs de départ) ; l'option SHOW / HIDE écrit ou non le raccourci sur les boutons.

| Par défaut | Action |
|---|---|
| Ctrl + 1 à 9 | Onglets EDIT à MACHINE |
| Espace | FEED HOLD |
| Échap | RESET |
| Flèches, Page Haut / Bas | Jog X Y, jog Z (par pas, ou continu si CONTINUOUS est actif) |
| + / − | Pas de jog |
| X / Y / Z | Axe de la manivelle |
| C | CYCLE START |

<a id="securite"></a>
## ⚠️ Sécurité
- **Arrêt d'urgence matériel obligatoire** : un vrai bouton qui coupe l'alimentation des moteurs et de la broche, indépendant de l'ordinateur. RESET et FEED HOLD à l'écran ne le remplacent pas (un câble USB débranché, un ordinateur figé ou une carte plantée ne les entendent plus).
- **Tout nouveau programme, macro ou réglage se teste à vide** : outil levé, sans pièce, avance réduite (correction AVANCE), main près de l'arrêt d'urgence. La vérification au chargement et le simulateur ne voient pas tout (brides, étau, longueur d'outil fausse).
- **Fins de course et homing** : avec `$20` / `$21` (limites logicielles et matérielles) réglés, une erreur de programme s'arrête au bord de la course au lieu d'aller dans la butée.
- **Ne jamais laisser la machine tourner sans surveillance.** Lunettes, protection auditive, carter ou écran ; rien de lâche près de la broche.
- Le logiciel est fourni « tel quel », **sans garantie**, comme le dit la licence GPL-3.0 : tu restes responsable de ta machine et de ce qu'elle fait.

## Notes importantes
- **GRBL n'a pas de table d'outils.** Le programme garde la table et envoie `G43.1 Z<H>`. Après un reset, GRBL efface la correction ; le programme la réapplique dès que la machine est au repos (Idle).
- **Longueurs d'outils sans capteur :** descends chaque outil sur la même surface (cale ou papier), puis MESURE. Le premier outil mesuré sert de référence (H = 0). Fais le Z0 de la pièce avec un outil déjà mesuré.
- **Palpage :** il faut un palpeur branché sur l'entrée « probe » de GRBL. Teste d'abord à la main que l'écran PALPAGE affiche « DÉCLENCHÉ » quand tu touches la bille.
- **Vérification de course :** avant CYCLE START, l'étendue du programme est comparée à la course définie dans SETTING (ou lue dans $130-$132 en AUTO).
- **Bloc en cours et distance restante :** GRBL ne dit pas quelle ligne il exécute (il a une quinzaine de blocs d'avance). Le programme la retrouve d'après la position de l'outil sur le parcours ; la distance restante est calculée jusqu'à la fin de ce bloc.
- **Fin de programme :** elle est détectée quand la machine a vraiment fini de bouger, pas seulement quand la dernière ligne est envoyée.
- Les mouvements sont envoyés en mm (G21) pour les commandes internes, puis G20 est remis si le programme est en pouces.

## Licence
GPL-3.0-or-later : voir [LICENSE](LICENSE).
