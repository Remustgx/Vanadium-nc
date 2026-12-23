<!-- mots: securite arret urgence e-stop estop danger hold reset homing limites fin de course deblocage dry run single block palpage collision porte protection -->
# Sécurité

**VANADIUM n'est pas un arrêt d'urgence.** FEED HOLD et RESET sont des messages envoyés par le câble ou le réseau : si l'ordinateur fige ou si la liaison coupe, ils ne partent pas. Il faut un vrai bouton **E-STOP** câblé sur la machine, à portée de main.

## Arrêter

![Ce que font E-STOP, FEED HOLD et RESET](../img/fr-arrets.png)

| Situation | Quoi faire |
|---|---|
| Danger, ou l'écran ne répond plus | **E-STOP** de la machine |
| Arrêter les axes et pouvoir reprendre | **FEED HOLD** |
| Tout annuler | **RESET** |

- **FEED HOLD** arrête les axes. VANADIUM n'arrête **pas** la broche : elle peut continuer à tourner.
- **RESET** vide la carte et annule le programme. Pendant un mouvement, il cause souvent [ALARM:3](alarmes.md#alarm3--reset-pendant-un-mouvement) : refais ZERO RET.
- **Débrancher le câble n'arrête rien** : les lignes déjà dans la carte peuvent encore s'exécuter.
- Fermer VANADIUM, DISCONNECT et UPDATE sont refusés tant que la machine travaille, ou que la broche ou l'arrosage est en marche.

## Pièges à connaître

- **Clavier** : avec une fenêtre de confirmation ou le pavé numérique ouvert, Espace n'envoie pas FEED HOLD et Échap n'envoie pas RESET. Pendant la saisie d'un texte non plus. Utilise les boutons à l'écran, ou l'E-STOP.
- **Jog après un FEED HOLD** : si la broche ou l'arrosage est en marche dans le programme, une fenêtre demande une confirmation au premier jog. **CONFIRM les relance tout de suite** : mains loin de l'outil. CANCEL ne change rien. Pour arrêter la broche ensuite : **SPINDLE STOP (M5)** dans MESSAGES.
- **Porte de sécurité** : si la carte signale une porte ouverte (Door), VANADIUM l'affiche, et CYCLE START ne relance rien tant qu'elle est ouverte. Une fois refermée, rien ne repart tout seul : CYCLE START reprend.
- **ZERO RET** part sans confirmation : dégage la zone avant.

## Homing et limites

- **Homing ($H)** : sans lui, la position machine est inconnue. VANADIUM bloque alors GO TO, RESTART, le M6 d'origine et les macros M100 à M199 qui bougent les axes, mais **pas** CYCLE START : un programme avec un M6 s'arrête au M6. Si le homing est désactivé ($22=0), RESTART affiche un avertissement et M6 demande une confirmation.
- **UNLOCK ($X)** enlève l'alarme, pas la cause. La position peut être fausse.
- **Limites logicielles** ($20, avec homing) : la carte refuse d'aller plus loin que la course.
- **Limites matérielles** ($21) : la carte s'arrête quand un interrupteur est touché.

Vérifie $20, $21 et $22 dans [MACHINE › PARAMETERS](ecran-machine.md).

## Avant de couper

1. ZERO RET, puis vérifie le zéro pièce et l'outil en place.
2. Regarde l'aperçu et les messages.
3. **DRY RUN** : tout le programme, Z remonté de la hauteur choisie. La **broche tourne** et les axes bougent. Les mouvements **G53** et **G91** ne sont **pas** remontés.
4. **SINGLE BLOCK** : une ligne par CYCLE START, main près de l'E-STOP. Mets les RAPIDES à 25 % ou à 5 %.

## Palpage

- Teste le palpeur à la main avant **chaque** série : VANADIUM affiche son état, mais ne refuse pas de partir s'il ne fonctionne pas.
- **Broche arrêtée** : les cycles de VPS n'envoient pas de M5.
- Coin et bossage contournent la pièce en **rapide**, sans palper : des dégagements trop petits ou un mauvais départ causent une collision.
- Un cycle réussi **remplace** le zéro du repère choisi, sans confirmation. Un palpage sans contact annule le cycle et n'écrit rien.

## Ce que VANADIUM vérifie

- Les codes que ta carte ne connaît pas : programme bloqué avant le départ.
- La course X Y Z au CYCLE START, avec le zéro de chaque repère appelé (G54 à G59.3). C'est un **avertissement** : tu peux démarrer quand même. RESTART ne refait pas cette vérification.
- Une ligne refusée par la carte : FEED HOLD automatique, puis RESET obligatoire avant de repartir.
- Une carte qui ne répond plus depuis 2 secondes : message rouge, jog et CYCLE START bloqués. Pas pendant le homing.
- Pas d'envoi de programme par le WiFi.

## Ce que VANADIUM ne voit pas

- Les brides, l'étau, la pièce, tes mains.
- Un outil cassé, mal serré ou d'une autre longueur que dans la table.
- Un zéro pièce faux, ou des pas perdus par un moteur.

Voir aussi : [Commandes $ et corrections](commandes.md), [alarmes](alarmes.md), [MEMORY](ecran-memory.md), [G38](g38.md).
