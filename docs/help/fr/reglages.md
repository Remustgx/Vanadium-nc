<!-- mots: setting reglages options preferences langue unites dossier raccourcis clavier touches broche course rechauffement warm-up pause defaut manivelle densite -->
# SETTING : les réglages du logiciel

MACHINE › **SETTING**. Ces réglages restent sur l'ordinateur. Ceux de la carte sont dans [PARAMETERS](parametres.md).

![Le haut de la page SETTING](../img/fr-setting.png)

1. **EXPORT / IMPORT** : tout mettre dans un fichier `.vanadium` (réglages, outils, macros). À faire avant de changer d'ordinateur.
2. **Type de machine**.
3. **Langue** des textes. Les boutons restent en anglais.
4. **MM / INCH** : l'affichage.
5. **Course** et **broche** : AUTO les lit sur la carte.

**Tu débutes ?** Choisis le type de machine et la langue. Laisse le reste comme il est.

## Machine et affichage

| Réglage | Ce que ça change | Au départ |
|---|---|---|
| Type de machine | Les pages et les outils montrés | demandé à la 1re connexion |
| Affichage de X (tour) | DIA ou RAY, à l'écran seulement | DIA |
| Touches de mode | Les pages à gauche ou à droite | LEFT |
| Unités d'affichage | MM ou INCH, à l'écran seulement | MM |
| Course machine | Sert à prévenir si un programme sort de la table | AUTO |
| Broche min / max | Les vitesses permises | AUTO |
| Axe rotatif | CONTINUOUS tourne sans fin, LIMITED a deux butées | CONTINUOUS |
| Densité de l'écran | La taille des boutons au toucher | selon l'écran |

## Dossiers

- **Dossier des programmes** : ce que montre LIST PROG.
- **Dossier des données d'atelier** : compteurs, usure, entretien, historique. À changer seulement si le disque est en lecture seule.

## Mouvements

| Réglage | Ce que ça change | Au départ |
|---|---|---|
| Vitesse des rapides | Le temps estimé, pas la machine | 3000 mm/min |
| Position de changement d'outil | Où la machine va au M6, en coordonnées machine | −2, −2, −2 |
| Z sécuritaire pour la reprise | La hauteur de RESTART avant de bouger en X Y | −2 |
| Dégagement d'approche | Où RESTART passe du rapide à l'avance lente | 5 mm |
| Avance de jog | La vitesse des boutons et des flèches | 1000 mm/min |
| Avance de la manivelle | La vitesse de la roue | 600 mm/min |
| Arrêt de la manivelle | Le délai avant l'arrêt quand la roue ne tourne plus | 100 ms |
| Marge des GO TO | La distance gardée avec le bout de la course | 2 mm |

⚠ La position de changement d'outil est en coordonnées **machine**. Va d'abord au bon endroit, puis **TAKE CURRENT POSITION**.

## Changement d'outil et broche

- **M6 natif** : la carte change l'outil elle-même. Sinon, VANADIUM guide le changement. Disponible seulement si la carte l'annonce.
- **Réchauffement** : proposé après 4 h sans broche, 2 min par palier. OFF pour ne plus le voir.

## Retour de pause

Après un jog pendant un FEED HOLD, CYCLE START revient à la pièce :

- **Dégagement Z** (5 mm) : la hauteur où la descente devient lente.
- **Avance lente Z** (100 mm/min) : la vitesse de cette fin de descente.
- **Montée en vitesse broche** (3 s) : l'attente avant de retoucher la pièce. Mets plus pour une grosse broche.

## Démarrage, mises à jour

- **CHECK** cherche une nouvelle version, **INSTALL** l'installe. Refusé pendant un programme.
- **Voyant ZERO RET** : rappelle que le homing n'est pas fait.

## Raccourcis clavier

Touche une case, puis appuie sur la nouvelle touche. **SHOW** écrit les raccourcis sur les boutons, **DEFAULTS** remet ceux d'origine. Une ligne rouge prévient quand deux actions ont la même touche.

Voir aussi : [MACHINE](ecran-machine.md), [Sécurité](securite.md).
