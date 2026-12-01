# Zone de messages (#36) + insertion VPS au curseur (#34) — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** une zone fixe de messages dans la barre du haut (effacée par RESET) et une insertion VPS qu'on place au curseur puis accepte avec ENTRÉE.

**Architecture:** #36 — une fonction `App::notes()` calcule à chaque image la liste des messages à partir de l'état existant ; la barre du haut en dessine le premier, un clic ouvre une fenêtre avec tous les messages et leurs boutons ; `banner()` disparaît. #34 — un état `App::placing` ; EDIT / MDI affichent un aperçu en lecture seule tant qu'il existe ; des `UiAct` déplacent, acceptent ou annulent.

**Tech Stack:** Rust, egui (eframe), tests `cargo test` dans `src/ui.rs` (`mod tests`, `test_app()`, `act()`).

**Spec:** `docs/superpowers/specs/2026-11-30-zone-messages-design.md`, `docs/superpowers/specs/2026-11-30-vps-insertion-curseur-design.md`

## Global Constraints
- Branche `messages-insertion`. Fusion / push seulement quand l'utilisateur le dit.
- Textes FR/EN par `tr()` / `t!` ; `cargo test` vert, dont `tous_les_textes_sont_traduits` (ajouter les traductions dans `src/i18n.rs`).
- `cargo clippy --all-targets` : 0 avertissement.
- Captures d'écran (`crate::capture::Raster`, `ui::shots::sim_app`, `shots::shot`, test `#[ignore]` temporaire retiré après) avant de proposer la fusion.
- RESET envoie toujours `Cmd::SoftReset` (inchangé).

## Review Focus
1. Plusieurs messages en même temps (alarme + entretien + DRY RUN) : la zone montre le rouge, « +2 », la fenêtre les trois.
2. RESET pendant une alarme : `fault` / notes effacés, l'alarme reste tant que `self.alarm` est `Some`.
3. Placement puis changement de page ou CYCLE START : le placement est annulé, le texte est intact.
4. Placement dans un programme d'une ligne / à la toute fin (`at == nombre de lignes`) : pas de panique, bloc à la fin.
5. Fenêtre minimale 1260 px : la zone ne pousse pas BLOCK DELETE hors de la barre (texte coupé avec « … »).

---

### Task 1: messages calculés et effacement par RESET (#36, logique)

**Files:** Modify `src/ui.rs` (structs près de `ReportNote` l. ~667, champs `App`, `UiAct::Reset` l. ~3219, `Msg::Text` l. ~2876), tests dans `mod tests`.

**Interfaces — Produces:**
- `#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)] enum NoteLevel { Error, Warn, Info }`
- `#[derive(Clone, Copy, PartialEq, Debug)] enum NoteKind { Fault, Alarm, Blocked, Routine, OpPause, PauseAsked, SingleBlock, DryRun, StartRefused, Maintenance, Locked, Report, Firmware }`
- `struct Note { level: NoteLevel, kind: NoteKind, text: String }`
- `fn notes(&self) -> Vec<Note>` trié par `level` (tri stable : ordre de déclaration dans `kind` à niveau égal).
- `UiAct::ClearNotes` : efface les messages « à lire » **sans** `Cmd::SoftReset` ; `UiAct::Reset` fait la même chose en plus du reset.
- nouveau champ `fw_msgs: Vec<String>` (les `[MSG:…]`, 5 au plus, les plus récents ; `Pgm End` ignoré).

- [ ] **Step 1: tests qui échouent**
```rust
#[test]
fn zone_messages_ordre_et_reset() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    assert!(app.notes().is_empty());
    app.settings.dry_z = 10.0; app.dry_run = Some(10.0);
    app.alarm = Some(1);
    app.fault = Some("ligne 3".into());
    app.start_note = Some(("passe en MEMORY".into(), Instant::now() - Duration::from_secs(60)));
    app.fw_msgs.push("Caution: Unlocked".into());
    let n = app.notes();
    assert_eq!(n[0].level, NoteLevel::Error);
    assert!(n.iter().any(|x| x.kind == NoteKind::StartRefused), "plus de disparition après 5 s");
    assert!(n.iter().any(|x| x.kind == NoteKind::Firmware));
    act(&mut app, &ctx, UiAct::Reset);
    let n = app.notes();
    assert!(n.iter().all(|x| !matches!(x.kind, NoteKind::Fault | NoteKind::StartRefused | NoteKind::Firmware | NoteKind::Report)));
    assert!(n.iter().any(|x| x.kind == NoteKind::Alarm), "l'alarme reste tant qu'elle dure");
    assert!(n.iter().any(|x| x.kind == NoteKind::DryRun));
    // CLEAR : mêmes messages effacés, rien envoyé à la machine (pas de homing)
    app.fault = Some("x".into());
    act(&mut app, &ctx, UiAct::ClearNotes);
    assert!(app.notes().iter().all(|x| x.kind != NoteKind::Fault));
}
```
- [ ] **Step 2:** `cargo test zone_messages_ordre_et_reset` → FAIL (types / `notes` inexistants).
- [ ] **Step 3:** implémenter `notes()` à partir des conditions exactes de `banner()` (sans les délais de 5 s / 10 s), le champ `fw_msgs` (rempli dans `Msg::Text` en plus de `hist`), et dans `UiAct::Reset` : `fault`, `start_note`, `report_note` à `None`, `fw_msgs.clear()`, `maint_hidden = true` — dans une fonction `clear_notes(&mut self)` appelée par `Reset` et `ClearNotes`. Le texte « Locked » (= `🔒 Programme en cours…`) uniquement si `streaming` et page verrouillée (même condition qu'en `update`).
- [ ] **Step 4:** `cargo test zone_messages` → PASS ; `cargo test` → tout vert.
- [ ] **Step 5:** commit `feat(ui): computed message list cleared by RESET (#36)`.

### Task 2: zone dans la barre + fenêtre MESSAGES, bandeaux retirés (#36, écran)

**Files:** Modify `src/ui.rs` (`top_bar` après BLOCK DELETE, `windows`, `update` : appel `self.banner` et ligne 🔒 retirés, `fn banner` supprimée), `src/i18n.rs`.

**Interfaces — Consumes:** `notes()`, `Note`, `NoteKind`. **Produces:** champ `notes_open: bool`.

- [ ] **Step 1:** dans `top_bar` rangée 2, après BLOCK DELETE : rectangle de toute la largeur restante, hauteur 40, couleur du premier `Note` (rouge `rgb(120,25,25)`, orange `rgb(110,75,10)`, info `rgb(20,90,45)` ; vide = `CARD`), texte blanc 16 px coupé (`Label::truncate`), « +N » à droite si N > 0. Clic → `notes_open = !notes_open`.
- [ ] **Step 2:** `windows()` : si `notes_open`, `egui::Window` « MESSAGES » ancrée sous la zone ; chaque note en entier avec les boutons de l'ancien bandeau correspondant (déplacés tels quels, sans OK) ; en bas un bouton `CLEAR` → `UiAct::ClearNotes` (bulle : « efface sans RESET machine ») ; la liste cliquable des lignes fautives pour `Blocked` ; le texte d'aide et les boutons M5 / M9 pour `OpPause` ; invite PROMPT en gros pour `Routine`. Fermée automatiquement quand `notes()` est vide.
- [ ] **Step 3:** supprimer `banner()` et son appel, la ligne 🔒 dans `update`, les délais `start_note` (5 s) / `report_note` (10 s). Garder `banner_frame` seulement si encore utilisé.
- [ ] **Step 4:** `cargo test` + `cargo clippy --all-targets` → vert / 0.
- [ ] **Step 5:** captures (test `#[ignore]` temporaire) : (a) aucun message, (b) alarme + entretien + DRY RUN, zone + fenêtre ouverte, (c) largeur 1260. Vérifier : page qui ne bouge pas, BLOCK DELETE visible, texte coupé proprement. Retirer le test.
- [ ] **Step 6:** commit `feat(ui): fixed message zone next to BLOCK DELETE (#36)`.

### Task 3: état de placement VPS (#34, logique)

**Files:** Modify `src/ui.rs` (`UiAct`, champs `App`, `apply`), `src/ui/vps_page.rs` (boutons), tests.

**Interfaces — Produces:**
- `#[derive(Clone, Copy, PartialEq, Debug)] enum PlaceIn { Edit, Mdi }`
- `struct Placing { target: PlaceIn, title: String, lines: Vec<String>, at: usize }`, champ `placing: Option<Placing>`
- `UiAct::VpsPlace(PlaceIn, String, Vec<String>)` (remplace `VpsInsert` et `VpsToMdi`), `UiAct::PlaceMove(i64)`, `UiAct::PlaceAt(usize)`, `UiAct::PlaceAccept`, `UiAct::PlaceCancel`
- `fn placing_preview(&self) -> Option<(String, std::ops::Range<usize>)>` : texte avec bloc inséré (`vps::insert_block(.., Insert::AtLine(at))`) et lignes du bloc.

- [ ] **Step 1: tests qui échouent**
```rust
#[test]
fn placement_vps_entree_accepte() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    app.edit.set_doc("p.nc".into(), None, "G21\nG0 X0\nM30".into(), true);
    app.edit.cursor = (4, 4); // ligne 2
    act(&mut app, &ctx, UiAct::VpsPlace(PlaceIn::Edit, "Trou".into(), vec!["G81 X1 Y1 Z-2 R1".into()]));
    assert_eq!(app.screen, Screen::Edit);
    assert_eq!(app.placing.as_ref().unwrap().at, 1);
    assert_eq!(app.edit.text, "G21\nG0 X0\nM30", "rien n'est écrit avant ENTRÉE");
    act(&mut app, &ctx, UiAct::PlaceMove(1));
    act(&mut app, &ctx, UiAct::PlaceMove(99));
    assert_eq!(app.placing.as_ref().unwrap().at, 3, "borné à la fin");
    let (_, r) = app.placing_preview().unwrap();
    assert_eq!(r, 3..6);
    act(&mut app, &ctx, UiAct::PlaceAt(2));
    act(&mut app, &ctx, UiAct::PlaceAccept);
    assert!(app.placing.is_none());
    let l: Vec<&str> = app.edit.text.lines().collect();
    assert_eq!(l[2], "(--- VPS : Trou ---)");
    assert_eq!(l.last(), Some(&"M30"));
}

#[test]
fn placement_vps_annule_et_mdi_vide() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    app.edit.set_doc("p.nc".into(), None, "G0 X0\nM30".into(), true);
    act(&mut app, &ctx, UiAct::VpsPlace(PlaceIn::Edit, "T".into(), vec!["G0 X5".into()]));
    act(&mut app, &ctx, UiAct::Reset);
    assert!(app.placing.is_none());
    assert_eq!(app.edit.text, "G0 X0\nM30");
    // MDI vide : insertion directe
    app.mdi.clear();
    act(&mut app, &ctx, UiAct::VpsPlace(PlaceIn::Mdi, "T".into(), vec!["G0 X5".into()]));
    assert!(app.placing.is_none());
    assert!(app.mdi.contains("G0 X5"));
    assert_eq!(app.screen, Screen::Mdi);
    // MDI non vide : placement, départ à la fin
    act(&mut app, &ctx, UiAct::VpsPlace(PlaceIn::Mdi, "U".into(), vec!["G0 X6".into()]));
    assert_eq!(app.placing.as_ref().unwrap().at, app.mdi.split('\n').count());
}
```
- [ ] **Step 2:** `cargo test placement_vps` → FAIL.
- [ ] **Step 3:** implémenter. `VpsPlace` : ignoré si `streaming` ; cible vide → insertion directe (EDIT : comme l'ancien `VpsInsert` ; MDI : `insert_block` sur `self.mdi`) ; sinon `placing = Some(..)`, `at` = ligne du curseur EDIT ou nombre de lignes MDI ; `screen` = Edit / Mdi. `PlaceMove(d)` borné à `0..=nlignes`. `PlaceAccept` : EDIT → même code que l'ancien `VpsInsert` (`replace_text`, `goto_line`, `status`, `log`) ; MDI → `self.mdi = insert_block(..).0`. `PlaceCancel` et `UiAct::Reset` → `placing = None`. Annuler aussi dans `CycleStart` et quand `self.screen` n'est plus la cible (fin de `update`). Mettre à jour le test `edit_egal_memory` (partie VPS) pour passer par `VpsPlace` + `PlaceAt` + `PlaceAccept`.
- [ ] **Step 4:** `cargo test` → vert.
- [ ] **Step 5:** commit `feat(vps): place the toolpath at the cursor, ENTER to accept (#34)`.

### Task 4: aperçu dans EDIT / MDI, touches, boutons VPS (#34, écran)

**Files:** Modify `src/ui.rs` (`screen_edit`, `screen_mdi`, `keys`), `src/ui/vps_page.rs`, `src/vps.rs` (code mort), `src/i18n.rs`.

**Interfaces — Consumes:** `placing`, `placing_preview()`, les `UiAct::Place*`.

- [ ] **Step 1:** page VPS : boutons `ADD TO PROGRAM` (`VpsPlace(Edit, ..)`, actif si `ok`) et `ADD TO MDI` (`VpsPlace(Mdi, ..)`, actif si `res.is_ok()`), `TO LIST PROG` inchangé ; retirer GENERATE TO MDI, INSERT AT, BEFORE M30, liste des opérations, champ `vps_ops`.
- [ ] **Step 2:** EDIT / MDI : si `placing` vise la page, à la place du `TextEdit`, un bandeau orange dans la page « PLACER LE BLOC VPS : ↑ ↓ ou clic · ENTRÉE accepter · RESET annuler » + boutons `ACCEPT` / `CANCEL`, puis le texte de `placing_preview()` en lecture seule (même police et numéros de ligne), lignes du bloc surlignées avec `mark_lines` (orange `rgb(110,75,10)`), défilement pour garder le bloc visible ; clic sur une ligne hors bloc → `PlaceAt(ligne d'origine)`.
- [ ] **Step 3:** clavier pendant le placement (dans `keys`, avant les raccourcis) : ↑ / ↓ → `PlaceMove(∓1)`, Page ↑ / Page ↓ → `PlaceMove(∓10)`, Entrée → `PlaceAccept`, Échap → `PlaceCancel` (événements consommés).
- [ ] **Step 4:** supprimer `vps::operations`, `vps::Op`, `Insert::BeforeEnd` et leurs tests s'ils ne servent plus (`grep`).
- [ ] **Step 5:** `cargo test` + `cargo clippy --all-targets` → vert / 0.
- [ ] **Step 6:** captures : page VPS (3 boutons), EDIT en placement (bloc surligné au milieu), MDI en placement. Retirer le test temporaire.
- [ ] **Step 7:** commit `feat(vps): ADD TO PROGRAM / ADD TO MDI with a live preview (#34)`.
