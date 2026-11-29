# DRY RUN avec décalage Z (#31) — design court

## Intention
Vérifier un programme « dans les airs » avant de couper : il tourne exactement comme
en vrai (broche, avances, changements d'outil), mais tout est remonté d'une valeur
choisie au-dessus du zéro pièce. Comme un décalage temporaire du zéro pièce Z :
zéro pièce à −2 po machine, décalage 0,5 → un `Z0` du programme part à −1,5 po.

## Approches
1. **Réécrire les Z dans le logiciel au moment de l'envoi** (choisie), comme RAPIDES 5 %
   (`link.rs`, `slow_rapid_line`). Rien ne reste dans la carte : fin de programme,
   RESET, arrêt ou déconnexion annulent le décalage d'office.
2. `G92` temporaire : reste actif dans la carte si le programme est arrêté en route,
   conflit avec les programmes qui utilisent G92. Écartée.
3. Modifier l'origine (`G10 L2`) : écrite dans la carte, risque d'oubli. Écartée.

## Comportement
- MEMORY : bouton **DRY RUN** à côté de CYCLE START → fenêtre « Décalage Z au-dessus
  du zéro pièce » (unité d'affichage, dernière valeur retenue, > 0 seulement), puis
  départ comme CYCLE START (mêmes vérifications : réchauffement, course...).
- Décalés : les Z en absolu (G90), y compris `R` et `Z` des cycles G73/G81-G89.
  Pas décalés : `G53`, `G28`, `G30` (machine), les Z en `G91` (relatif).
- Refus avec la raison si le programme contient `G38.x`, `G10` ou `G92` (ils
  enregistreraient une origine fausse du décalage).
- La vérification de course tient compte du décalage.
- Pendant le cycle : bandeau orange « DRY RUN : Z +0.500 po au-dessus du zéro pièce ».
  Les positions WORK affichées restent les vraies.
- Historique : passe à vide notée ; le compteur de pièces ne compte pas une passe à vide.

## Hors sujet
Pas de décalage X/Y, pas de DRY RUN en MDI, la reprise à la ligne N reste normale.

## Laissé au builder
Placement exact du bouton, textes, où vit le décalage (Stream du lien).
