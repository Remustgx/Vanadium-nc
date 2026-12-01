# Gravure G47 à la Haas (#26) — design

## Intention
Graver des étiquettes et des numéros de série sur les pièces, comme une Haas : le
code `G47` dans le programme, le numéro de série qui s'incrémente tout seul à chaque
passage. Les programmes faits pour une Haas (ou sortis d'un post Haas) doivent marcher.

## Approches
1. **VANADIUM émule `G47` dans le traducteur, au moment de l'envoi** (choisie) : le texte
   devient des traits G0/G1 juste avant l'envoi, avec le numéro de série du moment.
   La page VPS GRAVURE écrit simplement une ligne `G47`.
2. La page VPS génère directement les traits : numéro figé dans le programme, il faut
   regénérer pour chaque pièce. Écartée (pas le fonctionnement Haas).

## Syntaxe (Haas, documentation G47 fraiseuse)
`G47 P0 (TEXTE) X Y I J R Z F E` — `P1 (####)` pour le numéro de série.
- X Y : début de la gravure (coin bas-gauche du 1er caractère), coordonnées pièce.
- I : angle (degrés, 0 par défaut). J : hauteur des lettres (1.0 par défaut, unité du programme).
- R : plan de retour (absolu). Z : profondeur (absolue). F : avance. E : avance de plongée.
- P1 : le nombre de `#` = nombre minimum de chiffres, complété par des zéros
  (ex. `(####)` et 42 → `0042`). [Décision VANADIUM : la doc Haas ne le précise pas.]
- `G47` n'est pas modal : il ne grave que sur sa propre ligne.

## Comportement
- Police mono-trait Hershey « Simplex » (domaine public) intégrée : ASCII 32-126
  (majuscules, minuscules, chiffres, ponctuation). Un caractère hors de cette liste
  (accents...) → problème signalé à la vérification, programme bloqué avec la raison.
- Traits : pour chaque trait, G0 au plan R au-dessus du début, plongée en E jusqu'à Z,
  G1 en F le long du trait, retour en G0 au plan R. Fin : au plan R, au-dessus de la
  fin du dernier trait (c'est la position que le traducteur retient pour la suite).
- Z et R sont absolus même si le programme est en G91 : le développement écrit `G90`
  au début et remet `G91` à la fin si besoin. L'avance F du programme est remise après.
- Numéro de série : compteur gardé par VANADIUM (réglages), visible et modifiable
  (page VPS GRAVURE). Utilisé puis augmenté de 1 à chaque `G47 P1` **envoyé à la
  machine** ; la nouvelle valeur est enregistrée tout de suite (une coupure ne regrave
  pas le même numéro). Ne comptent pas : la vérification, l'aperçu, le rejeu des lignes
  d'avant pour un redémarrage à la ligne N. Marche aussi depuis MDI (même chemin d'envoi).
- Vérification (bouton CYCLE START bloqué si problème) : G47 sans texte, J ≤ 0,
  caractère non gravable, Z au-dessus de R, `G47` alors qu'un cycle de perçage
  (G73/G81-G89) est encore actif (il faut `G80` avant, sinon le X Y de la ligne serait
  pris pour un nouveau trou).
- Aperçu MEMORY / VPS : la gravure est dessinée (même développement que l'envoi,
  avec le numéro de série actuel). Le dessin (`gcode::analyze`) ne passe pas par le
  traducteur : il doit appeler le même développement `engrave::expand`.
- DRY RUN : rien à faire de spécial. Le décalage Z (`z_shift_line`) s'applique déjà aux
  lignes qui sortent du traducteur, donc aux Z absolus des traits développés.
- PAUSE (fin de bloc) : comme pour les cycles émulés, la pause arrive après la fin de
  toute la gravure de la ligne G47, jamais au milieu d'un caractère.
- Page VPS (onglet PARCOURS) : nouveau gabarit GRAVURE, 9e bouton à côté de SURFAÇAGE,
  POCHE..., avec : texte ou numéro de série (et nombre de chiffres), point de référence
  X Y parmi les 9 (grille `row_anchor`, comme surfaçage / poche / contour), hauteur,
  angle. Les valeurs communes viennent du bloc commun : outil, broche, Z sécuritaire →
  R, profondeur → Z (une seule passe, la passe Z est ignorée), avance → F, plongée → E,
  départ et fin en haut de la machine (`G53 G0 Z…`) comme les autres gabarits.
  Le programme généré a l'en-tête habituel, puis `G0 X Y` du début de la gravure,
  puis la ligne `G47`. Schéma avec le texte, son cadre et le point de référence.
- Point de référence : VPS calcule le X Y Haas (coin bas-gauche du 1er caractère) à
  partir du point choisi, de la largeur du texte (connue par la police ; pour P1, la
  largeur de « nombre de chiffres » chiffres) et de l'angle (le cadre tourne autour du
  point de référence). Dans le programme, seule la ligne `G47` Haas apparaît.
- Sortie du gabarit : les mêmes boutons que les autres gabarits. Après #34 (branche
  `messages-insertion`) ce sont `ADD TO PROGRAM` / `ADD TO MDI` avec le bloc placé au
  curseur (aperçu, ENTRÉE pour accepter) et `TO LIST PROG` ; aucun bouton propre à la
  gravure.

## Technique
- `clean_line` garde la parenthèse d'une ligne G47 telle quelle (casse, espaces, `%`
  et `;` compris : aujourd'hui elle met tout en majuscules, enlève les espaces et les
  `%`). C'est important car l'interface envoie au lien les lignes **déjà nettoyées**
  (`p.clean`, MDI aussi). `tokens` ignore ce qui est entre parenthèses (un texte
  « SN42 » n'est pas un mot N42) ; `words`, `z_shift_line`, l'analyse et la
  vérification en profitent sans autre changement.
- Module `engrave` : police + développement pur `expand(text, params) -> lignes`.
- Traducteur (`core/translate.rs`) : une entrée `Feature` « G47 gravure » dans `FEATURES`,
  qui prend les mots P, I, J, R, Z, F, E, X, Y de la ligne (sinon `E` est refusé par
  `letter_issue`, et `g_issue` refuse G47). Émulation `Emu::Engrave` : nouvelle variante
  à côté de `Emu::Drill`, car `Emu::Lines` est sans état et ne peut pas porter le
  numéro de série ni le mode G90/G91. Le traducteur met aussi à jour sa position.
- Numéro de série : il voyage dans `Cmd::StartFile` (nouveau champ à côté de `z_shift`)
  et est donné au traducteur du lien **après** le rejeu de `Stream::new`, pour que les
  `G47 P1` rejoués ne comptent pas. Le lien renvoie le numéro suivant à l'interface
  (nouvel `Event::Serial`), qui l'enregistre.
- `vps.rs` : variante `Template::Engrave { anchor, x, y, text, serial, digits, height,
  angle }` avec son nom, son fichier (`vps-gravure.nc`), sa conversion mm ↔ pouces
  (`scaled` : x, y, hauteur), sa vérification et sa génération dans `generate`
  (la ligne `G0 X Y` en tête du corps sert au départ en haut de la machine).

## Hors sujet
Gravure en arc, accents, autres polices, `#599` comme variable macro.

## Mise à jour 2026-11-30
Le design date d'avant plusieurs changements de main (0.1.6, #33, #34). Ce qui a changé :
- **Point de référence** : les gabarits rectangulaires ont maintenant 9 points de
  référence X Y (`Anchor`, #27/#33). GRAVURE les prend aussi ; VPS convertit en X Y Haas.
- **Bloc commun** : `Common.z_top` (départ et fin en `G53` en haut de la machine) existe
  maintenant ; GRAVURE le suit comme les autres. Correspondance R / Z / F / E avec le
  bloc commun écrite noir sur blanc.
- **Boutons VPS** : le design #34 remplace les boutons d'insertion par `ADD TO PROGRAM` /
  `ADD TO MDI` avec placement au curseur. GRAVURE n'a pas de bouton à elle.
- **Traducteur** : il est dans `core/translate.rs` (registre `FEATURES`, `Emu::Drill`).
  Précisé : nouvelle variante `Emu::Engrave` (pas `Emu::Lines`), mots consommés, G47
  après un cycle de perçage non annulé = problème, position mise à jour.
- **Numéro de série** : ne doit pas compter au rejeu (redémarrage à la ligne N), à la
  vérification ni à l'aperçu ; marche en MDI.
- **`clean_line`** : l'interface envoie des lignes déjà nettoyées, donc garder la casse,
  les espaces et `%` du texte est obligatoire (sinon « Hello » devient « HELLO »).
- **DRY RUN** : déjà couvert par `z_shift_line` qui agit après le traducteur ; G90 forcé
  dans le développement pour que le décalage s'applique.
- **Aperçu** : `gcode::analyze` ne passe pas par le traducteur, il doit appeler
  `engrave::expand` lui-même.

## Réponses de l'utilisateur (2026-11-30)
- **SINGLE BLOCK** : arrêt à **chaque trait** de la gravure (elle est développée comme un sous-programme, chaque trait = un bloc).
- **G47 pendant un cycle de perçage actif** : VANADIUM **ajoute lui-même un `G80`** juste avant la gravure (plus de problème bloquant), **et** la vérification G-code avant le départ (CHECK / CYCLE START) affiche un **avertissement** « G80 ajouté avant le G47 ligne N : le cycle de perçage était encore actif », pour que l'opérateur le sache avant de démarrer. Remplace le point « `G47` alors qu'un cycle de perçage est encore actif » de la section Vérification.
