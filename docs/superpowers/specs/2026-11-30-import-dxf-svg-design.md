# Import DXF / SVG dans le VPS (#30) — design

## Intention
Dessiner une pièce dans un logiciel de dessin (Fusion 360, AutoCAD, LibreCAD, Inkscape),
l'exporter en DXF ou SVG, et la découper sur la machine sans passer par un logiciel de
FAO. VANADIUM lit le dessin, reconnaît tout seul ce qui est l'extérieur de la pièce, les
trous et les traits ouverts, calcule le parcours décalé du rayon d'outil et écrit le
G-code, avec des attaches pour que la pièce ne parte pas à la fin.

Pourquoi : aujourd'hui le VPS ne fait que des formes simples (rectangle, cercle, rainure).
Toute autre forme demande un logiciel de FAO à part. Pour une plaque, un gabarit ou une
pièce découpée, c'est trop lourd.

## Buts
- Nouveau gabarit VPS **IMPORT DXF/SVG** à côté des 8 existants, même page, mêmes boutons
  (ADD TO PROGRAM et ADD TO MDI avec placement au curseur et ENTRÉE pour accepter — #34, branche `messages-insertion` —, et TO LIST PROG).
- Lire DXF et SVG avec leurs unités, placer le dessin avec les 9 points de référence (#27).
- Reconnaissance automatique des contours, modifiable contour par contour.
- Parcours EXTÉRIEUR / INTÉRIEUR / SUR LA LIGNE / POCHE, passes en Z, attaches.
- Les arcs du dessin restent des arcs (G2/G3) dans le programme.

## Non-buts (pas maintenant)
- DWG (format fermé Autodesk, pas de lecteur libre fiable) : exporter en DXF.
- Rotation, miroir, mise à l'échelle autre que la conversion d'unités.
- Profondeur différente par contour, plusieurs outils dans un même import.
- Attaches sur les contours intérieurs, entrées en rampe ou en arc (lead-in).
- Texte SVG non converti en chemins (Inkscape : « Objet en chemin » avant l'export).
- Import dans la version web (simulateurs) : pas de lecture de fichier local.
- Garder le dessin d'une session à l'autre (on réimporte).

## Anti-buts (à ne jamais faire)
- Écrire `G41`/`G42` : GRBL 1.1 ne les connaît pas, le décalage est calculé ici.
- Lancer un programme externe (Inkscape, LibreCAD, Python) pour convertir.
- Envoyer un programme dont un contour n'a pas pu être décalé : erreur avec le numéro du
  contour, pas de parcours approximatif silencieux.
- Inventer un nouveau mot G-code : la sortie est du G0/G1/G2/G3 ordinaire, donc
  l'aperçu, la vérification de course et le DRY RUN (#31) marchent sans rien changer.

## Contraintes
- GRBL 1.1 : pas de compensation de rayon ni de cycles. Tout est développé dans
  `crate::vps` (G0/G1/G2/G3), comme les autres gabarits.
- Conventions VPS gardées : Z0 = dessus de pièce, profondeur positive, outil et avances
  pris sur la page (`Common`), broche horaire → en avalant, extérieur en G2, intérieur
  et poche en G3 (l'inverse en opposition).
- i18n : textes en français dans `tr("…")` avec leur traduction dans `TABLE`
  (`src/i18n.rs`), textes avec valeurs par `t!("fr", "en", …)`. Boutons en anglais.
- Tests d'abord : la lecture, la reconnaissance, le décalage, l'ordre et les attaches sont
  du code pur (sans egui), testé avec de petits DXF/SVG écrits dans les tests.
- Captures d'écran de la page (FR et EN) par `src/capture.rs` pour la relecture.
- Licence du projet GPL-3.0-or-later : les dépendances doivent être compatibles.

## Approches
1. **Crates Rust `dxf` + `usvg` + `cavalier_contours`** (choisie par l'utilisateur).
   `dxf` lit les entités DXF, `usvg` règle tout le SVG (courbes, transformations,
   unités, styles), `cavalier_contours` décale des polylignes faites de segments **et
   d'arcs** (« bulge ») : les arcs restent G2/G3, le programme est court et lisse.
2. Lecteurs maison + tout transformé en petits segments + décalage maison. Pas de
   dépendance, mais des milliers de lignes G1, des facettes visibles sur les cercles,
   et un décalage robuste (boucles, coins, îlots) est un gros travail. Écartée.
3. Passer par un outil externe (Inkscape gcodetools, FAO) et seulement charger le
   G-code. Rien à coder, mais ne répond pas à la demande (reconnaissance, attaches,
   réglages dans le VPS). Écartée.

### Crates vérifiées (`cargo search` / `cargo info`, 2026-11-30)
| Crate | Version | Licence | Remarque |
|---|---|---|---|
| `dxf` | 0.6.2 | MIT | lecture depuis un `Read` (pas besoin du chemin) |
| `usvg` | 0.50.0 | Apache-2.0 OR MIT | MSRV 1.85 ; **`default-features = false`** pour ne pas tirer les polices (`text`, `system-fonts`, `fontdb`) |
| `cavalier_contours` | 0.9.0 | MIT OR Apache-2.0 | MSRV 1.88 ; `default-features` déjà vides |

Toutes compatibles GPL-3.0-or-later (licences permissives). Rust local : 1.100. Le
`Cargo.toml` n'a pas de `rust-version` : rien à changer. Les dépendances vont dans la
section bureau (`cfg(not(target_arch = "wasm32"))`) si l'import n'existe pas en web.

## Ce qui est décidé (issue #30, commentaire du 2026-11-29)

### Lecture
- DXF : unités par `$INSUNITS` (1 = pouce, 4 = mm, 5 = cm…). Entités lues : LINE, ARC,
  CIRCLE, LWPOLYLINE et POLYLINE 2D (avec bulge), ELLIPSE et SPLINE (approchées, voir
  plus bas). Les segments et arcs séparés sont **chaînés** bout à bout en contours.
  Ignorés avec une note : TEXT, MTEXT, HATCH, DIMENSION, POINT, entités 3D.
- SVG : `usvg` applique les transformations et donne les chemins ; unités en mm (les px
  à 96 par pouce, règle SVG/CSS). L'axe Y du SVG descend : il est retourné (Y vers le haut).
- Un contour est **fermé** si son début et sa fin se touchent (tolérance de chaînage),
  sinon **ouvert**.
- Le dessin est converti dans les unités du programme (mm ou po de la page VPS).

### Placement
- Boîte englobante du dessin + les 9 points de référence (`Anchor`, même grille
  `row_anchor` que les autres gabarits) : le point choisi de la boîte va au X Y saisi
  (même calcul que `rect_origin`).

### Reconnaissance (modifiable par contour, dans une liste + sur le schéma)
- fermé, pas dans un autre → **OUTSIDE** ;
- fermé, à l'intérieur d'un autre → **INSIDE** ;
- ouvert → **ON LINE** ;
- l'opérateur peut aussi choisir **POCKET** (vider l'intérieur) ou **IGNORE**.
- Un contour ouvert ne peut être que ON LINE ou IGNORE (les autres choix sont grisés).

### Usinage
- Passes Z jusqu'à la profondeur (`z_levels(depth, step_z)`), outil, vitesse, avances,
  Z sécuritaire, repère, sens d'usinage : ceux de la page VPS.
- Décalage du rayon d'outil par `cavalier_contours` : vers l'extérieur pour OUTSIDE,
  vers l'intérieur pour INSIDE et POCKET, aucun pour ON LINE.
- Ordre : **les intérieurs d'abord** (INSIDE, POCKET, ON LINE), **l'extérieur en dernier**.

### Attaches
- Sur les contours **OUTSIDE seulement** (s'il y a plusieurs pièces dans le dessin,
  chacune a les siennes).
- Réglages : **nombre**, **largeur**, **hauteur laissée** (matière gardée au fond).
- Réparties régulièrement le long du contour, **en évitant les coins**.

## Comment ça marche (proposition détaillée)

### Code
- Nouveau module pur `src/drawing.rs` (pas d'egui), sur le modèle du module `engrave`
  du design G47 : `load_dxf(bytes)`, `load_svg(bytes)` → `Drawing { contours, units,
  notes }`, `Contour { poly: Polyline<f64>, closed }`, `classify(&Drawing) -> Vec<Role>`.
- `vps.rs` : `Template::Import { anchor, x, y, overlap, tabs: Tabs, … }` et
  `enum Role { Outside, Inside, OnLine, Pocket, Ignore }`. La génération réutilise
  `Out`, `z_levels`, `plunge_to`, l'en-tête et la fin de `generate()`. `Out` reçoit
  une méthode qui écrit une polyligne à bulges (segment → G1, bulge → G2/G3 avec I J).
- Même idée que G47 : une page VPS produit du texte G-code. Différence voulue : G47
  écrit une seule ligne `G47` développée à l'envoi (numéro de série du moment) ;
  l'import écrit **tout le parcours** dans le programme, car le fichier dessin n'est
  plus là à l'envoi et le programme doit pouvoir partir sur une autre machine.

### Sens et décalage
- Avant le décalage, chaque contour fermé est remis dans le sens voulu (horaire pour
  OUTSIDE en avalant, anti-horaire pour INSIDE/POCKET ; inversé en opposition).
- Décalage de `tool_dia / 2`. Si un INSIDE disparaît (trou plus petit que l'outil) :
  erreur « contour n : outil trop gros ». Si le décalage coupe un contour en plusieurs
  morceaux (passage étroit) : on usine tous les morceaux et on l'écrit en note.
- ON LINE : le sens du dessin est gardé ; contour ouvert = aller simple à chaque passe.

### POCKET
- Anneaux décalés successifs vers l'intérieur (pas = Ø × (1 − recouvrement), comme
  RectPocket) jusqu'à ce qu'il ne reste rien, usinés du centre vers la paroi, la paroi
  en dernier. Plongée au début de l'anneau le plus petit, avec la note « il faut une
  fraise qui coupe au centre » comme RectPocket.

### Attaches
- Largeur mesurée **sur la pièce** : sur le parcours de l'outil, le passage relevé fait
  `largeur + Ø outil` pour laisser exactement `largeur` de matière.
- Dessus de l'attache à `Z = -profondeur + hauteur`. Les passes au-dessus de ce Z ne
  changent pas ; plus bas, au passage d'une attache : G1 Z remonte, G1 le long, G1 Z
  redescend (attache rectangulaire). Une attache sur un arc découpe l'arc : il reste G2/G3.
- Placement : positions espacées de `longueur / nombre` le long du parcours ; une attache
  qui tombe trop près d'un coin (moins de `largeur/2 + Ø` d'un sommet) glisse vers le
  plus proche endroit libre ; si aucun : note « attache k impossible ».

### Page
- Liste des gabarits : `KINDS` gagne « IMPORT DXF/SVG ».
- Formulaire : bouton OPEN FILE… (navigateur interne de VANADIUM, nouveau
  `BrowseFor::Drawing`, fichiers `.dxf` / `.svg`), nom du fichier, unités lues, taille
  L × l, `row_anchor`, X, Y, recouvrement (si une POCKET), attaches (nombre, largeur,
  hauteur), puis la liste des contours : n°, ouvert/fermé, taille, choix du rôle
  (OUTSIDE / INSIDE / ON LINE / POCKET / IGNORE).
- Schéma : le dessin placé, chaque contour numéroté et coloré selon son rôle, le point de
  référence avec sa croix, les attaches marquées. Aperçu 3D et boutons : inchangés.
- Titre du bloc inséré : `IMPORT <nom du fichier>` ; nom de fichier proposé
  `vps-import-<nom>.nc`. Commentaire `(CONTOUR n INSIDE)` avant chaque contour.

### Vérifications (bouton bloqué, raison affichée)
Fichier illisible ou sans contour ; tout est IGNORE ; outil trop gros pour un INSIDE ou
une POCKET ; attaches : largeur ≤ 0, hauteur ≤ 0 ou ≥ profondeur, trop d'attaches pour la
longueur ; contour ouvert mis en OUTSIDE/INSIDE/POCKET.

### Tests (écrits avant le code)
Carré 50 mm avec un trou Ø 10 (DXF et SVG) : 2 contours, OUTSIDE + INSIDE ; décalage à
la bonne distance ; trou usiné avant le carré ; le trou sort en G2/G3 et pas en G1 ;
`$INSUNITS = 1` en programme mm → × 25,4 ; Y du SVG retourné ; ligne ouverte → ON LINE ;
4 attaches sur le carré : aucune sur un coin, Z remonté seulement sous le dessus de
l'attache ; les 9 points de référence placent la boîte au X Y ; chaînage de LINE en vrac.

## Points ouverts — à trancher par le constructeur
- **Forme de `Template::Import`** : il contient un `Vec` (le dessin et les rôles), alors
  que `generate()` fait `match *t` sur des variantes copiables et que le cache de la
  page compare `format!("{:?}")` du gabarit (texte énorme pour un gros dessin). Garder
  le dessin à part dans `App` et un compteur de version dans la clé du cache, par
  exemple. — à trancher par le constructeur.
- **Courbes de Bézier (SVG) et SPLINE/ELLIPSE (DXF)** : `usvg` change *tout* en Bézier,
  même les cercles et les arcs. Les remplacer par des arcs (biarcs, tolérance 0,01 mm)
  garde du G2/G3 ; des petits segments sont plus simples. Commencer par l'un, noter
  l'autre. — à trancher par le constructeur.
- **Tolérance de chaînage / fermeture** (proposition : 0,01 mm, ou 0,001 po). — à
  trancher par le constructeur.
- **Blocs DXF (INSERT)** : les développer avec leur position / échelle / rotation, ou
  les ignorer avec une note au début. — à trancher par le constructeur.
- **Niveaux d'imbrication** : une pièce dessinée dans le trou d'une autre (niveau 2) →
  OUTSIDE (règle pair = extérieur, impair = intérieur) proposée. — à trancher par le
  constructeur.
- **Ordre entre contours d'un même groupe** : le plus proche d'abord depuis la position
  courante. Toutes les passes Z d'un contour avant le suivant (proposé) plutôt que
  niveau par niveau. — à trancher par le constructeur.
- **Boîte de placement** : tout le dessin, ou seulement les contours non IGNORE (un cadre
  ignoré ne déplace alors plus la pièce). — à trancher par le constructeur.
- **Point de départ d'un contour fermé** : milieu du plus long segment droit (pas dans un
  coin, loin des attaches). — à trancher par le constructeur.
- **Clic sur le schéma** pour choisir un contour dans la liste : utile si simple. — à
  trancher par le constructeur.

## Réponses de l'utilisateur (2026-11-30)
1. **POCHE avec des contours fermés dedans** : ce sont des **îlots épargnés** (la poche tourne autour, ils ne sont pas usinés) — si c'est simple et faisable, ce qui est le cas avec `cavalier_contours` (décalage de la poche avec trous).
2. **Unités** : choix proposé à l'opérateur parmi **mm, cm, dm, m, po, pied, verge** (mm par défaut si le fichier n'en dit rien, avec un avertissement ; la valeur lue du fichier est présélectionnée quand elle existe).
3. **Contours SUR LA LIGNE** (traits ouverts : pliage, repères, texte en traits) : **détectés automatiquement**, avec une **option pour les faire ou non** (case à cocher, cochée par défaut s'il y en a) et **leur propre profondeur** (petite, pour marquer sans couper, ex. 0,5 mm ; réglable).
4. **Attaches** : **les deux formes**, au choix : rectangulaires (montée droite) ou trapèze (montée en rampe) ; trapèze par défaut.
