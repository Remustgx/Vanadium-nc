//! LIST PROG page: programs in the machine folder (like the memory
//! of an industrial control). Copy in (USB stick, other folder), load into MEMORY,
//! open in EDIT, copy out, rename, delete.

use super::*;
use std::time::SystemTime;

pub(super) struct LpEntry {
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Chosen file: lines and analysis, for the preview.
pub(super) struct LpPreview {
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
    pub raw: Vec<String>,
    pub an: Analysis,
}

pub(super) struct ListProg {
    pub entries: Vec<LpEntry>,
    pub sel: Option<String>,
    /// SELECT mode (#29): a tap ticks / unticks the program instead of opening it.
    pub multi: bool,
    /// Programs ticked in SELECT mode.
    pub marked: std::collections::BTreeSet<String>,
    pub rename: String,
    pub scanned: Option<Instant>,
    pub preview: Option<LpPreview>,
    pub gfx: Gfx,
    pub msg: String,
}

impl ListProg {
    pub fn new() -> Self {
        Self {
            entries: vec![],
            sel: None,
            multi: false,
            marked: std::collections::BTreeSet::new(),
            rename: String::new(),
            scanned: None,
            preview: None,
            gfx: Gfx {
                yaw: 0.0,
                pitch: 90f32.to_radians(),
                zoom: 1.0,
                pan: Vec2::ZERO,
                part: true,
            },
            msg: String::new(),
        }
    }
}

pub(super) const GCODE_EXTS: [&str; 8] = [
    ".nc", ".ngc", ".gcode", ".tap", ".cnc", ".txt", ".gc", ".nci",
];

pub(super) fn is_gcode(name: &str) -> bool {
    let low = name.to_lowercase();
    GCODE_EXTS.iter().any(|x| low.ends_with(x))
}

fn fmt_size(b: u64) -> String {
    if b < 1024 {
        t!("{b} o", "{b} B")
    } else if b < 1024 * 1024 {
        t!("{:.1} ko", "{:.1} kB", b as f64 / 1024.0)
    } else {
        t!("{:.1} Mo", "{:.1} MB", b as f64 / 1024.0 / 1024.0)
    }
}

fn fmt_age(t: Option<SystemTime>) -> String {
    let Some(d) = t.and_then(|t| t.elapsed().ok()) else {
        return "—".into();
    };
    let s = d.as_secs();
    match s {
        0..=59 => tr("à l'instant").into(),
        60..=3599 => t!("il y a {} min", "{} min ago", s / 60),
        3600..=86_399 => t!("il y a {} h", "{} h ago", s / 3600),
        _ => t!("il y a {} j", "{} d ago", s / 86_400),
    }
}

impl App {
    pub(super) fn prog_dir(&self) -> PathBuf {
        PathBuf::from(&self.settings.prog_dir)
    }

    /// Rescans the machine folder (creates it if needed).
    pub(super) fn lp_scan(&mut self) {
        let dir = self.prog_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.lp.msg = t!(
                "Dossier {} inaccessible : {e}",
                "Folder {} not accessible: {e}",
                dir.display()
            );
        }
        let mut v: Vec<LpEntry> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.path().is_file())
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.starts_with('.') || !is_gcode(&name) {
                            return None;
                        }
                        let md = e.metadata().ok();
                        Some(LpEntry {
                            name,
                            size: md.as_ref().map_or(0, |m| m.len()),
                            modified: md.and_then(|m| m.modified().ok()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|e| e.name.to_lowercase());
        if let Some(s) = &self.lp.sel {
            if !v.iter().any(|e| &e.name == s) {
                self.lp.sel = None;
                self.lp.preview = None;
            }
        }
        self.lp.marked.retain(|m| v.iter().any(|e| &e.name == m));
        self.lp.entries = v;
        self.lp.scanned = Some(Instant::now());
    }

    pub(super) fn lp_select(&mut self, name: String) {
        self.lp.rename = name.clone();
        self.lp.sel = Some(name);
        self.lp.preview = None;
    }

    fn lp_path(&self) -> Option<PathBuf> {
        self.lp.sel.as_ref().map(|n| self.prog_dir().join(n))
    }

    /// Copies a file into the machine folder.
    pub(super) fn lp_import(&mut self, src: &Path, overwrite: bool) {
        let Some(name) = src.file_name() else { return };
        let dst = self.prog_dir().join(name);
        if dst == src {
            self.lp.msg = tr("Ce fichier est déjà dans le dossier de la machine").into();
            return;
        }
        if dst.exists() && !overwrite {
            self.confirm = Some(Confirm {
                title: tr("Remplacer le programme ?").into(),
                text: t!(
                    "{} existe déjà dans LIST PROG.\n\nLe remplacer par\n{} ?",
                    "{} already exists in LIST PROG.\n\nReplace it with\n{}?",
                    name.to_string_lossy(),
                    src.display()
                ),
                action: ConfirmAct::Import(src.to_path_buf()),
            });
            return;
        }
        let _ = std::fs::create_dir_all(self.prog_dir());
        match std::fs::copy(src, &dst) {
            Ok(_) => {
                if let Some(d) = src.parent() {
                    self.settings.last_dir = d.to_string_lossy().to_string();
                }
                self.lp.msg = t!(
                    "Copié dans LIST PROG : {}",
                    "Copied into LIST PROG: {}",
                    name.to_string_lossy()
                );
                self.lp_scan();
                self.lp_select(name.to_string_lossy().to_string());
            }
            Err(e) => self.lp.msg = t!("Copie impossible : {e}", "Copy failed: {e}"),
        }
    }

    /// Copies the chosen program to another folder (USB stick...).
    pub(super) fn lp_export(&mut self, src: &Path, dir: &Path) {
        let Some(name) = src.file_name() else { return };
        let dst = dir.join(name);
        if dst.exists() {
            self.lp.msg = t!(
                "{} existe déjà : rien n'a été copié",
                "{} already exists: nothing was copied",
                dst.display()
            );
            return;
        }
        match std::fs::copy(src, &dst) {
            Ok(_) => self.lp.msg = t!("Copié vers {}", "Copied to {}", dst.display()),
            Err(e) => self.lp.msg = t!("Copie impossible : {e}", "Copy failed: {e}"),
        }
    }

    fn lp_rename(&mut self, old: &str, new: &str) {
        let new = new.trim();
        let new = if new.contains('.') {
            new.to_string()
        } else {
            format!("{new}.nc")
        };
        if new.is_empty() || new.contains('/') || new.starts_with('.') {
            self.lp.msg = tr("Nom invalide").into();
            return;
        }
        if !is_gcode(&new) {
            self.lp.msg = t!(
                "Extension non reconnue (utiliser {})",
                "Unknown extension (use {})",
                GCODE_EXTS.join(" ")
            );
            return;
        }
        let (a, b) = (self.prog_dir().join(old), self.prog_dir().join(&new));
        if b.exists() {
            self.lp.msg = format!("{new} existe déjà");
            return;
        }
        match std::fs::rename(&a, &b) {
            Ok(()) => {
                if let Some(p) = self.prog.as_mut().filter(|p| p.path.as_ref() == Some(&a)) {
                    p.path = Some(b.clone());
                    p.name = new.clone();
                }
                if self.edit.path.as_ref() == Some(&a) {
                    self.edit.path = Some(b.clone());
                    self.edit.name = new.clone();
                }
                self.lp.msg = t!("Renommé : {old} → {new}", "Renamed: {old} → {new}");
                self.lp_scan();
                self.lp_select(new);
            }
            Err(e) => self.lp.msg = t!("Renommage impossible : {e}", "Rename failed: {e}"),
        }
    }

    /// SELECT mode: ticks or unticks a program.
    pub(super) fn lp_toggle_mark(&mut self, name: &str) {
        if !self.lp.marked.remove(name) {
            self.lp.marked.insert(name.to_string());
        }
    }

    /// DELETE (n): one confirmation listing the ticked programs.
    pub(super) fn lp_ask_delete_marked(&mut self) {
        if self.lp.marked.is_empty() {
            return;
        }
        let dir = self.prog_dir();
        let paths: Vec<PathBuf> = self.lp.marked.iter().map(|n| dir.join(n)).collect();
        let list: Vec<String> = self.lp.marked.iter().map(|n| format!("  {n}")).collect();
        self.confirm = Some(Confirm {
            title: t!(
                "Supprimer {} programmes ?",
                "Delete {} programs?",
                paths.len()
            ),
            text: t!(
                "{}\n\n{}\n\nCes fichiers seront effacés du disque.",
                "{}\n\n{}\n\nThese files will be erased from the disk.",
                dir.display(),
                list.join("\n")
            ),
            action: ConfirmAct::DeleteMany(paths),
        });
    }

    /// A deleted file: MEMORY and EDIT keep their text but are no longer linked to it.
    fn lp_unlink(&mut self, path: &Path) {
        if let Some(p) = self
            .prog
            .as_mut()
            .filter(|p| p.path.as_deref() == Some(path))
        {
            p.path = None;
        }
        if self.edit.path.as_deref() == Some(path) {
            self.edit.path = None;
            self.edit.dirty = true;
        }
    }

    /// Deletes (after confirmation) several programs from the machine folder.
    pub(super) fn lp_delete_many(&mut self, paths: &[PathBuf]) {
        let mut done = 0;
        let mut failed: Vec<String> = Vec::new();
        for path in paths {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            match std::fs::remove_file(path) {
                Ok(()) => {
                    self.lp_unlink(path);
                    done += 1;
                }
                Err(e) => failed.push(format!("{name} ({e})")),
            }
        }
        self.lp.msg = if failed.is_empty() {
            t!("Supprimés : {} programmes", "Deleted: {} programs", done)
        } else {
            t!(
                "Supprimés : {} · impossible : {}",
                "Deleted: {} · failed: {}",
                done,
                failed.join(", ")
            )
        };
        self.lp.marked.clear();
        self.lp.sel = None;
        self.lp.preview = None;
        self.lp_scan();
    }

    /// Deletes (after confirmation) a program from the machine folder.
    pub(super) fn lp_delete(&mut self, path: &Path) {
        match std::fs::remove_file(path) {
            Ok(()) => {
                self.lp_unlink(path);
                self.lp.msg = t!(
                    "Supprimé : {}",
                    "Deleted: {}",
                    path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                );
                self.lp.sel = None;
                self.lp.preview = None;
                self.lp_scan();
            }
            Err(e) => self.lp.msg = t!("Suppression impossible : {e}", "Delete failed: {e}"),
        }
    }

    pub(super) fn screen_listprog(&mut self, ui: &mut egui::Ui, a: &mut Acts) {
        if self
            .lp
            .scanned
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.lp_scan();
        }
        let run = self.streaming;
        let dir = self.prog_dir();

        // --- Bar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("LIST PROG").size(22.0).strong().color(ACCENT));
            ui.label(
                RichText::new(dir.display().to_string())
                    .monospace()
                    .color(DIM),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tc::btn(ui, "REFRESH", vec2(110.0, 44.0), CARD_HI, true).clicked() {
                    self.lp_scan();
                }
                // SELECT (#29): tick several programs to delete them together
                if tc::lamp(ui, "SELECT", self.lp.multi, vec2(110.0, 44.0))
                    .on_hover_text(tr(
                        "Cocher plusieurs programmes (pour les supprimer ensemble)",
                    ))
                    .clicked()
                {
                    self.lp.multi = !self.lp.multi;
                    self.lp.marked.clear();
                }
                if tc::btn(ui, "NEW", vec2(90.0, 44.0), CARD_HI, !run)
                    .on_hover_text(tr("Nouveau programme dans EDIT"))
                    .clicked()
                {
                    a.ui.push(UiAct::EditNew);
                    self.screen = Screen::Edit;
                }
                if tc::btn(ui, "COPY IN…", vec2(130.0, 44.0), tc::ACCENT_BG, !run)
                    .on_hover_text(tr(
                        "Copier un fichier (clé USB, autre dossier) dans la machine",
                    ))
                    .clicked()
                {
                    a.ui.push(UiAct::OpenBrowser(BrowseFor::Import));
                }
            });
        });
        if !self.lp.msg.is_empty() {
            ui.label(RichText::new(&self.lp.msg).color(CYAN));
        }

        let rest = ui.available_rect_before_wrap();
        let lw = (rest.width() * 0.48).floor();
        let left = Rect::from_min_size(rest.min, vec2(lw, rest.height()));
        let right = Rect::from_min_max(pos2(left.max.x + 10.0, rest.min.y), rest.max);

        // --- Program list
        let mem_path = self.prog.as_ref().and_then(|p| p.path.clone());
        let edit_path = self.edit.path.clone();
        let mut pick: Option<String> = None;
        let mut load: Option<PathBuf> = None;
        ui.allocate_new_ui(UiBuilder::new().max_rect(left), |ui| {
            egui::Frame::none().fill(FIELD).rounding(10.0).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(6.0).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                egui::Grid::new("lp-head").num_columns(3).min_col_width(80.0).show(ui, |ui| {
                    ui.label(head(tr("PROGRAMME")));
                    ui.label(head(tr("TAILLE")));
                    ui.label(head(tr("MODIFIÉ")));
                    ui.end_row();
                });
                if self.lp.entries.is_empty() {
                    ui.add_space(20.0);
                    ui.label(RichText::new(tr("Aucun programme. COPY IN… pour en ajouter, ou ENREGISTRER depuis EDIT.")).color(DIM));
                }
                egui::ScrollArea::vertical().id_salt("lp-list").auto_shrink([false; 2]).show_rows(ui, 40.0, self.lp.entries.len(), |ui, range| {
                    for i in range {
                        let e = &self.lp.entries[i];
                        let path = dir.join(&e.name);
                        let sel = if self.lp.multi { self.lp.marked.contains(&e.name) } else { self.lp.sel.as_ref() == Some(&e.name) };
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                        let p = ui.painter();
                        if sel {
                            p.rect_filled(rect, 6.0, tc::ACCENT_BG);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 6.0, CARD);
                        }
                        let mut tags = String::new();
                        if mem_path.as_ref() == Some(&path) {
                            tags += "  [MEMORY]";
                        }
                        if edit_path.as_ref() == Some(&path) {
                            tags += "  [EDIT]";
                        }
                        let name_x = if self.lp.multi {
                            p.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, if sel { "☑" } else { "☐" }, FontId::proportional(20.0), if sel { ACCENT } else { DIM });
                            40.0
                        } else {
                            10.0
                        };
                        p.text(rect.left_center() + vec2(name_x, 0.0), Align2::LEFT_CENTER, &e.name, FontId::monospace(16.0), TEXT);
                        let w = rect.width();
                        p.text(rect.left_center() + vec2(w * 0.58, 0.0), Align2::RIGHT_CENTER, fmt_size(e.size), FontId::proportional(14.0), DIM);
                        p.text(rect.left_center() + vec2(w * 0.62, 0.0), Align2::LEFT_CENTER, fmt_age(e.modified), FontId::proportional(14.0), DIM);
                        if !tags.is_empty() {
                            p.text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, tags.trim(), FontId::proportional(13.0), Color32::from_rgb(70, 210, 100));
                        }
                        if resp.clicked() {
                            pick = Some(e.name.clone());
                        }
                        if resp.double_clicked() && !self.lp.multi {
                            load = Some(path);
                        }
                    }
                });
            });
        });
        if let Some(n) = pick.as_ref().filter(|_| self.lp.multi) {
            self.lp_toggle_mark(n);
        } else if let Some(n) = pick {
            if self.lp.sel.as_ref() != Some(&n) {
                self.lp_select(n);
            }
        }
        if let Some(p) = load.filter(|_| !run) {
            a.ui.push(UiAct::OpenFile(p));
            self.screen = Screen::Memory;
        }

        // --- SELECT mode: the ticked programs and what can be done with them
        if self.lp.multi {
            ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
                let n = self.lp.marked.len();
                ui.label(
                    RichText::new(t!("{n} programme(s) coché(s)", "{n} program(s) ticked"))
                        .size(20.0)
                        .strong(),
                );
                ui.label(
                    RichText::new(tr("Toucher un programme pour le cocher ou le décocher."))
                        .color(DIM),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if tc::btn(
                        ui,
                        "ALL",
                        vec2(90.0, 50.0),
                        CARD_HI,
                        !self.lp.entries.is_empty(),
                    )
                    .clicked()
                    {
                        self.lp.marked = self.lp.entries.iter().map(|e| e.name.clone()).collect();
                    }
                    if tc::btn(ui, "NONE", vec2(90.0, 50.0), CARD_HI, n > 0).clicked() {
                        self.lp.marked.clear();
                    }
                    if tc::btn(
                        ui,
                        &format!("DELETE ({n})"),
                        vec2(150.0, 50.0),
                        Color32::from_rgb(120, 35, 35),
                        n > 0 && !run,
                    )
                    .on_hover_text(tr(
                        "Supprimer les programmes cochés du dossier de la machine",
                    ))
                    .clicked()
                    {
                        self.lp_ask_delete_marked();
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("lp-marked")
                    .show(ui, |ui| {
                        for m in &self.lp.marked {
                            ui.label(RichText::new(m).monospace().color(TEXT));
                        }
                    });
            });
            ui.allocate_rect(rest, Sense::hover());
            return;
        }

        // --- Chosen program: preview and actions
        let sel_path = self.lp_path();
        if let Some(path) = &sel_path {
            let modified = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
            let stale = self
                .lp
                .preview
                .as_ref()
                .is_none_or(|p| &p.path != path || p.modified != modified);
            if stale {
                if let Ok(bytes) = std::fs::read(path) {
                    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
                    let raw: Vec<String> = text.lines().map(|l| l.trim_end().to_string()).collect();
                    let clean: Vec<String> = raw.iter().map(|l| gcode::clean_line(l)).collect();
                    let an = gcode::analyze_tools(
                        &clean,
                        self.settings.rapid,
                        self.kin(),
                        self.settings.serial,
                        Some(&self.tool_radii()),
                    );
                    self.lp.preview = Some(LpPreview {
                        path: path.clone(),
                        modified,
                        raw,
                        an,
                    });
                }
            }
        }
        ui.allocate_new_ui(UiBuilder::new().max_rect(right), |ui| {
            let (Some(path), Some(pv)) = (sel_path.clone(), self.lp.preview.as_ref()) else {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(tr(
                            "Choisis un programme dans la liste (double-toucher : LOAD MEMORY).",
                        ))
                        .color(DIM),
                    )
                });
                return;
            };
            let inch = self.settings.inch;
            let an = &pv.an;
            let name = self.lp.sel.clone().unwrap_or_default();
            ui.label(RichText::new(&name).size(20.0).strong());
            ui.label(
                RichText::new(t!(
                    "{} lignes · durée estimée {}",
                    "{} lines · estimated time {}",
                    pv.raw.len(),
                    fmt_secs(an.total)
                ))
                .color(DIM),
            );
            if an.has_motion {
                ui.label(
                    RichText::new(format!(
                        "X {} à {}   Y {} à {}   Z {} à {} {}",
                        fmt_len(an.min[0], inch),
                        fmt_len(an.max[0], inch),
                        fmt_len(an.min[1], inch),
                        fmt_len(an.max[1], inch),
                        fmt_len(an.min[2], inch),
                        fmt_len(an.max[2], inch),
                        ulabel(inch)
                    ))
                    .color(DIM),
                );
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if tc::big(ui, "LOAD MEMORY", vec2(170.0, 50.0), GREEN, !run)
                    .on_hover_text(tr("Charger ce programme dans MEMORY"))
                    .clicked()
                {
                    a.ui.push(UiAct::OpenFile(path.clone()));
                    self.screen = Screen::Memory;
                }
                if tc::btn(ui, "OPEN EDIT", vec2(130.0, 50.0), tc::ACCENT_BG, !run)
                    .on_hover_text(tr("Ouvrir dans EDIT"))
                    .clicked()
                {
                    a.ui.push(UiAct::EditOpen(path.clone()));
                    self.screen = Screen::Edit;
                }
                if tc::btn(ui, "COPY OUT…", vec2(130.0, 50.0), CARD_HI, !run)
                    .on_hover_text(tr("Copier vers un autre dossier (clé USB...)"))
                    .clicked()
                {
                    a.ui.push(UiAct::ExportBrowser(path.clone()));
                }
                if tc::btn(
                    ui,
                    "DELETE",
                    vec2(110.0, 50.0),
                    Color32::from_rgb(120, 35, 35),
                    !run,
                )
                .on_hover_text(tr("Supprimer du dossier de la machine"))
                .clicked()
                {
                    self.confirm = Some(Confirm {
                        title: tr("Supprimer le programme ?").into(),
                        text: t!(
                            "{}\n\nCe fichier sera effacé du disque.",
                            "{}\n\nThis file will be erased from the disk.",
                            path.display()
                        ),
                        action: ConfirmAct::Delete(path.clone()),
                    });
                }
            });
            let mut do_rename = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(tr("Nouveau nom"));
                let r = ui.add_enabled(
                    !run,
                    egui::TextEdit::singleline(&mut self.lp.rename)
                        .font(FontId::monospace(16.0))
                        .min_size(vec2(0.0, 40.0))
                        .vertical_align(egui::Align::Center)
                        .desired_width(260.0),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let changed = self.lp.rename.trim() != name && !self.lp.rename.trim().is_empty();
                if (tc::btn(ui, "RENAME", vec2(110.0, 40.0), CARD_HI, changed && !run).clicked()
                    || enter)
                    && changed
                    && !run
                {
                    do_rename = true;
                }
            });
            let h = (ui.available_height() * 0.5).floor().max(120.0);
            let w = ui.available_width();
            egui::Frame::none()
                .fill(FIELD)
                .rounding(10.0)
                .stroke(Stroke::new(1.0_f32, LINE))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_width(w - 16.0);
                    egui::ScrollArea::vertical()
                        .id_salt("lp-text")
                        .max_height(h)
                        .auto_shrink([false, true])
                        .show_rows(ui, 22.0, pv.raw.len(), |ui, range| {
                            for i in range {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{:>5}", i + 1))
                                            .monospace()
                                            .color(DIM),
                                    );
                                    let mut job =
                                        tc::gcode_job(&pv.raw[i], FontId::monospace(15.0), false);
                                    job.wrap.max_rows = 1;
                                    ui.label(job);
                                });
                            }
                        });
                });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let bw = ((w - 2.0 * 44.0 - 30.0) / 5.25).floor().clamp(30.0, 70.0);
                App::view_buttons(ui, &mut self.lp.gfx, vec2(bw, 32.0));
            });
            let sz = vec2(w, ui.available_height().max(120.0));
            let env = self.env_work();
            let hole_r = an
                .tools
                .first()
                .and_then(|n| self.tools.iter().find(|t| t.num == *n))
                .map_or(1.5, |t| t.dia as f32 / 2.0)
                .max(0.05);
            vps_page::preview(ui, sz, Some(an), &mut self.lp.gfx, env, hole_r);
            if do_rename {
                let new = self.lp.rename.clone();
                self.lp_rename(&name, &new);
            }
        });
        ui.allocate_rect(rest, Sense::hover());
    }
}
