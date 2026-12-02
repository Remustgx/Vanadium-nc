# VPS IMPORT : attaches par contour (#46), entrée/sortie et hélice (#47)

Date : 2026-12-01. Statut : approuvé par l'utilisateur (« 46 et 47 go »).

## Pourquoi

Les pièces découpées à l'intérieur d'un dessin importé (ex. vitres du tracteur) n'ont
jamais d'attaches et peuvent bouger ou partir. L'outil plonge droit sur le contour et
laisse une marque ; l'utilisateur veut une entrée/sortie propre et pouvoir descendre en
hélice au lieu de passes à plat.

## Décidé avec l'utilisateur

- **Ordre de coupe inchangé** : intérieurs d'abord, extérieur en dernier, chaque contour
  fini avant le suivant (pas « toutes les pièces à la même passe »).
- **Attaches** : forme et taille identiques pour toutes (largeur, hauteur, trapèze /
  rectangle du gabarit), mais **le nombre se choisit par contour**, intérieurs compris.
- **Descente** : choix PASSES (comme aujourd'hui) ou HÉLICE, pour tout l'import. Même pas
  en Z (`step_z`) pour tous les contours.
- **Entrée / sortie** : arc tangent, côté chute.

## Design (appels de Claude, approuvés en bloc)

### #46 attaches par contour
- `Imported` (src/drawing.rs) reçoit `tabs: Vec<u32>`, un nombre par contour, à côté de
  `roles`.
- Valeur par défaut : contour OUTSIDE → le nombre du gabarit (`Template::Import.tabs`,
  4 par défaut, qui devient « attaches par défaut sur les extérieurs ») ; INSIDE → 0.
  Quand l'utilisateur passe un contour en OUTSIDE et que son nombre est 0, il prend la
  valeur par défaut.
- Seuls les contours fermés OUTSIDE et INSIDE ont des attaches. POCKET, ON LINE, IGNORE
  et les traits ouverts : pas d'attaches (le champ est grisé / masqué).
- UI : dans la liste des contours de la page VPS (src/ui/vps_page.rs, à côté des choix
  de rôle), un petit champ numérique ATTACHES par contour fermé (tc::num_field,
  0..=20). Le croquis montre les attaches de chaque contour (tab_points couvre aussi les
  INSIDE).
- Placement : `place_tabs` inchangé, appliqué à chaque contour avec son propre nombre ;
  « trop d'attaches pour sa longueur » et « attache k impossible » restent par contour.
- Les attaches INSIDE fonctionnent comme les OUTSIDE (le chemin est déjà décalé côté
  chute) ; vérifier que la hauteur d'attache tient compte du même `ztab`.
- La clé de cache de l'aperçu (vps_page.rs ~ligne 986) inclut les nombres d'attaches.
- Fichier .vanadium / réglages sauvegardés : si le gabarit IMPORT est sérialisé, garder
  la compatibilité (les anciens fichiers sans `tabs` par contour → valeurs par défaut).

### #47 entrée / sortie
- Contours fermés OUTSIDE et INSIDE : entrée en quart d'arc tangent de rayon = rayon de
  l'outil, depuis le côté chute (extérieur du chemin pour OUTSIDE, intérieur pour
  INSIDE), arrivant tangent au point de départ du chemin (milieu du plus long segment
  droit, comme aujourd'hui). Sortie symétrique en quart d'arc vers la chute à la fin.
- La plongée (ou le début de l'hélice) se fait au point d'entrée, hors de la pièce.
- Si l'arc d'entrée ne tient pas (contour INSIDE trop petit : l'arc sortirait de la
  chute ou recouperait le chemin), réduire le rayon ; à la limite, pas d'arc (plongée sur
  le chemin comme aujourd'hui) + avertissement.
- POCKET, ON LINE, traits ouverts : pas d'entrée/sortie (inchangé).
- L'entrée ne doit pas tomber sur une attache : le départ est déjà loin des coins ;
  `place_tabs` doit garder les attaches hors de la zone d'entrée/sortie (traiter le
  départ comme un coin, ce qui est déjà le cas : `corners` inclut le départ du chemin).

### #47 descente HÉLICE
- Nouveau champ du gabarit IMPORT : `descent: Descent { Passes, Helix }` (Passes par
  défaut, compatibilité des anciens réglages). Boutons PASSES / HÉLICE dans le panneau du
  gabarit.
- HÉLICE, contour fermé OUTSIDE/INSIDE : après l'entrée, l'outil descend en continu le
  long du contour, d'au plus `step_z` par tour (nombre de tours = celui de z_levels), Z
  linéaire selon la longueur parcourue, jusqu'à la profondeur ; puis un dernier tour à
  plat au fond ; puis la sortie.
- Attaches en hélice : là où une attache est présente, Z = max(Z hélice, haut
  d'attache) avec les mêmes rampes (trapèze) ou marches (rectangle) que les passes. Se
  réutilise via les `knots` de `write_path` (généraliser pour une Z de base qui varie le
  long du chemin).
- Traits ouverts, ON LINE, POCKET : la descente reste en passes (hélice impossible ou
  sans objet) ; un avertissement le dit si HÉLICE est choisi et qu'il y en a.
- Arcs G2/G3 avec Z variable : déjà supportés par `o.arc(.., Some(zend), ..)`.

## Hors champ
- Ordre « même passe pour toutes les pièces ».
- Rampe en zigzag, entrée/sortie réglable (longueur, angle) : plus tard si besoin.
- Attaches de forme/taille différentes par contour.

## Vérification attendue
- Tests d'abord (src/vps.rs tests du gabarit IMPORT) : nombres d'attaches par contour
  (INSIDE avec 2 attaches levé aux bons endroits) ; entrée/sortie tangentes et hors de la
  pièce (aucun point du parcours plus près du contour que r - eps) ; hélice : Z décroît
  de façon monotone, jamais plus de step_z par tour, dernier tour à plat à -depth,
  attaches respectées.
- cargo test --release, clippy 0, captures de la page VPS IMPORT (lamp.dxf ou dessin de
  test) lues avant de proposer la fusion.
- Mise à jour de docs/ESSAIS.md (section IMPORT) pour les essais machine.
