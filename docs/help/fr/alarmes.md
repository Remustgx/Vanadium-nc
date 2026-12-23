<!-- mots: alarme alarm erreur error limite homing reset unlock -->
# Alarmes et erreurs

Une **ALARM** bloque la machine : plus aucun mouvement tant qu'on n'en sort pas. Une **error** refuse une seule ligne ; la machine reste prête. Le détail de chaque événement est dans MACHINE › ALARMS (historique).

## Sortir d'une alarme

1. Comprendre la cause (ci-dessous), dégager ce qui bloque.
2. **RESET**, puis **ZERO RET ($H)** si la position est perdue. **UNLOCK ($X)** seulement si tu sais que la position est bonne.
3. Vérifier le zéro pièce avant de relancer, puis **RESTART** à la bonne ligne si besoin.

## ALARM:1 — Limite matérielle

Un interrupteur de fin de course a été touché. La position est **perdue**. Dégager l'axe en jog après $X, puis refaire $H. Vérifier le programme : il sort de la course de la machine.

## ALARM:2 — Limite logicielle

La cible dépasse la course machine ($130 à $132). Rien n'a bougé, la position est bonne. Corriger le programme ou le zéro pièce.

## ALARM:3 — Reset pendant un mouvement

RESET (ou E-STOP) pendant que les axes bougeaient : position **probablement perdue**. Refaire $H. (Le FEED HOLD + JOG attend l'arrêt complet pour ne jamais causer cette alarme.)

## ALARM:4 — Palpeur déjà déclenché

Le palpeur touchait déjà au départ du palpage. Dégager le palpeur, vérifier son câble.

## ALARM:5 — Pas de contact au palpage

Aucun contact dans la distance programmée. Rapprocher le palpeur ou augmenter la distance.

## ALARM:6 — Reset pendant le homing

Refaire $H.

## ALARM:7 — Porte ouverte pendant le homing

Fermer la porte, refaire $H.

## ALARM:8 — Interrupteur pas dégagé

Au homing, l'axe n'a pas pu se dégager de l'interrupteur. Augmenter le recul $27, vérifier l'interrupteur.

## ALARM:9 — Interrupteur introuvable

Au homing, l'interrupteur n'a pas été trouvé dans la course de recherche. Vérifier le câblage et la course ($130 à $132).

## ALARM:10 — Second interrupteur introuvable

Axe double (deux moteurs) : un des deux interrupteurs n'a pas répondu.

## ALARM:90 et ALARM:91 — Carte Mach3 USB

90 : l'entrée d'arrêt d'urgence de la carte est active. 91 : la carte s'est arrêtée seule, a été débranchée ou a perdu des pas ; la position est **perdue**, refaire $H. Voir [Carte Mach3 USB](type-mach3.md).

## Erreurs fréquentes

| Erreur | Cause | Quoi faire |
|---|---|---|
| error:1 | Mot sans lettre | Corriger la ligne dans EDIT |
| error:2 | Nombre manquant ou invalide | Ex. « X » seul, « X1.2.3 » |
| error:3 | Commande $ inconnue | Voir [Commandes $](commandes.md) |
| error:8 | Commande $ pendant un mouvement | Attendre l'arrêt (Idle) |
| error:9 | G-code bloqué en alarme | RESET puis $H (ou $X) |
| error:15 | Jog hors course | Jogger moins loin |
| error:20 | Code non supporté par GRBL | Voir si VANADIUM l'émule (fiche du code) |
| error:22 | Avance F non définie | Ajouter F au premier G1 / G2 / G3 |
| error:24 | Deux codes de mouvement dans le même bloc | Séparer en deux lignes |
| error:33 | Arc impossible | Point d'arrivée hors du cercle : voir [G2 / G3](g02.md) |

Voir aussi : [Sécurité](securite.md), [JOG](ecran-jog.md).
