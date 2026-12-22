# Exploration plasma (#40) : notes

Branche `explo-plasma`, jetable, **pas à fusionner**. Essayée seulement avec les deux simulateurs (faux GRBL 1.1 et faux grblHAL), jamais avec une vraie carte ni une vraie torche.

## Ce qui est fait

- **Type de machine** dans les réglages (`machine_type` : `mill`, `plasma`, `lathe`), modifiable dans MACHINE › SETTING. Un ancien fichier, ou une valeur inconnue, donne l'interface FRAISEUSE.
- **Question à la connexion** tant qu'aucun type n'a été choisi : FRAISEUSE / PLASMA / TOUR (grisé). PLUS TARD ou Échap : interface fraiseuse, question reposée au prochain démarrage. Rien n'est écrit dans la carte.
- **Interface plasma** :

| Fraiseuse | Plasma |
|---|---|
| Correcteur et commandes BROCHE | TORCHE ON / OFF (M3 / M5), ON en orange quand la torche est allumée |
| COOLANT, MIST, réchauffement (proposition, réglages, macro) | masqués |
| Vues 3D | vue de dessus fixe, glisser déplace la vue |
| TOOL : table d'outils | un jeu de réglages : saignée, vitesse, hauteur et temps de perçage, hauteur de coupe |
| VPS : 10 gabarits et PROBING | RECT CONTOUR et CIRC CONTOUR seulement |
| Tuiles BROCHE et OUTIL | TORCHE et SAIGNÉE |

- **G-code des deux contours** : XY, descente à la hauteur de perçage, M3, G4, descente à la hauteur de coupe, une passe compensée de la demi-saignée, M5, puis remontée. Pas de `T M6`.

Captures : [question](../../screenshots/plasma/question.png), [MEMORY](../../screenshots/plasma/memory.png), [MEMORY sur grblHAL](../../screenshots/plasma/memory-grblhal.png), [TOOL](../../screenshots/plasma/tool.png), [VPS](../../screenshots/plasma/vps.png), [SETTING](../../screenshots/plasma/setting.png). `vanadium-nc --capture <dossier>` les refait (`plasma-*.png`).

## Décisions et raisons

- **Les anciens utilisateurs voient aussi la question, une fois.** Leur type n'est pas connu, et FRAISEUSE est à un bouton.
- **TORCHE ON envoie le S maximum** (`$30`). Avec M3 S0, GRBL 1.1 à broche PWM laisse la sortie éteinte.
- **G-code pour les deux contours** : l'ordre de fraisage (M3 en haut, puis descente) allumerait la torche en l'air. Les deux gabarits passent par la même fonction, une seule branche a suffi. Les autres gabarits sont refusés par le générateur, pas seulement cachés.
- **Arc d'entrée de 3 saignées par défaut**, pour percer loin de la pièce. Valeur à confirmer.
- **Bloqués en plasma, car la torche s'allumerait au mauvais endroit** : DRY RUN, jog pendant un FEED HOLD, RESTART à une ligne où la torche est allumée. RESTART avant l'allumage d'un contour reste permis.
- **IMPORT DXF/SVG masqué** : poches, attaches, hélice et passes en Z n'ont pas de sens en plasma, et son générateur est séparé.

## Pas fait

- **Identification `$I=VANADIUM:PLASMA`** (TODO)
  - Le texte de `[VER:…]` est déjà lu dans `Capabilities::version` : la détection est courte.
  - L'écriture demande un bouton et une confirmation, et doit montrer le texte présent dans la carte, qui serait remplacé.
  - Les simulateurs ne gardent pas `$I=` : à ajouter pour tester. FluidNC est à vérifier.
- **Mémoire par numéro de série USB** (TODO) : le type est unique pour tout le logiciel. Deux machines sur le même ordinateur demandent de changer le réglage à la main. Beaucoup de CH340 n'ont pas de numéro.
- **THC** : grblHAL a `plugin_plasma` (paramètres `$350` et plus), en développement et avec une doc contradictoire sur `$351`. Avec GRBL 1.1, le THC est un boîtier externe qui gère Z seul. À reprendre quand le contrôleur sera connu.
- **Tour** : seule la valeur existe dans les réglages (#16).
- Plusieurs jeux de coupe, recherche de la hauteur de tôle, attente du signal « arc OK », pages HELP plasma.

## Risques

1. **FEED HOLD laisse probablement la torche allumée** : GRBL 1.1 ne coupe pas la broche pendant un hold. L'arc resterait sur place, et TORCHE OFF est grisé pendant un programme ; RESET coupe. **À régler avant tout essai réel** (piste : arrêt broche temps réel `0x9E`, permis en Hold).
2. **TORCHE ON allume l'arc d'un seul toucher**, sans confirmation.
3. **Un programme venu d'un autre logiciel n'est pas vérifié** : M3 sans S, ou M3 avant la descente, part tel quel.
4. **Le mode laser (`$32=1`) change le sens de M3.** Il devrait être à 0 ; rien ne le vérifie.
5. Les valeurs de coupe par défaut sont des points de départ, pas une table de coupe.
6. L'état de la torche vient du rapport de la carte : l'affichage peut retarder un peu.

## Prochaines étapes proposées (un seul chantier avec #16)

1. Répondre : quel contrôleur a l'ami, avec ou sans THC ? TORCHE ON avec confirmation ou appui long ?
2. Type de machine propre : `$I`, USB, conflit (la carte gagne), simulateurs qui gardent `$I=`.
3. Sécurité de la torche : FEED HOLD, reprise dans une coupe avec nouveau perçage, avertissement `$32`.
4. IMPORT DXF/SVG en plasma : trous d'abord, contour extérieur ensuite. C'est l'usage principal d'une table plasma.
5. Passe à vide torche éteinte, plusieurs jeux de coupe, THC selon la réponse au point 1.
6. Tour (#16) sur la même base.

## Essais

- `cargo test` : 367 réussis, 1 échec déjà présent sur `main` avec Windows (`debian_outils_manquants`).
- `feed_hold_jog_simulateur` a échoué une fois (« arc sampled: 1 »), puis réussi 6 fois sur 6 seul et dans 2 suites complètes. Il compte des positions en temps réel, donc dépend probablement de la charge du PC.
- Nouveaux tests : ancien fichier de réglages, ordre du G-code plasma, et contour complet sur les deux simulateurs avec la torche jamais allumée au-dessus de la hauteur de perçage.
