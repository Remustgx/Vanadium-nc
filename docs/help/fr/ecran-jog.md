<!-- mots: jog manivelle deplacer homing zero ret unlock pas continu go to operator work machine -->
# Écran JOG

Déplacer la machine à la main.

![L'écran JOG](../img/fr-jog.png)

1. **OPERATOR** : un compteur à toi, pour mesurer. ZERO le remet à 0. **Il ne change jamais ta pièce.**
2. **WORK** : la position vue par le programme. Le zéro pièce se fait sur la page [OFFSET](ecran-offset.md).
3. **MACHINE** : la position depuis le homing.
4. **ZERO RET** : le homing, à faire après chaque mise sous tension. **UNLOCK** : sortir d'une alarme, sans retrouver la position. **NEXT TOOL** : passer à l'outil suivant.
5. **GO TO** : aller dans un coin de la table. Z monte d'abord. Demande le homing.
6. La **manivelle** : choisis l'axe et le pas, tourne la roue.
7. Les **flèches** : une touche = un pas. Le carré rouge arrête.
8. **CONTINUOUS** : ça bouge tant que tu tiens le bouton.

## Bien s'en servir

- Loin de la pièce : pas de 10, ou CONTINUOUS.
- Près de la pièce : pas de 0.1, puis 0.01.
- Clavier : flèches pour X Y, Page Up / Page Down pour Z. Sur un [tour](type-tour.md) : gauche-droite pour Z, haut-bas pour X.
- ⚠ Rien n'empêche l'outil de toucher une bride. Monte Z avant de traverser la table.

## Pendant un FEED HOLD

Une fois la machine arrêtée, tu peux jogger : VANADIUM retient le point d'arrêt. CYCLE START y revient et reprend. ⚠ Si la broche ou l'arrosage doit repartir, une fenêtre te le demande d'abord ; refais ensuite le jog.

Voir aussi : [Sécurité](securite.md), [Commandes $](commandes.md), [alarmes](alarmes.md).
