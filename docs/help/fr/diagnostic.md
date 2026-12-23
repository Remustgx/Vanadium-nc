<!-- mots: diagnostic entree sortie entrees sorties capteur capteurs tester test cable parasite in out allumer relais out1 in1 -->
# DIAGNOSTIC : tester les entrées et les sorties

MACHINE › **DIAGNOSTIC** montre ce que la carte voit et commande. C'est la page à ouvrir quand un capteur, le palpeur ou la broche ne réagit pas.

![La page DIAGNOSTIC avec une carte Mach3](../img/fr-diagnostic.png)

1. Les **entrées**. Vert : active.
2. **×N** : combien de fois l'entrée a changé. **CLEAR ×N** remet à zéro.
3. **TESTER LES SORTIES** / **ARRÊTER LE TEST**.
4. Les **sorties**, à allumer et éteindre une par une.
5. La **vitesse** envoyée à la broche.
6. La **carte** : version, état, réponses, dernière alarme.

Avec une carte GRBL, tu vois des **fonctions** (limite X, palpeur, porte), pas des numéros de broches : GRBL ne les donne pas.

## Vérifier un capteur

1. Appuie dessus **à la main**. La case doit devenir verte.
2. Relâche. Elle doit s'éteindre, et ×N monter.
3. Elle est verte sans que tu y touches : le signal est inversé. Change **Actif bas** (Mach3), `$5` pour les fins de course ou `$6` pour le palpeur (GRBL).
4. ×N monte tout seul : le câble capte des parasites. Éloigne-le du câble de la broche, ou prends un câble blindé.
5. Rien ne bouge : vérifie le câble, puis le numéro d'entrée choisi.

## Tester une sortie

⚠ La broche peut démarrer et un laser s'allumer. **Retire l'outil**, garde la main sur l'arrêt d'urgence.

1. La machine doit être au repos, broche et arrosage éteints.
2. **TESTER LES SORTIES**, puis touche une sortie.
3. **ARRÊTER LE TEST** éteint tout. Quitter la page aussi.

⚠ Si l'ordinateur ou le câble lâche pendant le test, une carte **GRBL garde ses sorties allumées**. Seul l'arrêt d'urgence les coupe.

Voir aussi : [Carte Mach3 USB](type-mach3.md), [Paramètres $](parametres.md), [Sécurité](securite.md).
