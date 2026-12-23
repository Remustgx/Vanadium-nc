<!-- mots: tour lathe diametre rayon filetage assistant g32 g76 mandrin type -->
# Tour

⚠ **Expérimental** : essayé seulement avec le simulateur. Fais les premiers essais sans pièce, l'outil loin du mandrin.

Le type **TOUR** se choisit à la première connexion, ou dans MACHINE › SETTING. Une carte grblHAL réglée en tour est reconnue toute seule. Il reste les axes X et Z, avec une vue de côté.

## X en diamètre

- Un programme est lu **en diamètre** : `G0 X20` va au diamètre 20. Après `G8`, il est lu en rayon.
- VANADIUM convertit au chargement : la carte reste toujours en rayon.
- Les positions et les pas de jog sont en diamètre (XØ). SETTING permet de les afficher en rayon (XR).
- X+ doit **éloigner** l'outil de la pièce : RESTART et GO TO comptent dessus.
- Clavier : gauche et droite bougent Z, haut et bas bougent X.

## Filetage

Il faut **grblHAL avec un encodeur de broche**. La page [VPS](ecran-vps.md) écrit le programme : extérieur ou intérieur, diamètre, pas, nombre de passes. Il n'envoie rien à la machine. Le détail des codes est dans [G32 / G33 / G76](g33.md).

## Perçage

VPS › **PERÇAGE** : un trou dans l'axe de la pièce, avec débourrage. Il marche aussi sur GRBL 1.1, car le programme utilise seulement G0 et G1. X0 est l'axe de la broche, Z0 la pointe du foret sur la face. G81 et G83 sont refusés sur un tour.

## Outils

La page [TOOL](ecran-tool.md) a une table propre au tour : tournage, alésage, gorge, filetage, foret. C'est un aide-mémoire : ni correcteur, ni rayon de bec ne sont appliqués. Refais le zéro X et Z à chaque changement d'outil.

## Pas encore fait pour le tour

- **Un seul outil par programme**.
- DRY RUN, PAUSE, jog pendant un FEED HOLD, palpage et réchauffement : refusés, car ils montent en Z pour se dégager.
- RESTART marche seulement si l'outil est devant la pièce.
- Les cycles d'ébauche (G71…) sont refusés.

Voir aussi : [G7 / G8](g07.md), [Sécurité](securite.md).
