<!-- mots: machine parametres reglages setting historique macros calibration entretien maintenance sauvegarde export import equerrage fluidnc yaml -->
# Écran MACHINE

Réglages, historique et entretien, en huit pages. Pendant un programme, PARAMETERS, SETTING, CURRENT COMMANDS et CALIBRATION sont bloquées.

| Je veux… | Page |
|---|---|
| Inverser un axe, régler le homing | [PARAMETERS](parametres.md) |
| Régler la vitesse et l'accélération des moteurs | [PARAMETERS › MOTORS](moteurs.md) |
| Changer la langue, les dossiers, les touches | [SETTING](reglages.md) |
| Comprendre une alarme passée | ALARMS |
| Compter les pièces d'un lot | CURRENT COMMANDS |
| Ajouter une macro | MACROS |
| Corriger une pièce trop grande ou trop petite | CALIBRATION |
| Penser à graisser la machine | MAINTENANCE |
| Tester un capteur ou une sortie | [DIAGNOSTIC](diagnostic.md) |

## PARAMETERS

Les réglages **de la carte** ($$). **READ** les relit, **ÉCRIRE (n)** envoie les valeurs changées, **CANCEL** les annule, **EXPORT** enregistre une copie. Chaque $ est expliqué dans [Paramètres $](parametres.md). Écriture permise seulement au repos (Idle) ou en alarme.

⚠ Ces réglages changent le comportement de la machine, et ÉCRIRE les envoie **sans confirmation** : fais EXPORT avant. Un bandeau signale les valeurs douteuses, par exemple $20=1 sans homing.

Sur **FluidNC**, la page montre la configuration YAML : **READ ($CD)**, **ARBRE** ou **ÉDITEUR**. Une valeur changée s'applique tout de suite, mais n'est gardée qu'après **SAVE TO BOARD**.

### Avec ou sans capteurs de fin de course

En haut de PARAMETERS, **SANS** règle $20, $21 et $22 à 0 : aucun homing demandé, mais rien n'arrête un axe au bout de sa course. **AVEC** active le homing ($22). Rien ne change avant ÉCRIRE. Sur FluidNC, VANADIUM lit la configuration : un axe avec un cycle de homing suffit. Carte Mach3 : voir [Carte Mach3 USB](type-mach3.md).

## SETTING

Les réglages **du logiciel**, enregistrés sur l'ordinateur : type de machine, langue, dossiers, vitesses de jog, raccourcis clavier. Chaque option est expliquée dans [SETTING](reglages.md).

## ALARMS

L'historique des alarmes, erreurs, arrêts et programmes, avec filtre. Toucher une ligne montre le détail ; **? AIDE** ouvre la fiche [Alarmes et erreurs](alarmes.md). **EXPORT CSV**, **CLEAR HISTORY**.

## CURRENT COMMANDS

L'état actuel : positions, codes actifs, minuteries, compteurs de pièces et objectif du lot, outil, broche, arrosage, **entrées actives (Pn)**. Quand l'objectif du lot est atteint, CYCLE START est bloqué jusqu'au RESET du lot.

## MACROS

Tes macros [M100 à M199](m100.md) et celles du logiciel : [M6](m06.md), PROBE START, PROBE END, WARM-UP. La liste montre les étapes qui seront exécutées. **DEFAULT** remet la macro d'origine du logiciel.

## CALIBRATION

![Demandé 100, mesuré 98 : la carte est corrigée](../img/fr-calibration.png)

![La page CALIBRATION](../img/fr-calib.png)

1. L'**axe** à mesurer.
2. La **distance** et l'avance. Plus la distance est longue, plus la mesure est bonne.
3. **MOVE** déplace l'axe. Marque sa position avant et après.
4. Tape la distance **mesurée** à la règle.
5. **APPLY** écrit la nouvelle valeur dans la carte. Recommence pour vérifier.
6. L'**équerrage** : trois points et leur diagonale donnent l'erreur d'équerre entre X et Y.

⚠ MOVE et GO P1 / P2 / P3 bougent la machine **à la hauteur Z actuelle** : dégage l'outil avant.

## MAINTENANCE

Rappels d'entretien par heures ou par jours. **DONE** remet le compteur à zéro et le note dans l'historique. Un entretien dû est rappelé, mais ne bloque pas la machine.

## DIAGNOSTIC

Les entrées et les sorties en direct, et leur essai une par une : voir [DIAGNOSTIC](diagnostic.md).

Voir aussi : [Commandes $](commandes.md), [Sécurité](securite.md), [TOOL](ecran-tool.md).
