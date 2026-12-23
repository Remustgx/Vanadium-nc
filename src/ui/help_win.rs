//! HELP window (#11): sheets of crate::help drawn over the current screen. HELP opens
//! the sheet of the screen, or in EDIT / MEMORY the sheet of the code on the cursor
//! line; an INDEX, a search field, links between sheets, drawn examples (COPY TO MDI).

use super::*;
use crate::help::{self, Block, Span};

pub(super) struct HelpWin {
    pub open: bool,
    pub id: &'static str,
    /// Heading to scroll to (GitHub anchor: "alarm1").
    pub anchor: Option<String>,
    /// Scroll back to the top (new sheet).
    pub top: bool,
    pub back: Vec<&'static str>,
    pub q: String,
    /// Several codes on the cursor line: the operator picks one.
    pub pick: Vec<(String, &'static str)>,
    pub gfx: Gfx,
}

impl HelpWin {
    pub fn new() -> Self {
        Self {
            open: false,
            id: help::HOME,
            anchor: None,
            top: true,
            back: vec![],
            q: String::new(),
            pick: vec![],
            gfx: Gfx {
                yaw: -35f32.to_radians(),
                pitch: 35f32.to_radians(),
                zoom: 1.0,
                pan: Vec2::ZERO,
                part: true,
                flat: false,
                side: false,
            },
        }
    }
}

/// What a click in the window asks for (done after drawing).
enum Go {
    Open(&'static str, Option<String>),
    Back,
    Mdi(String),
    Pdf,
}

/// A heading is the one an anchor points to ("alarm1" → "ALARM:1 — …", not "ALARM:10").
fn heading_is(h: &str, a: &str) -> bool {
    let k = help::anchor(h);
    k == a || k.starts_with(&format!("{a}-"))
}

fn sheet_id(name: &str) -> Option<&'static str> {
    help::SHEETS.iter().find(|s| s.0 == name).map(|s| s.0)
}

/// Spans of a paragraph, wrapped; a click on a link → `go`.
fn spans(ui: &mut egui::Ui, sp: &[Span], size: f32, go: &mut Option<Go>) {
    ui.horizontal_wrapped(|ui| spans_in(ui, sp, size, go));
}

/// Same, on one line (table cells).
fn spans_line(ui: &mut egui::Ui, sp: &[Span], size: f32, go: &mut Option<Go>) {
    ui.horizontal(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        spans_in(ui, sp, size, go)
    });
}

fn spans_in(ui: &mut egui::Ui, sp: &[Span], size: f32, go: &mut Option<Go>) {
    {
        ui.spacing_mut().item_spacing.x = 0.0;
        for s in sp {
            match s {
                Span::Text(t) => {
                    ui.label(RichText::new(t).size(size).color(TEXT));
                }
                Span::Bold(t) => {
                    ui.label(RichText::new(t).size(size).strong().color(Color32::WHITE));
                }
                Span::Italic(t) => {
                    ui.label(RichText::new(t).size(size).italics().color(DIM));
                }
                Span::Code(t) => {
                    ui.label(
                        RichText::new(t)
                            .size(size - 1.0)
                            .monospace()
                            .color(CYAN)
                            .background_color(Color32::from_rgb(20, 26, 34)),
                    );
                }
                Span::Link(t, to, anc) => {
                    let r = ui.add(
                        egui::Label::new(RichText::new(t).size(size).color(CYAN).underline())
                            .sense(Sense::click()),
                    );
                    if r.clicked() {
                        if let Some(id) = sheet_id(to) {
                            *go = Some(Go::Open(id, anc.clone()));
                        }
                    }
                }
            }
        }
    }
}

impl App {
    /// HELP button: the sheet of the code on the cursor line (EDIT, MEMORY), otherwise
    /// the sheet of the screen.
    pub(super) fn help_here(&mut self) {
        let line = match self.screen {
            Screen::Edit => {
                let c = self.edit.cursor.0;
                let n = self
                    .edit
                    .text
                    .chars()
                    .take(c)
                    .filter(|ch| *ch == '\n')
                    .count();
                self.edit.text.split('\n').nth(n).map(str::to_string)
            }
            Screen::Memory => self.prog.as_ref().and_then(|p| {
                let n = if self.streaming {
                    self.active_line()
                } else {
                    self.restart_line
                };
                p.raw.get(n).cloned()
            }),
            _ => None,
        };
        if let Some((id, anchor)) = self.help_place() {
            self.help.pick.clear();
            self.help_open(id, anchor);
            self.help.back.clear();
            return;
        }
        let name = MAIN_SCREENS
            .iter()
            .find(|(s, _)| *s == self.screen)
            .map_or("", |(_, l)| l);
        let codes = line.map(|l| help::line_codes(&l)).unwrap_or_default();
        self.help.pick.clear();
        match codes.len() {
            0 => self.help_open(help::screen_sheet(name), None),
            1 => self.help_open(codes[0].1, None),
            _ => {
                self.help_open(help::screen_sheet(name), None);
                self.help.pick = codes;
            }
        }
        self.help.back.clear();
    }

    /// Sheet (and heading) closer to what is shown than the sheet of the screen: page of
    /// MACHINE, tool table of a lathe or a plasma.
    fn help_place(&self) -> Option<(&'static str, Option<String>)> {
        if self.screen == Screen::Tool && self.settings.lathe() {
            return Some(("type-tour", Some(help::anchor(&t!("Outils", "Tools")))));
        }
        if self.screen == Screen::Tool && self.settings.plasma() {
            return Some(("type-plasma", None));
        }
        if self.screen == Screen::Vps && self.vps_tab == VpsTab::Plan {
            return Some(("vps-plan", None));
        }
        if self.screen == Screen::Vps && self.vps_tab == VpsTab::Paths {
            let k = vps_page::KINDS[self.vps_kind.min(vps_page::KINDS.len() - 1)];
            return Some(("vps-parcours", Some(help::anchor(k))));
        }
        if self.screen != Screen::Machine {
            return None;
        }
        let part = |h: &str| Some(("ecran-machine", Some(help::anchor(h))));
        match self.mach_sub {
            MachSub::Parameters if self.mach3_page() => Some(("type-mach3", None)),
            MachSub::Parameters if self.grbl_motors => Some(("moteurs", None)),
            MachSub::Parameters => part("PARAMETERS"),
            MachSub::Setting => Some(("reglages", None)),
            MachSub::Alarms => part("ALARMS"),
            MachSub::Current => part("CURRENT COMMANDS"),
            MachSub::Macros => part("MACROS"),
            MachSub::Calibration => part("CALIBRATION"),
            MachSub::Maintenance => part("MAINTENANCE"),
            MachSub::Diagnostic => Some(("diagnostic", None)),
        }
    }

    pub(super) fn help_open(&mut self, id: &'static str, anchor: Option<String>) {
        if self.help.open && self.help.id != id {
            self.help.back.push(self.help.id);
        }
        self.help.open = true;
        self.help.id = id;
        self.help.top = anchor.is_none();
        self.help.anchor = anchor;
        self.help.q.clear();
        self.help.gfx.zoom = 1.0;
        self.help.gfx.pan = Vec2::ZERO;
    }

    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        if !self.help.open {
            return;
        }
        let en = self.settings.english;
        // the start page has no file browser
        let pdf = !cfg!(target_arch = "wasm32") && self.splash_done;
        let mut open = true;
        let mut go: Option<Go> = None;
        let scr = ctx.screen_rect();
        let max_h = (scr.height() - 40.0).max(360.0);
        let w = (scr.width() - 60.0).clamp(480.0, 980.0);
        egui::Window::new(
            RichText::new(format!("HELP — {}", help::title(self.help.id, en))).strong(),
        )
        .id(egui::Id::new("help-window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size([w, max_h - 50.0])
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if tc::btn(
                    ui,
                    "INDEX",
                    vec2(110.0, 42.0),
                    CARD_HI,
                    self.help.id != help::HOME,
                )
                .clicked()
                {
                    go = Some(Go::Open(help::HOME, None));
                }
                if tc::btn(
                    ui,
                    &t!("◀ RETOUR", "◀ BACK"),
                    vec2(120.0, 42.0),
                    CARD_HI,
                    !self.help.back.is_empty(),
                )
                .clicked()
                {
                    go = Some(Go::Back);
                }
                ui.add_space(8.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.help.q)
                        .hint_text(t!(
                            "Chercher : G83, 83, débourrage…",
                            "Search: G83, 83, peck…"
                        ))
                        .font(FontId::proportional(18.0))
                        .desired_width(ui.available_width() - if pdf { 118.0 } else { 0.0 })
                        .min_size(vec2(0.0, 42.0))
                        .vertical_align(egui::Align::Center),
                );
                if pdf
                    && tc::btn(ui, "PDF", vec2(106.0, 42.0), CARD_HI, !self.streaming)
                        .on_hover_text(t!(
                            "Toute l'aide dans un fichier PDF, à copier sur une clé USB",
                            "The whole help in a PDF file, to copy to a USB key"
                        ))
                        .clicked()
                {
                    go = Some(Go::Pdf);
                }
            });
            // several codes on the line: pick one
            if !self.help.pick.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(t!("Codes de la ligne :", "Codes of the line:"))
                            .color(DIM)
                            .size(16.0),
                    );
                    for (code, id) in &self.help.pick {
                        if tc::btn(ui, code, vec2(90.0, 42.0), tc::ACCENT_BG, true).clicked() {
                            go = Some(Go::Open(id, None));
                        }
                    }
                });
            }
            ui.separator();
            let q = self.help.q.trim().to_string();
            egui::ScrollArea::vertical()
                .id_salt(("help-scroll", self.help.id, q.is_empty()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // text rows, not touch rows (buttons keep their own size)
                    ui.spacing_mut().interact_size.y = 18.0;
                    ui.spacing_mut().item_spacing.y = 5.0;
                    if self.help.top {
                        ui.scroll_to_cursor(Some(egui::Align::TOP));
                    }
                    if !q.is_empty() {
                        let hits = help::search(&q, en);
                        if hits.is_empty() {
                            ui.label(
                                RichText::new(t!(
                                    "Rien trouvé pour « {q} ».",
                                    "Nothing found for \"{q}\"."
                                ))
                                .color(DIM)
                                .size(17.0),
                            );
                        }
                        for id in hits {
                            if tc::btn(
                                ui,
                                &help::title(id, en),
                                vec2(ui.available_width().min(520.0), 42.0),
                                CARD_HI,
                                true,
                            )
                            .clicked()
                            {
                                go = Some(Go::Open(id, None));
                            }
                        }
                        return;
                    }
                    let Some(md) = help::text(self.help.id, en) else {
                        return;
                    };
                    let mut anchor = self.help.anchor.take();
                    for b in help::parse(md) {
                        match b {
                            Block::Heading(l, h) => {
                                let size = match l {
                                    1 => 26.0,
                                    2 => 21.0,
                                    _ => 18.0,
                                };
                                if l > 1 {
                                    ui.add_space(10.0);
                                }
                                let col = if l == 2 { tc::ACCENT } else { Color32::WHITE };
                                let r = ui.label(RichText::new(&h).size(size).strong().color(col));
                                if anchor.as_deref().is_some_and(|a| heading_is(&h, a)) {
                                    r.scroll_to_me(Some(egui::Align::TOP));
                                    anchor = None;
                                }
                            }
                            Block::Para(sp) => {
                                spans(ui, &sp, 17.0, &mut go);
                                ui.add_space(4.0);
                            }
                            Block::Item(ind, num, sp) => {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.0 + 22.0 * ind as f32);
                                    let mark = num.map_or("•".to_string(), |n| format!("{n}."));
                                    ui.add_sized(
                                        vec2(22.0, 22.0),
                                        egui::Label::new(
                                            RichText::new(mark).size(17.0).color(tc::ACCENT),
                                        ),
                                    );
                                    ui.vertical(|ui| spans(ui, &sp, 17.0, &mut go));
                                });
                            }
                            Block::Table(rows) => {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(16, 21, 28))
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        egui::Grid::new(ui.next_auto_id())
                                            .striped(true)
                                            .spacing(vec2(18.0, 6.0))
                                            .show(ui, |ui| {
                                                for (i, r) in rows.iter().enumerate() {
                                                    for c in r {
                                                        if i == 0 {
                                                            let t: String = c
                                                                .iter()
                                                                .map(|s| match s {
                                                                    Span::Text(t)
                                                                    | Span::Bold(t)
                                                                    | Span::Italic(t)
                                                                    | Span::Code(t)
                                                                    | Span::Link(t, _, _) => {
                                                                        t.as_str()
                                                                    }
                                                                })
                                                                .collect();
                                                            ui.label(
                                                                RichText::new(t)
                                                                    .size(15.0)
                                                                    .strong()
                                                                    .color(DIM),
                                                            );
                                                        } else {
                                                            spans_line(ui, c, 16.0, &mut go);
                                                        }
                                                    }
                                                    ui.end_row();
                                                }
                                            });
                                    });
                                ui.add_space(6.0);
                            }
                            Block::Code(lang, code) if lang == "gcode" => {
                                self.help_example(ui, &code, &mut go)
                            }
                            Block::Code(_, code) => {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(9, 12, 17))
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(code).monospace().size(15.0).color(CYAN),
                                        );
                                    });
                            }
                            Block::Image(alt, name) => {
                                if let Some(png) = help::image(&name) {
                                    let (iw, ih) = help::png_size(png);
                                    let w = (ui.available_width() - 12.0).min(iw as f32);
                                    ui.add(
                                        egui::Image::from_bytes(
                                            format!("bytes://help-{name}.png"),
                                            png,
                                        )
                                        .fit_to_exact_size(vec2(w, w * ih as f32 / iw as f32)),
                                    )
                                    .on_hover_text(alt);
                                    ui.add_space(6.0);
                                }
                            }
                            Block::Rule => {
                                ui.separator();
                            }
                        }
                    }
                });
            self.help.top = false;
        });
        if !open {
            self.help.open = false;
        }
        match go {
            Some(Go::Open(id, anc)) => {
                self.help.pick.clear();
                self.help_open(id, anc);
            }
            Some(Go::Back) => {
                if let Some(id) = self.help.back.pop() {
                    self.help.id = id;
                    self.help.top = true;
                    self.help.anchor = None;
                    self.help.pick.clear();
                }
            }
            Some(Go::Mdi(text)) => {
                self.mdi = text;
                self.screen = Screen::Mdi;
                self.help.open = false;
                self.log(t!(
                    "[HELP : exemple copié dans MDI, à essayer en simulation ou outil levé]",
                    "[HELP: example copied to MDI, try it in simulation or with the tool raised]"
                ));
            }
            Some(Go::Pdf) => {
                let f = config::dir().join(t!("aide-vanadium.pdf", "vanadium-help.pdf"));
                match std::fs::write(&f, crate::help_pdf::make(en)) {
                    Ok(()) => {
                        self.help.open = false;
                        self.browse(BrowseFor::Export);
                        if let Some(b) = &mut self.browser {
                            b.src = Some(f);
                        }
                    }
                    Err(e) => self.log(t!("[Export impossible : {e}]", "[Export failed: {e}]")),
                }
            }
            None => {}
        }
    }

    /// Example of a sheet: the code, its toolpath drawn, COPY TO MDI.
    fn help_example(&mut self, ui: &mut egui::Ui, code: &str, go: &mut Option<Go>) {
        let lines: Vec<String> = code.lines().map(gcode::clean_line).collect();
        let an = gcode::analyze_tools(&lines, self.settings.rapid, None, 0, None);
        egui::Frame::none()
            .fill(Color32::from_rgb(16, 21, 28))
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t!("EXEMPLE", "EXAMPLE"))
                        .size(14.0)
                        .strong()
                        .color(DIM),
                );
                let wide = ui.available_width() > 640.0;
                let draw = |app: &mut App, ui: &mut egui::Ui, go: &mut Option<Go>| {
                    ui.vertical(|ui| {
                        for l in code.lines() {
                            ui.label(tc::gcode_job(l, FontId::monospace(16.0), false));
                        }
                        ui.add_space(8.0);
                        if tc::btn(
                            ui,
                            &t!("COPIER EN MDI", "COPY TO MDI"),
                            vec2(190.0, 44.0),
                            tc::ACCENT_BG,
                            true,
                        )
                        .on_hover_text(t!(
                            "Met l'exemple dans MDI (rien n'est envoyé à la machine)",
                            "Puts the example in MDI (nothing is sent to the machine)"
                        ))
                        .clicked()
                        {
                            *go = Some(Go::Mdi(code.to_string()));
                        }
                    });
                    let _ = app;
                };
                let pv = |app: &mut App, ui: &mut egui::Ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            App::view_buttons(ui, &mut app.help.gfx, vec2(58.0, 34.0));
                        });
                        let w = ui.available_width().min(420.0);
                        vps_page::preview(ui, vec2(w, 250.0), Some(&an), &mut app.help.gfx, None);
                    });
                };
                if wide {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui(vec2(300.0, 0.0), |ui| draw(self, ui, go));
                        pv(self, ui);
                    });
                } else {
                    draw(self, ui, go);
                    pv(self, ui);
                }
            });
        ui.add_space(6.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HELP opens the sheet of the code on the cursor line (EDIT, MEMORY), a choice when
    /// the line has several, the screen sheet otherwise.
    #[test]
    fn help_selon_ecran_et_ligne() {
        let mut app = super::super::tests::test_app();
        app.screen = Screen::Jog;
        app.help_here();
        assert!(app.help.open && app.help.id == "ecran-jog");
        // MACHINE: the sheet or the heading of the page, which exists in both languages
        for en in [false, true] {
            app.settings.english = en;
            app.screen = Screen::Machine;
            for (sub, name) in MACH_SUBS {
                app.mach_sub = sub;
                app.help_here();
                let md = help::text(app.help.id, en).unwrap();
                if let Some(a) = &app.help.anchor {
                    assert!(
                        help::parse(md)
                            .iter()
                            .any(|b| matches!(b, Block::Heading(_, h) if heading_is(h, a))),
                        "{name}: {a}"
                    );
                }
            }
            assert_eq!(app.help.id, "diagnostic");
            // VPS: the heading of the template shown
            (app.screen, app.vps_tab) = (Screen::Vps, VpsTab::Paths);
            for (k, name) in vps_page::KINDS.iter().enumerate() {
                app.vps_kind = k;
                app.help_here();
                assert_eq!(app.help.id, "vps-parcours");
                let blocks = help::parse(help::text(app.help.id, en).unwrap());
                assert!(
                    blocks
                        .iter()
                        .any(|b| matches!(b, Block::Heading(_, h) if h == name)),
                    "{name}"
                );
            }
            app.vps_tab = VpsTab::Probe;
        }
        app.settings.english = false;
        app.mach_sub = MachSub::Current;
        // every screen has its own sheet, never the index
        let mut ids = std::collections::HashSet::new();
        for (s, name) in MAIN_SCREENS {
            let id = help::screen_sheet(name);
            assert!(id != help::HOME && ids.insert(id), "{name}: {id}");
            if !matches!(s, Screen::Edit | Screen::Memory) {
                app.screen = s;
                app.help_here();
                assert_eq!(app.help.id, id, "{name}");
            }
        }
        app.edit.set_doc(
            "t.nc".into(),
            None,
            "G21 G90\nT2 M6 S9000 M3\nG98 G83 X1 Y1 Z-5 R1 Q1 F100".into(),
            true,
        );
        app.screen = Screen::Edit;
        app.edit.cursor = (10, 10);
        app.help_here();
        assert_eq!(
            app.help
                .pick
                .iter()
                .map(|p| p.0.as_str())
                .collect::<Vec<_>>(),
            vec!["M6", "M3"]
        );
        // G98 and G83 both have a sheet (lot 2): the choice is offered
        app.edit.cursor = (30, 30);
        app.help_here();
        assert_eq!(
            app.help
                .pick
                .iter()
                .map(|p| p.0.as_str())
                .collect::<Vec<_>>(),
            vec!["G98", "G83"]
        );
        app.load_text("p.nc".into(), None, "G21\nG2 X1 Y0 I0.5 J0 F100\nM30");
        app.screen = Screen::Memory;
        app.restart_line = 1;
        app.help_here();
        assert_eq!(app.help.id, "g02");
    }

    /// The "? HELP" of an alarm finds its heading in both languages (ALARM:1 is not ALARM:10).
    #[test]
    fn aide_des_alarmes() {
        for en in [false, true] {
            let heads: Vec<String> = help::parse(help::text("alarmes", en).unwrap())
                .into_iter()
                .filter_map(|b| {
                    if let Block::Heading(_, h) = b {
                        Some(h)
                    } else {
                        None
                    }
                })
                .collect();
            for n in 1..=10 {
                let hits: Vec<&String> = heads
                    .iter()
                    .filter(|h| heading_is(h, &format!("alarm{n}")))
                    .collect();
                assert_eq!(hits.len(), 1, "ALARM:{n} ({en}): {hits:?}");
            }
            let err = help::anchor(if en {
                "Common errors"
            } else {
                "Erreurs fréquentes"
            });
            assert!(heads.iter().any(|h| heading_is(h, &err)), "errors table");
        }
    }
}
