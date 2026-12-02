# Réchauffement machine en macro G-code (#51)

Date : 2026-12-02. Statut : approuvé par l'utilisateur (« oui, il faudrait que ce soit du code G pour le warm-up »).

## Pourquoi
Le réchauffement ne fait tourner que la broche, avec des paliers fixes. L'utilisateur veut
un réchauffement **machine** qu'il écrit lui-même en G-code (broche, et aussi
mouvements d'axes pour graisser les vis), et pouvoir l'activer ou non.

## Décidé
- Renommer partout « RÉCHAUFFEMENT BROCHE / SPINDLE WARM-UP » en
  « RÉCHAUFFEMENT MACHINE / MACHINE WARM-UP » (textes, historique, routine, docs).
- **4e macro modifiable « WARM-UP »** dans MACHINE › MACROS, comme M6 / PROBE START /
  PROBE END (même éditeur, même fichier macros/<nom>.nc, même format : G-code, SYNC,
  PROMPT, MSG, variables {…}).
- **Mouvements d'axes permis** dans la macro (G-code libre). Si la macro contient un mot
  d'axe (X Y Z A B C), le réchauffement exige que la machine ait fait son ZERO RET ($H)
  depuis la mise sous tension, comme GO TO ; sinon il est refusé avec la raison (le SKIP
  reste possible).
- **Contenu par défaut** = la chauffe actuelle, sans mouvement d'axe :
  paliers 25 / 50 / 75 / 100 % de la vitesse max, `{STEP_S}` secondes chacun, puis M5 et
  le message de fin. Variables : `{S25}` `{S50}` `{S75}` `{S100}` (tr/min arrondis),
  `{SMAX}`, `{STEP_S}` (= warmup_step_min × 60), `{SAFE_Z}` si déjà disponible ailleurs.
- **Case ON/OFF « Proposer le réchauffement machine »** dans SETTING, à côté des heures
  (`warmup_on`, true par défaut ; ancien réglage `warmup_after_h = 0` → OFF au chargement).
  OFF = jamais proposé.
- Inchangé : proposé au CYCLE START après `warmup_after_h` heures sans broche ; CONFIRM
  lance la macro ; SKIP note le saut et ne démarre pas le programme (#42) ; après la
  chauffe, il faut réappuyer CYCLE START.

## Hors champ
- Plusieurs macros de chauffe, déclenchement à heure fixe.

## Vérification attendue
- Tests : macro par défaut = mêmes lignes qu'avant (S… M3, G4 P…, M5) ; macro modifiée
  utilisée ; mot d'axe sans $H → refusé avec la raison, avec $H → lancé ; OFF → jamais
  proposé ; ancien `warmup_after_h=0` → OFF ; textes renommés.
- cargo test, clippy 0, capture de MACHINE › MACROS avec WARM-UP et de SETTING.
- docs/ESSAIS.md : étapes d'essai machine.
