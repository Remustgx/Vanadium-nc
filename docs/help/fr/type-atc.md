<!-- mots: atc changeur outils rapidchange pochette magasin fluidnc m6_macro capteur -->
# Changeur d'outils (ATC)

⚠ **Expérimental** : essayé seulement avec le simulateur. Fais les premiers essais sans outil, puis un outil à la fois, la main sur l'arrêt d'urgence.

Pour un **RapidChange** sur **FluidNC**. Le changement est fait par la macro `m6_macro` de la carte. VANADIUM la lance, la suit et arrête tout si elle échoue.

## Réglage (TOOL › ATC)

1. **Nombre de pochettes**. Avec 0, le [M6](m06.md) reste manuel.
2. **Longueur des outils** : **MESURÉE PAR LA MACRO** si ta macro palpe l'outil, sinon **TABLE TOOL (H)**. ⚠ Un mauvais choix donne un Z faux.
3. **Durée maximum** d'un changement : au-delà, RESET.
4. Indique l'outil en broche et les pochettes vides. L'outil n va toujours dans la pochette n.

La machine doit être en homing et la broche doit tourner dans les deux sens.

## Pendant un changement

FEED HOLD et les corrections sont bloqués : arrêter la broche pendant le vissage bloquerait l'écrou. **RESET** et l'arrêt d'urgence marchent toujours.

## Après un échec

Alarme, erreur, RESET ou durée dépassée : le programme est abandonné et l'outil en broche est noté **inconnu**. Rien ne repart tout seul.

1. UNLOCK, sans relancer le programme.
2. Vérifie que la broche est arrêtée, puis monte Z au jog.
3. Regarde la broche et les deux pochettes.
4. Touche l'outil réellement en broche dans TOOL › ATC.
5. ZERO RET, corrige les pochettes, puis RESTART si tu veux.

## Limites

- FluidNC n'indique ni la position des pochettes, ni l'état du capteur ou du couvercle : la page ne les montre pas.
- Un outil sans pochette se monte à la main, broche vide (`T0 M6` avant).
- Pas encore de changeur sur grblHAL ni GRBL 1.1.

Voir aussi : [M6](m06.md), [TOOL](ecran-tool.md), [Sécurité](securite.md).
