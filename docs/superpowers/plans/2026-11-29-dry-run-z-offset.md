# DRY RUN avec décalage Z (#31) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** lancer le programme de MEMORY « dans les airs », tous les Z absolus remontés d'un décalage choisi au-dessus du zéro pièce.

**Architecture:** le décalage voyage avec `Cmd::StartFile` (champ `z_shift`, mm) jusqu'au `Stream` du lien, qui réécrit les Z (et R des cycles) des lignes du programme juste avant l'envoi, comme RAPIDES 5 % (`slow_rapid_line`). Rien n'est envoyé à la carte pour mémoriser le décalage. L'interface garde l'état « passe à vide en cours » (bandeau, historique, compteur de pièces).

**Tech Stack:** Rust, egui ; tests `cargo test --release`.

**Spec:** `docs/superpowers/specs/2026-11-29-dry-run-z-offset-design.md`

## Global Constraints

- Décalage > 0 seulement, saisi dans l'unité d'affichage, stocké en mm.
- Décalés : Z en G90 (y compris dans G28/G30, R et Z des cycles G73/G81-G89, arcs). Pas décalés : lignes avec G53, Z en G91.
- Refus si le programme contient G38.x, G10 ou G92 (raison affichée).
- Rien n'est écrit dans la carte pour le décalage ; il disparaît à la fin du programme, RESET, déconnexion.
- Une passe à vide n'ajoute pas de pièce au compteur.
- Textes FR / EN (`t!`, `tr` + table `i18n.rs`).

## Review Focus

- Programme en pouces (G20) avec décalage saisi en mm (ou l'inverse) : le décalage doit être converti dans l'unité modale de la ligne envoyée → test `z_shift_pouces` (Task 1).
- Ligne avec Z en G91 après un G90 dans le même programme : pas décalée → test `z_shift_relatif` (Task 1).
- `G53 G0 Z-1` (programmes VPS) : jamais décalé → test `z_shift_g53` (Task 1).
- RESET pendant la passe à vide puis CYCLE START normal : plus aucun décalage → test `dry_run_reset_normal` (Task 2).
- Course : Z max + décalage au-dessus de la course machine → avertissement avant le départ → test `dry_run_course` (Task 2).

---

### Task 1: décalage Z dans le lien

**Files:**
- Modify: `src/link.rs` (Cmd::StartFile, Stream, `prepare`, nouvelle fn près de `slow_rapid_line`, tests)
- Modify: `src/ui.rs:2162`, `src/ui.rs:2539` (ajout `z_shift: 0.0` pour l'instant)

**Interfaces:**
- Produces: `Cmd::StartFile { lines, start, preamble, tool, z_shift: f64 }` (mm, 0.0 = normal).
- Produces: `fn z_shift_line(l: String, dz_mm: f64, abs: &mut bool, inch: &mut bool) -> String` — suit G90/G91 et G20/G21 de chaque ligne ; retourne la ligne avec Z (et R si cycle actif dans la ligne ou modal) + dz converti (÷25.4 en G20), sauf ligne avec G53 ou en G91. `dz_mm == 0.0` → ligne inchangée.
- `Stream` : champs `z_shift: f64`, `sent_abs: bool` (true au départ) ; seules les lignes `Kind::File` passent par `z_shift_line` (avant `slow_rapid_line`).

- [ ] **Step 1: tests unitaires** dans `link::tests` :
  `z_shift_absolu` : `"G1 Z-1 F100"` dz 10 → `"G1 Z9 F100"` ; `"G0 X1 Y2"` inchangée ; `"G81 X5 Y5 Z-3 R1 F100"` → Z7 R11 ;
  `z_shift_relatif` : après `"G91"`, `"G0 Z-1"` inchangée ; après `"G90"`, décalée ;
  `z_shift_pouces` : après `"G20"`, dz 12.7 mm, `"G1 Z0"` → `"G1 Z0.5"` ;
  `z_shift_g53` : `"G53 G0 Z-1"` inchangée.
- [ ] **Step 2:** `cargo test --release z_shift` → FAIL (fn absente).
- [ ] **Step 3:** implémenter `z_shift_line` (tokens via `gcode::tokens`, remplacer la valeur du mot Z / R par `trim_num(v + dz)`), ajouter le champ à `Cmd::StartFile` et `Stream`, mettre `z_shift: 0.0` aux 7 constructions existantes.
- [ ] **Step 4: test simulateur** `dry_run_simulateur` : `$X`, programme `["G21 G90", "G0 Z5", "G1 Z0 F600", "M30"]` avec `z_shift: 10.0` → un statut voit `wpos[2]` ≈ 10.0 en fin de G1, jamais < 9.99.
- [ ] **Step 5:** `cargo test --release` → tout passe. Commit `"DRY RUN: Z shift of the program lines in the link (#31)"`.

### Task 2: passe à vide côté interface (logique)

**Files:**
- Modify: `src/ui.rs` (état, `start_file`, `limit_check`, FileEnd / Reset / Disconnected, tests)

**Interfaces:**
- Consumes: `Cmd::StartFile { .., z_shift }` (Task 1).
- Produces: `App.dry_run: Option<f64>` (mm, Some pendant une passe à vide) ; `fn dry_block(&self) -> Option<String>` (G38.x / G10 / G92 dans `prog.clean`, texte avec la ligne) ; `fn start_dry(&mut self, dz_mm: f64)` (refus si `dry_block`, sinon mêmes étapes que CYCLE START en MEMORY : réchauffement, course, puis `start_file` avec `z_shift`) ; `limit_check` tient compte de `dry_run` / du décalage demandé (`fn limit_check_dz(&self, dz_mm: f64) -> Option<String>`, `limit_check()` = `limit_check_dz(0.0)`).

- [ ] **Step 1: tests** : `dry_run_refuse_palpage` (programme avec `G38.2` → pas de streaming, raison contient « G38 ») ; `dry_run_pas_de_piece` (sim, `G21 G91 / G1 X1 F3000 / G1 X-1 / M30`, `start_dry(5.0)` → fin, `shop.parts` inchangé, historique contient « DRY RUN ») ; `dry_run_reset_normal` (après RESET, `dry_run` None et le CYCLE START suivant envoie `z_shift: 0.0`) ; `dry_run_course` (env_max Z = 0, programme Z max −1, décalage 5 → `limit_check_dz(5.0)` Some).
- [ ] **Step 2:** lancer → FAIL.
- [ ] **Step 3:** implémenter ; `ConfirmAct::Start` / réchauffement doivent garder le décalage demandé (champ `pending_dry: Option<f64>` repris par `start_file`).
- [ ] **Step 4:** `cargo test --release` → tout passe. Commit `"DRY RUN: start, checks, history, no part counted (#31)"`.

### Task 3: bouton, fenêtre de saisie, bandeau

**Files:**
- Modify: `src/ui.rs` (bouton près de CYCLE START dans MEMORY, fenêtre, bandeau dans `banner`), `src/config.rs` (réglage `dry_z` mm, défaut 10.0, lu / écrit), `src/i18n.rs`

**Interfaces:**
- Consumes: `start_dry`, `dry_run` (Task 2).
- Produces: `Settings.dry_z: f64` (mm).

- [ ] **Step 1: test** `config::tests` : `dry_z` survit à `to_text` / lecture (valeur 12.5).
- [ ] **Step 2:** FAIL, puis ajouter le réglage.
- [ ] **Step 3:** bouton **DRY RUN** (MEMORY, désactivé si pas connecté / programme en cours / `dry_block`) → fenêtre « Décalage Z au-dessus du zéro pièce » (`tc::num_field`, unité d'affichage, > 0), START / CANCEL ; START → `settings.dry_z` mis à jour puis `start_dry`. Bandeau orange tant que `dry_run` est Some : « DRY RUN : Z +{v} {unité} au-dessus du zéro pièce ».
- [ ] **Step 4:** `cargo test --release`, `cargo check --target wasm32-unknown-unknown` → OK. Commit `"DRY RUN: button, offset window, banner (#31)"`.
