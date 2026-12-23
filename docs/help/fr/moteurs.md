<!-- mots: moteur moteurs pas par mm acceleration vitesse s-curve scurve trapeze jerk rampe reglage vibration decroche perd des pas khz frequence -->
# MOTORS : régler les moteurs

MACHINE › PARAMETERS › **MOTORS** (GRBL) ou **MOTORS + S-CURVE** (carte Mach3).

![La page des moteurs](../img/fr-motors.png)

1. L'onglet des moteurs.
2. L'**axe** réglé.
3. **Copier** ses pas, sa vitesse et son accélération vers un autre axe.
4. **Pas par mm**, vitesse max, accélération.
5. **TRAPEZOID** ou **S-CURVE**, et la rampe progressive en ms.
6. Le **maximum de la carte** avec ces réglages. Ce n'est pas la limite du moteur : il peut décrocher bien avant.
7. La **courbe** d'un déplacement d'essai. Ligne rouge : la limite de la carte.
8. **ENREGISTRER** (Mach3) ou **ÉCRIRE** (GRBL). Avant, rien ne change.

## Les trois réglages

- **Pas par mm** : combien d'impulsions pour avancer de 1 mm. Faux, la pièce n'a pas la bonne taille.
- **Vitesse max** : trop haute, le moteur siffle et s'arrête.
- **Accélération** : trop haute, le moteur perd des pas au démarrage. Trop basse, la machine traîne et marque les coins.

Calcul des pas par mm : **pas du moteur par tour × micropas ÷ avance par tour**. Exemple : 200 × 16 ÷ 5 mm = **640**. Vérifie ensuite avec une règle, page [CALIBRATION](ecran-machine.md#calibration).

## Trouver la bonne vitesse

1. Règle les pas par mm d'abord.
2. Mets une vitesse et une accélération basses : 1000 mm/min et 100 mm/s².
3. Fais des allers-retours en JOG, sans outil. Reviens au départ : la position doit être exacte.
4. Monte la **vitesse** par petits pas. Quand le moteur décroche, reviens 30 % plus bas.
5. Fais pareil avec l'**accélération**.
6. Copie vers les autres axes, puis refais l'essai sur chacun : Z est plus lourd.

## Trapèze ou S-curve ?

![En trapèze l'accélération arrive d'un coup, en S-curve elle arrive en douceur](../img/fr-rampes.png)

- **TRAPEZOID** : le plus court. C'est ce que fait GRBL 1.1.
- **S-CURVE** : la machine part et freine en douceur. Moins de chocs, plus de temps.
- **Rampe progressive** : le temps que met l'accélération à arriver. Commence à 50 ms, monte jusqu'à ce que la machine soit calme. Maximum 500 ms.
- ⚠ Avec une longue rampe, FEED HOLD s'arrête **plus loin** : la page donne la distance.

| Carte | S-curve |
|---|---|
| Mach3 USB | faite par VANADIUM, une rampe pour tous les axes |
| grblHAL | dans la carte si elle a le réglage de jerk, axe par axe |
| GRBL 1.1, FluidNC | trapèze seulement |

Voir aussi : [Paramètres $](parametres.md), [Carte Mach3 USB](type-mach3.md).
