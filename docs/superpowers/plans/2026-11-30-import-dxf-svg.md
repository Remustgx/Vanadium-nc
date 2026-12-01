# Import DXF / SVG (#30) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A 9th VPS template, IMPORT DXF/SVG, that reads a drawing, recognises its contours, and writes the toolpath (offset, pocket with islands, on-line, tabs) as plain G0/G1/G2/G3.

**Architecture:** New pure module `src/drawing.rs` (reading, chaining, units, classification) on top of `cavalier_contours` polylines with bulges. `vps.rs` gets `Template::Import` (copyable settings only) and `generate_with(t, c, Option<&Imported>)`; the drawing itself (`drawing::Imported`: name, contours, roles, unit, rev) lives in `App` and its `rev` + roles go into the page cache key. The page (`src/ui/vps_page.rs`) gets the form, the contour list and a sketch of the drawing.

**Tech Stack:** Rust, egui 0.29, `dxf` 0.6.2 (desktop only: its `uuid` does not build for wasm), `usvg` 0.50 (`default-features = false`), `cavalier_contours` 0.9.

**Spec:** docs/superpowers/specs/2026-11-30-import-dxf-svg-design.md

## Global Constraints

- GRBL 1.1: never write `G41`/`G42`, no new G-code word; output is G0/G1/G2/G3 only.
- Z0 = top of the part, depth positive; tool, feeds, safe Z, WCS, climb from `Common`.
- Climb (M3): OUTSIDE clockwise (G2), INSIDE / POCKET counterclockwise (G3); conventional: the opposite.
- A contour that cannot be offset is an error naming the contour number, never a silent approximation.
- Text through `tr("…")` + `TABLE` in `src/i18n.rs`, or `t!("fr", "en")`; buttons in English. `drawing.rs` added to the sources of `tous_les_textes_sont_traduits`.
- Units offered: mm, cm, dm, m, po, pied, verge; preselected from the file; unknown → mm + warning.
- Open contours: ON LINE or IGNORE only; checkbox "machine ON LINE" (on by default) and their own depth (default 0.5 mm).
- Tabs on OUTSIDE only; count, width, height; shape RECT or TRAPEZOID (default TRAPEZOID).
- POCKET: closed contours directly inside it are islands left uncut.
- `cargo test` green, `cargo clippy --all-targets` 0 warnings, `cargo check --target wasm32-unknown-unknown` builds.

## Rulings (spec open points)

- Drawing kept in `App` (`vps_drawing: Option<Imported>`); cache key = template + common + rev + roles + unit.
- Béziers (SVG), ELLIPSE and SPLINE (DXF): fitted with arcs by subdivision (arc through start / middle / end, accepted when quarter points are within 0.01 mm, else split in two; straight when collinear) → circles in SVG stay G2/G3.
- Chaining / closing tolerance 0.01 mm (expressed in file units of the preselected unit).
- DXF INSERT (blocks), TEXT, MTEXT, HATCH, DIMENSION, POINT, 3D entities: ignored with one note per kind.
- Nesting: even depth → OUTSIDE, odd → INSIDE.
- Order: INSIDE / POCKET / ON LINE first, OUTSIDE last; nearest start first inside a group; all Z passes of a contour before the next.
- Placement box: contours not IGNORE.
- Start of a closed contour: middle of its longest straight segment (else its first vertex).
- ON LINE depth applies to every ON LINE contour (open or closed); open = one way each pass (lift, rapid back, plunge).
- Pocket rings: from the centre out, lift + rapid + plunge between rings (no link move crossing an island); note "fraise qui coupe au centre".
- Trapezoid tab: 45° ramps outside the flat top (flat top on the toolpath = width + Ø).
- Tabs keep away from corners (tangent break > 10°, or offset join arcs of radius ≤ r) and from the start point by width/2 + Ø (+ ramp).
- No click-on-sketch selection.

## Review Focus

- Arc direction after offset/orientation: a DXF circle drawn CCW used as OUTSIDE must come out G2 in climb → test `exterieur_en_g2_interieur_en_g3`.
- SVG with a viewBox and width in mm: size must be in mm, not px → test `svg_unites_viewbox_mm`.
- LINEs in random order / reversed directions must chain into one closed contour → test `chainage_lignes_en_vrac`.
- Tool larger than a hole → error with the contour number → test `trou_trop_petit_erreur_numero`.
- Empty / garbage file → readable error, no panic → test `fichier_illisible`.

---

### Task 1: Read DXF / SVG into contours (`src/drawing.rs`)

**Files:** Create `src/drawing.rs`; modify `src/main.rs` (`mod drawing;`), `Cargo.toml`.

**Interfaces — Produces:**
- `pub enum Unit { Mm, Cm, Dm, M, Inch, Foot, Yard }` with `ALL`, `fn mm(self) -> f64`, `fn label(self) -> &'static str` ("mm","cm","dm","m","po"/"in","pied"/"ft","verge"/"yd").
- `pub struct Drawing { pub contours: Vec<Polyline<f64>>, pub unit: Option<Unit>, pub notes: Vec<String> }`
- `pub fn load(name: &str, bytes: &[u8]) -> Result<Drawing, String>` (by extension), `load_dxf`, `load_svg`, `fn chain(pieces, tol) -> Vec<Polyline<f64>>`.

- [ ] Tests (fail first): `dxf_carre_et_trou` (4 LINEs + CIRCLE, `$INSUNITS 4` → 2 closed contours, unit Mm, hole keeps bulges), `chainage_lignes_en_vrac`, `dxf_pouces` (`$INSUNITS 1` → Inch), `dxf_sans_unite` (None), `svg_carre_et_trou` (rect 50 mm + circle Ø10: 2 closed, circle made of arcs, Y flipped), `svg_unites_viewbox_mm`, `ligne_ouverte`, `fichier_illisible`.
- [ ] Implement; run `cargo test drawing`; commit.

### Task 2: Classification and placement

**Interfaces — Produces:** `pub enum Role { Outside, Inside, OnLine, Pocket, Ignore }`; `pub fn classify(contours: &[Polyline<f64>]) -> Vec<Role>`; `pub struct Imported { name, drawing, roles, unit: Unit, rev: u64 }` with `Imported::new(name, drawing)`.

- [ ] Tests: `reconnaissance_auto` (square + hole + open line + part inside the hole → Outside, Inside, OnLine, Outside).
- [ ] Implement with `contains`; commit.

### Task 3: Toolpath generation (`vps.rs`)

**Interfaces — Produces:** `Template::Import { anchor, x, y, overlap, tabs: u32, tab_w, tab_h, tab_shape: TabShape, on_line: bool, on_line_depth }`, `pub enum TabShape { Rect, Trapezoid }`, `pub fn generate_with(t, c, d: Option<&Imported>) -> Result<Generated, String>`; `generate(t, c)` = `generate_with(t, c, None)`; `Out::pline`.

- [ ] Tests: `import_decalage_et_ordre` (outside box = 50 + Ø, hole offset by r, hole before square, hole in G3 not G1, `(CONTOUR 2 INSIDE)` comment), `exterieur_en_g2_interieur_en_g3`, `import_unites` (Inch drawing in mm program × 25.4), `import_neuf_references`, `trou_trop_petit_erreur_numero`, `import_verifications` (all IGNORE, open set OUTSIDE, tab height ≥ depth, no file), `poche_avec_ilot` (island never cut), `sur_la_ligne_profondeur_propre` (open line at its own depth, unchecked → not machined), `attaches` (4 tabs, none near a corner, Z up only below tab top, both shapes), existing GRBL tests cover Import with a drawing.
- [ ] Implement; commit.

### Task 4: Page

**Files:** `src/ui.rs` (`BrowseFor::Drawing`, `UiAct::DrawingFile`, `vps_drawing`), `src/ui/vps_page.rs`, `src/i18n.rs`.

- [ ] Test `import_dessin_depuis_fichier` (UiAct::DrawingFile on a temp SVG fills `vps_drawing`, generation OK, ADD TO PROGRAM title `IMPORT <name>`).
- [ ] Form, contour list, sketch, buttons (title `IMPORT <name>`, file `vps-import-<name>.nc`).
- [ ] Temporary #[ignore] screenshot test at 1440x900 and 1260x740 (FR + EN), look at each PNG, fix, remove; commit.

### Task 5: Whole-branch review and fixes.
