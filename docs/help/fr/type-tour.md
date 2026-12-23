<!-- mots: tour lathe diametre rayon filetage assistant g32 g76 mandrin type -->
# Tour

⚠ **Expérimental** : essayé seulement avec le simulateur. Fais les premiers essais sans pièce, l'outil loin du mandrin.

Le type **TOUR** se choisit à la première connexion, ou dans MACHINE › SETTING. Une carte grblHAL réglée en tour est reconnue toute seule. Il reste les axes X et Z, avec une vue de côté.

## X en diamètre

![X20 veut dire diamètre 20](../img/fr-tour.png)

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

La page [TOOL](ecran-tool.md) a une table propre au tour : tournage, alésage, gorge, filetage, foret. Le rayon de bec n'est pas compensé.

### Mesurer un outil

Fais d'abord ZERO RET. L'outil doit toujours revenir à la même place dans son porte-outil.

1. **UTILISER** : l'outil passe EN PLACE.
2. **MEASURE X** : fais une passe, recule **en Z seulement**, arrête la broche, mesure et tape le diamètre. Foret centré sur l'axe : laisse 0.
3. **MEASURE Z** : touche la face de la pièce et laisse 0, ou tape le Z de l'épaulement touché.
4. Recommence pour chaque outil, sur la même pièce.

Ensuite, **UTILISER** déplace le zéro pièce tout seul. Nouvelle pièce : refais le zéro Z avec **un seul** outil mesuré, les autres suivent.

⚠ VANADIUM ne voit pas quel outil est vraiment monté : vérifie qu'EN PLACE est le bon.

Un programme est refusé si le zéro n'est pas celui de l'outil en place, s'il demande un autre outil, ou s'il utilise un autre repère que celui des mesures. **CLEAR MEASURES** oublie toutes les mesures.

## Pas encore fait pour le tour

- **Un seul outil par programme**.
- DRY RUN, PAUSE, jog pendant un FEED HOLD, palpage et réchauffement : refusés, car ils montent en Z pour se dégager.
- RESTART marche seulement si l'outil est devant la pièce.
- Les cycles d'ébauche (G71…) sont refusés.

Voir aussi : [G7 / G8](g07.md), [Sécurité](securite.md).
