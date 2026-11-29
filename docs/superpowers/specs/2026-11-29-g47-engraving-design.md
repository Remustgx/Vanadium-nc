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

## Comportement
- Police mono-trait Hershey « Simplex » (domaine public) intégrée : ASCII 32-126
  (majuscules, minuscules, chiffres, ponctuation). Un caractère hors de cette liste
  (accents...) → problème signalé à la vérification, programme bloqué avec la raison.
- Traits : pour chaque trait, G0 au plan R au-dessus du début, plongée en E jusqu'à Z,
  G1 en F le long du trait, retour en G0 au plan R. Fin : au plan R.
- Numéro de série : compteur gardé par VANADIUM (réglages), visible et modifiable
  (page VPS GRAVURE). Utilisé puis augmenté de 1 à chaque `G47 P1` envoyé ; la nouvelle
  valeur est enregistrée tout de suite (une coupure ne regrave pas le même numéro).
- Vérification (bouton CYCLE START bloqué si problème) : G47 sans texte, J ≤ 0,
  caractère non gravable, Z au-dessus de R.
- Aperçu MEMORY / VPS : la gravure est dessinée (même développement que l'envoi,
  avec le numéro de série actuel).
- DRY RUN : les Z / R absolus des traits développés sont décalés comme le reste.
- Page VPS : nouveau gabarit GRAVURE (texte ou numéro de série, X Y, hauteur, angle,
  nombre de chiffres) qui écrit le programme avec une ligne G47 ; schéma avec le texte.

## Technique
- `clean_line` garde la parenthèse d'une ligne G47 (le texte tel quel) ; `tokens`
  ignore ce qui est entre parenthèses (un texte « SN42 » n'est pas un mot N42).
- Module `engrave` : police + développement pur `expand(text, params) -> lignes`.
- Traducteur : `Feature G47`, émulation `Emu::Engrave` ; le numéro de série voyage
  dans `Cmd::StartFile` (comme `z_shift`), le lien renvoie le numéro suivant à
  l'interface (`Event::Serial`).

## Hors sujet
Gravure en arc, accents, autres polices, `#599` comme variable macro.
