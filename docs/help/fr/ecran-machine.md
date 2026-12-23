<!-- mots: machine parametres reglages setting historique macros calibration entretien maintenance sauvegarde export import equerrage fluidnc yaml -->
# Écran MACHINE

Réglages, historique et entretien, en sept pages. Pendant un programme, PARAMETERS, SETTING, CURRENT COMMANDS et CALIBRATION sont bloquées.

## PARAMETERS

Les réglages **de la carte** ($$). **READ** les relit, **ÉCRIRE (n)** envoie les valeurs changées, **CANCEL** les annule, **EXPORT** enregistre une copie. Écriture permise seulement au repos (Idle) ou en alarme.

⚠ Ces réglages changent le comportement de la machine, et ÉCRIRE les envoie **sans confirmation** : fais EXPORT avant. Un bandeau signale les valeurs douteuses, par exemple $20=1 sans homing.

Sur **FluidNC**, la page montre la configuration YAML : **READ ($CD)**, **ARBRE** ou **ÉDITEUR**. Une valeur changée s'applique tout de suite, mais n'est gardée qu'après **SAVE TO BOARD**.

### Avec ou sans capteurs de fin de course

En haut de PARAMETERS, **SANS** règle $20, $21 et $22 à 0 : aucun homing demandé, mais rien n'arrête un axe au bout de sa course. **AVEC** active le homing ($22). Rien ne change avant ÉCRIRE. Sur FluidNC, VANADIUM lit la configuration : un axe avec un cycle de homing suffit. Carte Mach3 : voir [Carte Mach3 USB](type-mach3.md).

## SETTING

Les réglages **du logiciel**, enregistrés sur l'ordinateur :

- **type de machine** : fraiseuse, [plasma](type-plasma.md) ou [tour](type-tour.md), affiché à côté du logo ;
- langue, unités, dossier des programmes, raccourcis clavier ;
- course machine et vitesse de broche : **AUTO** (lues sur la carte) ou **MANUAL** ;
- position de changement d'outil, Z sécuritaire de reprise, avances de jog et de manivelle ;
- réchauffement, retour de pause, mises à jour ;
- **EXPORT / IMPORT** : tous les réglages du logiciel dans un fichier .vanadium.

## ALARMS

L'historique des alarmes, erreurs, arrêts et programmes, avec filtre. Toucher une ligne montre le détail ; **? AIDE** ouvre la fiche [Alarmes et erreurs](alarmes.md). **EXPORT CSV**, **CLEAR HISTORY**.

## CURRENT COMMANDS

L'état actuel : positions, codes actifs, minuteries, compteurs de pièces et objectif du lot, outil, broche, arrosage, **entrées actives (Pn)**. Quand l'objectif du lot est atteint, CYCLE START est bloqué jusqu'au RESET du lot.

## MACROS

Tes macros [M100 à M199](m100.md) et celles du logiciel : [M6](m06.md), PROBE START, PROBE END, WARM-UP. La liste montre les étapes qui seront exécutées. **DEFAULT** remet la macro d'origine du logiciel.

## CALIBRATION

1. **Pas par mm** : **MOVE** déplace l'axe, tu mesures la distance réelle, **APPLY** écrit la nouvelle valeur dans la carte. Refais la mesure après.
2. **Équerrage X / Y** : trois points et leur diagonale donnent l'erreur d'équerre.

⚠ MOVE et GO P1 / P2 / P3 bougent la machine **à la hauteur Z actuelle** : dégage l'outil avant.

## MAINTENANCE

Rappels d'entretien par heures ou par jours. **DONE** remet le compteur à zéro et le note dans l'historique. Un entretien dû est rappelé, mais ne bloque pas la machine.

Voir aussi : [Commandes $](commandes.md), [Sécurité](securite.md), [TOOL](ecran-tool.md).
