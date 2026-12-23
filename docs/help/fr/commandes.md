<!-- mots: $ $H $X $# $$ $I $C $J commandes dollar grbl deblocage deverrouiller unlock homing override correction avance rapides broche hold cycle start reset ctrl-x raccourcis -->
# Commandes $ et corrections

Les commandes **$** parlent à la carte, pas au programme. VANADIUM en envoie la plupart pour toi. Tu peux aussi les taper en [MDI](ecran-mdi.md), **seules** : un programme MDI qui mélange $ et G-code est refusé.

## Commandes $

| Commande | Rôle | Où dans VANADIUM |
|---|---|---|
| `$H` | Homing (prise d'origine) | JOG › **ZERO RET**, voyant ZERO RET en haut |
| `$X` | Déverrouiller une alarme | JOG › **UNLOCK**, **RESET ALARM + LINE 1** |
| `$#` | Lire les zéros, G28, G30, G92, TLO | OFFSET › **READ**, MDI ; lu à la connexion |
| `$G` | Lire les codes actifs | MDI ; relu environ chaque seconde |
| `$I` | Version et options de la carte | MDI ; lu à la connexion |
| `$$` | Lire les réglages | MACHINE › PARAMETERS, MDI |
| `$n=valeur` | Écrire un réglage | MACHINE › PARAMETERS › **ÉCRIRE** |
| `$C` | Mode vérification, sans bouger | MDI › **$C CHECK** |
| `$J=…` | Jog | boutons, flèches, manivelle |

## Pièges

- `$X` enlève l'alarme, mais ne retrouve **pas** la position.
- Fais le homing avec un **bouton** (ZERO RET). Un `$H` tapé en MDI lance le homing, mais VANADIUM ne le note pas : GO TO reste bloqué.
- En mode `$C`, VANADIUM ne lance pas de programme, ni depuis MEMORY ni depuis MDI, car la carte n'est pas au repos (Idle). Renvoie `$C` pour en sortir. Pour vérifier un programme, utilise plutôt EDIT, l'aperçu et DRY RUN.
- **G28 RETURN**, dans la même zone de MDI, n'est pas une lecture : la machine **bouge tout de suite** (voir [G28](g28.md)).

## Boutons en temps réel

La carte les reçoit tout de suite, sans attendre la fin des lignes déjà envoyées.

| Bouton | Touche par défaut | Envoie | Effet |
|---|---|---|---|
| **FEED HOLD** | Espace | `!` | Arrête les axes, garde le programme |
| **CYCLE START** | C | `~` après un FEED HOLD | Reprend |
| **RESET** | Échap | Ctrl-X | Arrête et vide la carte, annule le programme |

Les touches se changent dans MACHINE › SETTING. Elles ont des limites : voir [Sécurité](securite.md).

## Corrections (overrides)

En bas de l'écran, même pendant l'usinage :

- **AVANCE** et **BROCHE** : −10, 100, +10 (en % de la valeur programmée).
- **RAPIDES** : 5, 25, 50, 100 %.

**RAPIDES 5 %** est fait par VANADIUM, car la carte s'arrête à 25 % : les G0 partent en G1 lents. Les rapides déjà envoyés passent seulement à 25 %. Le 5 % reste actif, même après un RESET, jusqu'à ce que tu touches 25, 50 ou 100.

Une valeur différente de 100 % est affichée en couleur : regarde avant de lancer.

## Selon le contrôleur

- **GRBL 1.1** : réglages numérotés, `$$` pour lire et `$n=valeur` pour changer.
- **grblHAL** : pareil. La carte donne aussi le nom de ses réglages (`$ES`, `$EG`).
- **FluidNC** : réglages en YAML. `$CD` pour lire, `$/chemin=valeur` pour changer, `$CD=fichier` pour enregistrer.

Voir aussi : [Sécurité](securite.md), [JOG](ecran-jog.md), [MACHINE](ecran-machine.md), [alarmes](alarmes.md), [M48](m48.md).
