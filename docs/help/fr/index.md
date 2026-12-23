<!-- mots: aide accueil sommaire -->
# Aide VANADIUM NC

Appuie sur **HELP** sur n'importe quel écran : l'aide s'ouvre sur cet écran. Dans **EDIT** et **MEMORY**, HELP ouvre la fiche du code de la ligne du curseur (G83, M6…). Cherche un code ou un mot dans le champ en haut : « 83 », « G83 » ou « débourrage » trouvent G83.

## Commencer

- [Ta première pièce, pas à pas](demarrage.md)
- [Lire l'écran](interface.md) : les couleurs, les boutons

## Je veux…

| Je veux… | Fiche |
|---|---|
| Dire où est la pièce | [Faire le zéro pièce](ecran-offset.md#faire-le-zéro-pièce) |
| Mesurer mes outils | [Mesurer les outils](ecran-tool.md#mesurer-les-outils) |
| Essayer sans couper | [DRY RUN](ecran-memory.md#dry-run--essayer-en-lair) |
| Reprendre après un arrêt | [Reprendre au milieu](ecran-memory.md#reprendre-au-milieu) |
| Sortir d'une alarme | [Alarmes et erreurs](alarmes.md#sortir-dune-alarme) |
| Régler mes moteurs | [MOTORS](moteurs.md#trouver-la-bonne-vitesse) |
| Savoir pourquoi un capteur ne répond pas | [DIAGNOSTIC](diagnostic.md#vérifier-un-capteur) |

**Imprimer l'aide :** le bouton **PDF**, en haut de cette fenêtre, met toutes les fiches dans un seul fichier.

## Écrans

- [MEMORY](ecran-memory.md) : lancer, suivre et reprendre un programme
- [EDIT](ecran-edit.md) : écrire et vérifier un programme
- [MDI](ecran-mdi.md) : quelques lignes à la main
- [JOG](ecran-jog.md) : déplacer la machine, manivelle, ZERO RET
- [OFFSET](ecran-offset.md) : zéros pièce G54 à G59
- [TOOL](ecran-tool.md) : table d'outils, longueurs, usure
- [VPS](ecran-vps.md) : palpage et parcours sans écrire de G-code
- [WORK PLAN](vps-plan.md) : toute une pièce en un programme, avec la simulation
- [VPS : les 14 gabarits](vps-parcours.md) : poche, contour, trous, gravure, dessin DXF/SVG, cote par cote
- [LIST PROG](ecran-listprog.md) : programmes de la machine, copie USB
- [MACHINE](ecran-machine.md) : réglages, historique, macros, calibration, entretien

## Régler la machine

- [SETTING](reglages.md) : les réglages du logiciel, un par un
- [Paramètres $](parametres.md) : les réglages de la carte, et « j'ai ce problème »
- [MOTORS](moteurs.md) : pas par mm, vitesse, accélération, S-curve
- [DIAGNOSTIC](diagnostic.md) : tester les entrées et les sorties

## Types de machine (expérimental)

- [Plasma](type-plasma.md) : torche, perçage, hauteur (THC)
- [Tour](type-tour.md) : X en diamètre, filetage
- [Changeur d'outils](type-atc.md) : RapidChange sur FluidNC
- [Carte Mach3 USB](type-mach3.md) : branchement, réglage des axes, profil de Mach3

## Sécurité et commandes

- [Sécurité](securite.md) : arrêter, limites, premier essai, ce que VANADIUM ne protège pas
- [Commandes $ et corrections](commandes.md) : $H, $X, $$, FEED HOLD, AVANCE %, RAPIDES %

## Quand ça va mal

- [Alarmes et erreurs](alarmes.md) : ALARM:1, error:33… ce que ça veut dire et quoi faire
- Danger : le bouton **E-STOP** de la machine d'abord. Voir [Sécurité](securite.md).
- **FEED HOLD** arrête les axes. Une fois arrêté, tu peux jogger ; CYCLE START revient au point d'arrêt et reprend.
- **RESET** arrête tout et annule le programme.

## Codes G

Les codes que GRBL, grblHAL ou FluidNC exécutent, et ceux que VANADIUM **émule** (traduits avant l'envoi). Chaque fiche a un tableau **Support** par contrôleur.

### Mouvements

| Code | Rôle |
|---|---|
| [G0](g00.md) | Déplacement rapide |
| [G1](g01.md) | Avance en ligne droite |
| [G2 / G3](g02.md) | Arc horaire / antihoraire |
| [G4](g04.md) | Temporisation |
| [G5 / G5.1](g05.md) | Splines (grblHAL) |
| [G38.2 … G38.5](g38.md) | Palpage |

### Plans, unités, distances, avance

| Code | Rôle |
|---|---|
| [G17 / G18 / G19](g17.md) | Plan XY / XZ / YZ |
| [G20 / G21](g20.md) | Pouces / millimètres |
| [G90 / G91 / G91.1](g90.md) | Absolu / relatif, centres d'arc |
| [G93 / G94 / G95](g93.md) | Temps inverse / par minute / par tour |
| [G61](g61.md) | Arrêt exact |

### Repères et positions

| Code | Rôle |
|---|---|
| [G10](g10.md) | Écrire un repère ou un outil (L1 L2 L10 L11 L20) |
| [G28 / G30](g28.md) | Positions enregistrées |
| [G53](g53.md) | Coordonnées machine |
| [G54 … G59.3](g54.md) | Repères pièce |
| [G92 / G92.1](g92.md) | Décalage temporaire |
| [G50 / G51](g50.md) | Mise à l'échelle (grblHAL) |

### Outil

| Code | Rôle |
|---|---|
| [G40 / G41 / G42](g40.md) | Compensation de rayon (émulée) |
| [G43 / G43.1 / G43.2 / G49](g43.md) | Longueur d'outil |

### Cycles de perçage

| Code | Rôle |
|---|---|
| [G73](g73.md) | Brise-copeaux |
| [G81](g81.md) | Perçage simple |
| [G82](g82.md) | Perçage avec temporisation |
| [G83](g83.md) | Perçage avec débourrage |
| [G85 / G86 / G89](g85.md) | Alésage |
| [G80](g80.md) | Fin de cycle |
| [G98 / G99](g98.md) | Remontée entre les trous |

### Tour (grblHAL)

| Code | Rôle |
|---|---|
| [G7 / G8](g07.md) | X en diamètre / rayon |
| [G33 / G76](g33.md) | Filetage |
| [G96 / G97](g96.md) | Vitesse de coupe constante |

### Spécial

| Code | Rôle |
|---|---|
| [G47](g47.md) | Gravure de texte (émulée) |
| [G65 / G66 / G67](g65.md) | Appel de macro (grblHAL) |
| [Codes non supportés](non-supportes.md) | G84, G12, G68, G52, G64… et quoi faire à la place |

## Codes M

| Code | Rôle |
|---|---|
| [M0 / M1 / M60](m00.md) | Arrêts programmés |
| [M2 / M30](m02.md) | Fin de programme |
| [M3 / M4 / M5](m03.md) | Broche horaire / antihoraire / arrêt |
| [M6](m06.md) | Changement d'outil |
| [M7 / M8 / M9](m07.md) | Arrosage |
| [M48 … M53, M56](m48.md) | Corrections, parking |
| [M61](m61.md) | Déclarer l'outil en place |
| [M62 … M68](m62.md) | Entrées / sorties |
| [M70 … M73](m70.md) | Sauver / rétablir l'état modal |
| [M98 / M99](m98.md) | Sous-programmes |
| [M100 … M199](m100.md) | Macros VANADIUM |

---
*GRBL ne connaît pas tous les codes d'une Haas : VANADIUM en émule une partie (cycles de perçage, M6, compensation…). Chaque fiche dit ce qui se passe vraiment sur ta carte.*
