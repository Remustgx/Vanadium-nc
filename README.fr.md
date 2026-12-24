<p align="center"><img src="assets/vanadium-bandeau-sombre.png" alt="VANADIUM NC"></p>

<p align="center"><b>La commande d'un centre d'usinage industriel, pour ta machine GRBL.</b><br>
Écran tactile · Windows, Linux, Raspberry Pi, macOS · libre et gratuit</p>

<p align="center">
<a href="https://github.com/Remustgx/Vanadium-nc/releases/latest"><img src="https://img.shields.io/github/v/release/Remustgx/Vanadium-nc?label=version&color=2f7fb8" alt="Dernière version"></a>
<a href="https://github.com/Remustgx/Vanadium-nc/actions/workflows/tests.yml"><img src="https://github.com/Remustgx/Vanadium-nc/actions/workflows/tests.yml/badge.svg?branch=main" alt="Tests"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-4c566a" alt="Licence GPL-3.0"></a>
</p>

<p align="center"><a href="#telechargement"><b>Télécharger</b></a> · <a href="#cartes">Cartes</a> · <a href="docs/GUIDE.fr.md">Guide</a> · <a href="#securite">Sécurité</a> · <a href="README.md">🇬🇧 English version</a></p>

![VANADIUM NC : démarrage, jog, éditeur, parcours, programme en marche, outils, moteurs et diagnostic](docs/screenshots/tour.gif)

> [!WARNING]
> **BÊTA. VANADIUM NC fait bouger une vraie machine qui coupe.** Il n'a pas encore été testé sur toutes les machines et il est fourni **sans aucune garantie**. Essaie chaque programme **à vide** d'abord (outil levé, sans pièce), garde un **arrêt d'urgence matériel** à portée de main et ne laisse jamais la machine sans surveillance. Voir [Sécurité](#securite).

## Pourquoi VANADIUM NC
- **L'état de la machine se voit de loin.** Bleu prêt, vert en marche, jaune en pause, violet jog et homing, rouge alarme.
- **Fait pour les doigts.** Grosses touches, pavé numérique à l'écran, manivelle qui se tourne à l'écran, aucune touche F.
- **Les programmes sont vérifiés avant de couper.** Les lignes que la carte ne sait pas faire sont listées et bloquent CYCLE START.
- **Les cycles de perçage sur un simple GRBL.** G73 et G81 à G89 sont traduits pour les cartes qui ne les ont pas (sauf le taraudage et G87 / G88).
- **S'essaie sans machine.** Des simulateurs sont intégrés : lance le programme, choisis SIMULATION, puis CONNECT.

## À quoi ça ressemble
| Lancer un programme | Préparer un parcours |
|---|---|
| ![Page MEMORY pendant un programme](docs/screenshots/run.png) | ![Page VPS avec une poche](docs/screenshots/vps.png) |
| Parcours suivi en direct, distance restante, temps restant, reprise à une ligne | Poches, contours, surfaçage, perçage, gravure, import DXF / SVG, cycles de palpage |
| **Voir la pièce avant de la couper** | **Donner les longueurs des outils** |
| ![Plan d'usinage avec la simulation 3D et le porte-outil](docs/screenshots/plan.png) | ![Page TOOL](docs/screenshots/tool.png) |
| Plusieurs opérations et outils, un seul programme, simulation 3D avec porte-outil ER et alerte de collision | Longueur des goujures et sortie de l'outil, pour vérifier le porte-outil |
| **Régler les moteurs** | **Trouver un problème de câblage** |
| ![Page des moteurs avec ses courbes](docs/screenshots/motors.png) | ![Page DIAGNOSTIC](docs/screenshots/diagnostic.png) |
| Pas/mm, vitesse, accélération, avec les courbes et le maximum de la carte quand il est connu | Entrées en direct, sorties activées à la main, état de la carte |

<details>
<summary><b>Les autres pages</b> : démarrage, JOG, EDIT, MDI, OFFSET, PROGRAM CHECK</summary>

![Démarrage](docs/screenshots/start.png)
![JOG](docs/screenshots/jog.png)
![EDIT](docs/screenshots/edit.png)
![MDI](docs/screenshots/mdi.png)
![OFFSET](docs/screenshots/offset.png)
![PROGRAM CHECK](docs/screenshots/check.png)
</details>

Aussi dedans : table d'outils et macro M6, durée de vie des outils, jusqu'à 6 axes (A, B, C), repères G54 à G59, réchauffement machine, calibration des pas/mm et de l'équerrage, **HELP** sur chaque code G / M et chaque alarme, français et anglais.

**Expérimental, jamais essayé sur une vraie machine :** table plasma, tour avec filetage, changeur d'outils RapidChange (FluidNC), cartes Mach3 USB.

<a id="telechargement"></a>
## ⬇ Téléchargement (dernière version)
| Système | Installeur (raccourci dans le menu, désinstallation) | Sans installation |
|---|---|---|
| 🪟 Windows 10 / 11 | [vanadium-nc-windows-x86_64-setup.exe](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64-setup.exe) | [.zip](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-windows-x86_64.zip) |
| 🐧 PC Linux (Ubuntu, Debian) | [vanadium-nc_amd64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_amd64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-x86_64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-x86_64.tar.gz) |
| 🍓 Raspberry Pi 4 / 5 (système 64 bits) | [vanadium-nc_arm64.deb](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc_arm64.deb) · [AppImage](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/VANADIUM_NC-aarch64.AppImage) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-linux-arm64-raspberry-pi.tar.gz) |
| 🍎 macOS **11 (Big Sur) ou plus récent** (Apple Silicon et Intel) | [vanadium-nc-macos-universal.dmg](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.dmg) | [.tar.gz](https://github.com/Remustgx/Vanadium-nc/releases/latest/download/vanadium-nc-macos-universal.tar.gz) |
| 🌐 Aperçu web (simulateurs seulement, sans fichiers) | [▶ ouvrir dans le navigateur](https://remustgx.github.io/Vanadium-nc/) | — |

Toutes les versions : [Releases](https://github.com/Remustgx/Vanadium-nc/releases). Le programme n'est pas signé : Windows et macOS demandent une confirmation la première fois. Détails d'installation et compilation : [guide](docs/GUIDE.fr.md#téléchargement).

<a id="cartes"></a>
## 🧪 Teste ta carte et dis-nous si ça fonctionne !
VANADIUM NC parle à beaucoup de cartes (GRBL 1.1, grblHAL, grbl-Mega-5X, Grbl_ESP32, FluidNC), mais une seule machine réelle l'a essayé pour l'instant. **Ton essai aide tout le monde** : même un simple « ça marche » est précieux. Liste des essais à faire : [docs/ESSAIS.md](docs/ESSAIS.md).

1. Branche ta carte, fais CONNECT puis ZERO RET (homing, le bouton qui clignote à côté du logo), essaie le jog et un petit programme **à vide** (outil levé, sans pièce).
2. Dis-nous le résultat : **[✍️ envoyer un rapport de carte](https://github.com/Remustgx/Vanadium-nc/issues/new?title=%5BCarte%5D%20&body=%2A%2ACarte%2A%2A%20%28ex.%20Arduino%20Mega%202560%2C%20BTT%20SKR%2C%20ESP32%E2%80%A6%29%20%3A%0A%0A%2A%2AFirmware%20et%20version%2A%2A%20%28ligne%20%C2%AB%20%5BContr%C3%B4leur%20%3A%20%E2%80%A6%5D%20%C2%BB%20de%20la%20console%20au%20branchement%29%20%3A%0A%0A%2A%2AMachine%2A%2A%20%28ex.%20MPCNC%2C%203018%2C%20fraiseuse%20maison%29%20et%20nombre%20d%27axes%20%3A%0A%0A%2A%2ASyst%C3%A8me%2A%2A%20%28Windows%2C%20Ubuntu%2C%20Raspberry%20Pi%2C%20macOS%29%20%3A%0A%0A%2A%2ACe%20qui%20a%20%C3%A9t%C3%A9%20essay%C3%A9%2A%2A%20%28cocher%29%20%3A%0A-%20%5B%20%5D%20Connexion%20et%20POWER%20UP%20%28homing%29%0A-%20%5B%20%5D%20Jog%20%28pav%C3%A9%2C%20manivelle%29%0A-%20%5B%20%5D%20Programme%20dans%20MEMORY%20jusqu%27au%20M30%0A-%20%5B%20%5D%20Palpage%0A-%20%5B%20%5D%20Changement%20d%27outil%20%28M6%29%0A-%20%5B%20%5D%20Axes%20A%20/%20B%20/%20C%0A%0A%2A%2AR%C3%A9sultat%2A%2A%20%3A%20%E2%9C%85%20tout%20fonctionne%20/%20%E2%9A%A0%EF%B8%8F%20fonctionne%20avec%20des%20remarques%20/%20%E2%9D%8C%20ne%20fonctionne%20pas%0A%0A%2A%2ARemarques%2A%2A%20%3A%0A)** (formulaire prérempli), ou dans l'appli **🐞 REPORT → REQUEST** (la version, le firmware et le système sont ajoutés tout seuls).
3. Ça ne marche pas ? **🐞 REPORT → BUG**, avec les 40 dernières lignes de la console.

| Carte · firmware | Machine | Résultat |
|---|---|---|
| Arduino Mega 2560 · grbl-Mega-5X (XYZXY) | MPCNC de l'auteur | ✅ utilisée tous les jours |
| Arduino Uno / Nano · GRBL 1.1 | — | 🧪 à tester par vous, j'attends votre retour |
| grblHAL (Teensy, STM32, ESP32…), 3 à 6 axes | — | 🧪 à tester par vous, j'attends votre retour |
| Grbl_ESP32 · FluidNC | — | 🧪 à tester par vous, j'attends votre retour |
| Carte Mach3 USB (RNR, `a720:f803`), **bêta** | — | 🧪 simulateur seulement pour l'instant, j'attends votre retour |

Chaque rapport « ça fonctionne » ajoute une ligne à ce tableau.

<a id="securite"></a>
## ⚠️ Sécurité
- **Arrêt d'urgence matériel obligatoire** : un vrai bouton qui coupe l'alimentation des moteurs et de la broche, indépendant de l'ordinateur. RESET et FEED HOLD à l'écran ne le remplacent pas (un câble USB débranché, un ordinateur figé ou une carte plantée ne les entendent plus).
- **Tout nouveau programme, macro ou réglage se teste à vide** : outil levé, sans pièce, avance réduite (correction AVANCE), main près de l'arrêt d'urgence. La vérification au chargement et le simulateur ne voient pas tout (brides, étau, longueur d'outil fausse).
- **Fins de course et homing** : avec `$20` / `$21` (limites logicielles et matérielles) réglés, une erreur de programme s'arrête au bord de la course au lieu d'aller dans la butée.
- **Ne jamais laisser la machine tourner sans surveillance.** Lunettes, protection auditive, carter ou écran ; rien de lâche près de la broche.
- Le logiciel est fourni « tel quel », **sans garantie**, comme le dit la licence GPL-3.0 : tu restes responsable de ta machine et de ce qu'elle fait.


## Plus
- [Guide de référence](docs/GUIDE.fr.md) : chaque page, les réglages, le clavier, l'organisation du code.
- [Liste des essais](docs/ESSAIS.md).
- Un bug ou une idée : bouton **REPORT** dans le programme, ou les [Issues](https://github.com/Remustgx/Vanadium-nc/issues).

GPL-3.0-or-later, voir [LICENSE](LICENSE).

La prise en charge de la carte USB Mach3 est inspirée de deux projets libres, merci à leurs auteurs :

- [GRBL2MACH](https://github.com/manuprendlair/GRBL2MACH) (GPL-3.0-or-later) : le protocole USB et la façon de piloter la carte en viennent, réécrits en Rust.
- [BreakoutCNC](https://github.com/rolanddd-hu/BreakoutCNC) (GPL-3.0) : ses notes et ses mesures sur la même carte, pour comparer. Aucun code n'a été copié.
