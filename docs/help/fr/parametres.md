<!-- mots: parametre parametres $ $0 $1 $5 $6 $10 $11 $13 $20 $21 $22 $23 $27 $30 $31 $32 $100 $110 $120 $130 grbl carte reglage inverser direction fin de course -->
# Paramètres $ : les réglages de la carte

MACHINE › **PARAMETERS**. Ces réglages sont **dans la carte GRBL**. Ils la suivent si tu changes d'ordinateur.

![La page PARAMETERS](../img/fr-params.png)

1. **GRBL $$** : la liste complète.
2. **MOTORS** : pas, vitesse et accélération, avec la courbe. Voir [MOTORS](moteurs.md).
3. **READ** relit la carte.
4. **ÉCRIRE (n)** envoie les n valeurs changées, **CANCEL** les oublie.
5. **EXPORT** : une copie dans un fichier. **Fais-le avant de changer quoi que ce soit.**
6. **SANS / AVEC** capteurs de fin de course : règle $20, $21 et $22 d'un coup.
7. Les réglages, un par ligne.

⚠ ÉCRIRE part sans confirmation. Change **une chose à la fois**, puis essaie.

## « J'ai ce problème »

| Ce que tu vois | Regarde |
|---|---|
| Un axe part à l'envers | $3 : coche cet axe |
| Le homing va du mauvais côté | $23 : change cet axe |
| La pièce n'a pas la bonne taille | $100, $101, $102 (pas par mm) |
| Le moteur siffle ou perd des pas | $110 à $122 : baisse |
| Alarme dès la mise sous tension | $5, ou un capteur coincé : [DIAGNOSTIC](diagnostic.md) |
| Le palpeur est toujours déclenché | $6 |
| error:5 quand tu fais ZERO RET | $22 est à 0 |
| ALARM:8 au homing | $27 : augmente |
| La broche tourne trop vite ou trop lentement | $30 : la vitesse à pleine puissance |

## Signaux des moteurs

| $ | Rôle | Conseil |
|---|---|---|
| $0 | Durée d'une impulsion de pas | 10 µs convient presque toujours |
| $1 | Délai avant de couper les moteurs | 255 = toujours tenus : Z ne tombe pas |
| $2 | Inverser le signal de pas | rarement utile |
| $3 | Inverser le sens d'un axe | coche l'axe qui part à l'envers |
| $4 | Inverser l'activation des pilotes | si les moteurs restent mous |
| $5 | Inverser les fins de course | selon le câblage |
| $6 | Inverser le palpeur | selon le câblage |

## Trajectoire et rapports

| $ | Rôle | Conseil |
|---|---|---|
| $10 | Ce que la carte raconte | laisse la valeur en place |
| $11 | Vitesse dans les coins | 0.01 ; plus grand = plus vite, coins moins nets |
| $12 | Précision des arcs | 0.002 |
| $13 | Rapports en pouces | laisse à **0** |

## Limites et homing

| $ | Rôle | Conseil |
|---|---|---|
| $20 | Refuser d'aller hors course | 1, si le homing est actif |
| $21 | S'arrêter sur un capteur touché | 1, avec des câbles propres |
| $22 | Homing | 1, si tu as des capteurs |
| $23 | Côté du homing | coché = vers le négatif |
| $24 | Vitesse lente, pour la précision | 25 à 50 mm/min |
| $25 | Vitesse de recherche | commence bas : 500 mm/min |
| $26 | Anti-rebond des capteurs | 25 ms |
| $27 | Recul après le capteur | 1 à 3 mm |

## Broche

| $ | Rôle | Conseil |
|---|---|---|
| $30 | Vitesse à 100 % | la vraie vitesse max de ta broche |
| $31 | Vitesse minimale | 0, ou le minimum de la broche |
| $32 | Mode laser | **0** pour une fraiseuse |

## Axes X, Y, Z

| $ | Rôle |
|---|---|
| $100 à $102 | Pas par mm : mesure avec [CALIBRATION](ecran-machine.md#calibration) |
| $110 à $112 | Vitesse max, en mm/min |
| $120 à $122 | Accélération, en mm/s² |
| $130 à $132 | Course de la machine, en mm |

**grblHAL** a beaucoup d'autres réglages : la page montre leur nom donné par la carte. **FluidNC** n'a pas de numéros : voir [MACHINE](ecran-machine.md#parameters). **Carte Mach3** : voir [Carte Mach3 USB](type-mach3.md).

Voir aussi : [SETTING](reglages.md), [Commandes $](commandes.md), [Alarmes](alarmes.md).
