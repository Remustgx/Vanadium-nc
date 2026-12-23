<!-- mots: mach3 rnr usb a720 rnrmotion carte axes xml profil moteurs ports pins -->
# Carte Mach3 USB (RNR)

⚠ **Expérimental** : essayé seulement avec le simulateur, jamais sur une vraie carte. Premier essai **moteurs coupés**, puis sans outil, la main sur un arrêt d'urgence **câblé qui coupe l'alimentation des moteurs**.

Pour les cartes USB vendues avec Mach3 et le plugin `RnRMotion.dll` (USB `a720:f803`). La carte ne garde aucun réglage et ne connaît pas le G-code : c'est VANADIUM qui calcule tous les mouvements. Mach3 doit être fermé.

## Première connexion

1. Branche la carte, choisis le port **MACH3 USB (RNR)**, puis CONNECT. Sous Linux, AUTORISER la première fois. Sans carte : **SIMULATION Mach3 USB**.
2. Ouvre MACHINE › PARAMETERS. **IMPORT MACH3** convertit le profil `.xml` du dossier de Mach3 (souvent `C:\Mach3\Mach3Mill.xml`) : axes, vitesses, accélérations, courses, entrées, sorties, broche. Sans profil, remplis la page à la main. La page marche aussi sans la carte. Des réglages enregistrés en simulation restent à vérifier et à ENREGISTRER avec la vraie carte.
3. Vérifie chaque valeur (celles qui changent sont encadrées en jaune), puis **ENREGISTRER**. Avant ça, aucun mouvement n'est accepté.
4. Moteurs coupés, appuie sur chaque capteur et sur l'arrêt d'urgence : l'onglet **INPUTS** ou la page [DIAGNOSTIC](diagnostic.md) doit les montrer.
5. Moteurs en marche, fais un jog de 1 mm par axe : le sens et la distance doivent être justes. Ensuite seulement, ZERO RET.

## Les quatre onglets

**MOTORS + S-CURVE** : voir [MOTORS](moteurs.md).

### INPUTS : les entrées

![L'onglet INPUTS](../img/fr-inputs.png)

1. Les entrées **actives maintenant**. Appuie sur chaque capteur pour le voir apparaître.
2. L'entrée du capteur de **homing** de chaque axe. Trois axes peuvent partager la même entrée.
3. Le capteur de **limite +**, si tu en as un.
4. Le capteur de **limite −**.
5. Le **palpeur**.
6. L'**arrêt d'urgence**.

**Actif bas** : coche-le si l'entrée est active alors que personne ne touche au capteur.

### OUTPUTS + SPINDLE : les sorties et la broche

![L'onglet OUTPUTS + SPINDLE](../img/fr-outputs.png)

1. La sortie qui **démarre la broche**. M4 sert à tourner à l'envers.
2. **Arrosage** et **brouillard**.
3. **0-10 V / PWM** : la vitesse se règle par la borne AVI. **ON / OFF** : la broche démarre et s'arrête seulement.
4. La vitesse à **100 %** : celle de ta broche à 10 V.

⚠ Avant de brancher le variateur, mesure la borne AVI au multimètre : 0 V à l'arrêt, environ 5 V à la moitié, 10 V au maximum.

### HOMING + LIMITS : le homing et les limites

![L'onglet HOMING + LIMITS](../img/fr-homing.png)

1. De quel **côté** est le capteur : X − ou X +, axe par axe.
2. L'entrée choisie dans INPUTS.
3. La **vitesse de recherche**, puis la vitesse lente de mesure. Commence bas.
4. Le **recul** après le capteur.

Si l'axe s'éloigne du capteur : arrête tout, puis change son côté. Si le JOG part aussi à l'envers, change plutôt **Sens inversé** dans MOTORS.

## Avec ou sans capteurs de fin de course

- **Sans capteur** : laisse « — » dans la colonne Homing. Aucun homing n'est demandé et la machine n'est pas bloquée à la connexion. ⚠ Rien n'arrête un axe au bout de sa course, et la position machine repart de zéro à chaque mise sous tension : refais le zéro pièce.
- **Quand tu poses les capteurs** : choisis leur entrée (IN…) et le sens du homing, ENREGISTRER, puis ZERO RET. Tu peux équiper un axe à la fois.
- « Refuser les programmes hors course » n'agit que sur les axes qui ont un capteur, après le homing.

## Sauvegarder, changer d'ordinateur

- **EXPORT** copie la machine dans un fichier `.vcnc`, à garder sur une clé USB. **IMPORT** la reprend.
- MACHINE › SETTING › **EXPORT** (fichier `.vanadium`) contient aussi la machine, avec tout le reste : outils, macros, préférences.
- Les zéros pièce ne sont pas dans le fichier `.vcnc`.

## S-curve (accélération progressive)

Dans l'onglet MOTORS + S-CURVE : **TRAPEZOID** ou **S-CURVE**, avec une rampe jusqu'à 500 ms. Le dessin et la méthode sont dans [MOTORS](moteurs.md#trapèze-ou-s-curve-).

- Le trajet et la vitesse dans les coins ne changent pas. Le programme dure un peu plus longtemps.
- ⚠ FEED HOLD s'arrête un peu plus loin. L'arrêt d'urgence et RESET ne sont pas adoucis.
- Règle d'abord vitesses et accélérations en TRAPEZOID, puis passe en S-CURVE.

## Sécurité

⚠ La carte ne surveille pas l'ordinateur : s'il plante, la broche peut continuer à tourner. RESET passe par l'USB, il ne remplace pas l'arrêt d'urgence câblé.

L'ordinateur doit rester éveillé pendant un programme : désactive la mise en veille.

## Limites

- Axes X, Y, Z et A ; moteurs dans l'ordre X, Y, Z, A. Pas de homing de A.
- Certaines cartes gardent la position qu'on leur donne, d'autres l'ignorent et repartent de 0 après un RESET. VANADIUM NC suit la position lui-même dans les deux cas. Si les compteurs ne se stabilisent pas : ALARM 91, refais ZERO RET.
- La réaction exacte de la carte aux capteurs de limite n'est pas confirmée.
- Pas les autres cartes Mach3 (Ethernet, port parallèle, autre plugin).
- Pas de THC plasma ni de filetage au tour avec cette carte.

Mach3 est une marque de son propriétaire. VANADIUM NC n'est ni affilié à Mach3 ni approuvé par lui : le nom sert seulement à dire quelles cartes marchent.

Le protocole de la carte vient du projet libre GRBL2MACH (`github.com/manuprendlair/GRBL2MACH`). Les notes du projet libre BreakoutCNC (`github.com/rolanddd-hu/BreakoutCNC`) servent à comparer. Merci à leurs auteurs.

Voir aussi : [MACHINE](ecran-machine.md), [Alarmes](alarmes.md), [Sécurité](securite.md).
