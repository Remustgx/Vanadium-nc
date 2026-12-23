//! VANADIUM NC theme for egui 0.29: graphite, steel, vanadium blue.
//! Call `theme::appliquer(&cc.egui_ctx)` once at startup.

#![allow(dead_code)] // full palette, even the shades not used yet

use eframe::egui::{self, vec2, Color32, Rounding, Stroke, Visuals};

// ── Palette taken from the logo ────────────────────────────────────────────
pub const FOND: Color32 = Color32::from_rgb(0x0B, 0x10, 0x15); // main background
pub const PANNEAU: Color32 = Color32::from_rgb(0x15, 0x1C, 0x23); // logo graphite
pub const PANNEAU_HAUT: Color32 = Color32::from_rgb(0x27, 0x32, 0x3C); // buttons, cards
pub const BORDURE: Color32 = Color32::from_rgb(0x34, 0x42, 0x4E);
pub const ACIER: Color32 = Color32::from_rgb(0x47, 0x66, 0x77); // logo steel blue
pub const VANADIUM: Color32 = Color32::from_rgb(0x6F, 0x93, 0xA8); // accent, selection
pub const GRIS: Color32 = Color32::from_rgb(0x76, 0x7E, 0x83);
pub const TEXTE: Color32 = Color32::from_rgb(0xE6, 0xE9, 0xEC);
pub const TEXTE_DOUX: Color32 = Color32::from_rgb(0xB2, 0xB5, 0xB9);

/// Vanadium lit up: live values, edge of the active key.
pub const VIF: Color32 = Color32::from_rgb(0xA9, 0xD8, 0xF0);

// ── Machine states: the four colors vanadium takes in solution, from V(II) to V(V).
//    Red is not one of them: it is kept for alarms.
pub const ETAT_MANUEL: Color32 = Color32::from_rgb(0x8C, 0x6F, 0xD6); // V(II) violet: jog, homing
pub const ETAT_RUN: Color32 = Color32::from_rgb(0x2B, 0x9E, 0x5B); // V(III) green
pub const ETAT_IDLE: Color32 = Color32::from_rgb(0x2F, 0x84, 0xBD); // V(IV) blue: ready
pub const ETAT_HOLD: Color32 = Color32::from_rgb(0xF0, 0xB4, 0x29); // V(V) yellow
pub const ETAT_ALARME: Color32 = Color32::from_rgb(0xD6, 0x3B, 0x3B); // red

// Action buttons
pub const CYCLE_START: Color32 = ETAT_RUN;
pub const FEED_HOLD: Color32 = ETAT_HOLD;
pub const RESET: Color32 = ETAT_ALARME;

pub fn appliquer(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    let r = Rounding::same(3.0); // almost square corners: machine look

    v.override_text_color = Some(TEXTE);
    v.panel_fill = PANNEAU;
    v.window_fill = PANNEAU;
    v.window_stroke = Stroke::new(1.0_f32, BORDURE);
    v.window_rounding = r;
    v.extreme_bg_color = FOND; // text fields, console, DRO
    v.faint_bg_color = PANNEAU_HAUT;
    v.selection.bg_fill = ACIER;
    v.selection.stroke = Stroke::new(1.5_f32, TEXTE);
    v.hyperlink_color = VANADIUM;
    v.warn_fg_color = ETAT_HOLD;
    v.error_fg_color = ETAT_ALARME;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANNEAU;
    w.noninteractive.weak_bg_fill = PANNEAU;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDURE);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXTE_DOUX);

    w.inactive.bg_fill = PANNEAU_HAUT;
    w.inactive.weak_bg_fill = PANNEAU_HAUT;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, BORDURE);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXTE);

    w.hovered.bg_fill = BORDURE;
    w.hovered.weak_bg_fill = BORDURE;
    w.hovered.bg_stroke = Stroke::new(1.5_f32, VANADIUM);
    w.hovered.fg_stroke = Stroke::new(1.5_f32, TEXTE);

    w.active.bg_fill = ACIER;
    w.active.weak_bg_fill = ACIER;
    w.active.bg_stroke = Stroke::new(2.0_f32, VANADIUM);
    w.active.fg_stroke = Stroke::new(2.0_f32, TEXTE);

    w.open.bg_fill = PANNEAU_HAUT;
    w.open.weak_bg_fill = PANNEAU_HAUT;

    for s in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        s.rounding = r;
    }
    ctx.set_visuals(v);

    // Big buttons for touch (Pi 4) and fingers covered in chips
    ctx.style_mut(|s| {
        s.spacing.button_padding = vec2(14.0, 10.0);
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.interact_size = vec2(48.0, 44.0);
        s.spacing.scroll.bar_width = 14.0;
    });
}

/// Status bar color from the GRBL state (Idle, Run, Hold, Alarm…).
pub fn couleur_etat(etat: &str) -> Color32 {
    match etat {
        e if e.starts_with("Run") => ETAT_RUN,
        e if e.starts_with("Jog") || e.starts_with("Home") => ETAT_MANUEL,
        e if e.starts_with("Hold") || e.starts_with("Door") => ETAT_HOLD,
        e if e.starts_with("Alarm") => ETAT_ALARME,
        _ => ETAT_IDLE,
    }
}

/// Secondary text (labels, inactive values): between GRIS and TEXTE_DOUX.
pub const TEXTE_DIM: Color32 = Color32::from_rgb(0x93, 0x9B, 0xA1);
/// Cards: between PANNEAU and PANNEAU_HAUT.
pub const CARTE: Color32 = Color32::from_rgb(0x1B, 0x24, 0x2C);
/// Input fields: one step below FOND.
pub const CHAMP: Color32 = Color32::from_rgb(0x07, 0x0B, 0x0F);
