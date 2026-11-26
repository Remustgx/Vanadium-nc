//! Thème VANADIUM NC pour egui 0.29 : graphite, acier, bleu vanadium.
//! Appeler `theme::appliquer(&cc.egui_ctx)` une fois au démarrage.

#![allow(dead_code)] // palette complète, même les teintes pas encore utilisées

use eframe::egui::{self, vec2, Color32, Rounding, Stroke, Visuals};

// ── Palette tirée du logo ────────────────────────────────────────────
pub const FOND: Color32 = Color32::from_rgb(0x12, 0x1A, 0x20); // fond principal
pub const PANNEAU: Color32 = Color32::from_rgb(0x1A, 0x23, 0x2B); // graphite du logo
pub const PANNEAU_HAUT: Color32 = Color32::from_rgb(0x24, 0x30, 0x3A); // boutons, cartes
pub const BORDURE: Color32 = Color32::from_rgb(0x34, 0x42, 0x4E);
pub const ACIER: Color32 = Color32::from_rgb(0x47, 0x66, 0x77); // bleu-acier du logo
pub const VANADIUM: Color32 = Color32::from_rgb(0x6F, 0x93, 0xA8); // accent, sélection
pub const GRIS: Color32 = Color32::from_rgb(0x76, 0x7E, 0x83);
pub const TEXTE: Color32 = Color32::from_rgb(0xE6, 0xE9, 0xEC);
pub const TEXTE_DOUX: Color32 = Color32::from_rgb(0xB2, 0xB5, 0xB9);

// ── Couleurs d'état machine (lisibles de loin, style industriel) ───────────
pub const ETAT_IDLE: Color32 = Color32::from_rgb(0x6F, 0x93, 0xA8); // bleu vanadium
pub const ETAT_RUN: Color32 = Color32::from_rgb(0x3F, 0xA3, 0x4D); // vert
pub const ETAT_HOLD: Color32 = Color32::from_rgb(0xE0, 0x9A, 0x1F); // ambre
pub const ETAT_ALARME: Color32 = Color32::from_rgb(0xD6, 0x3B, 0x3B); // rouge

// Boutons d'action
pub const CYCLE_START: Color32 = ETAT_RUN;
pub const FEED_HOLD: Color32 = ETAT_HOLD;
pub const RESET: Color32 = ETAT_ALARME;

pub fn appliquer(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    let r = Rounding::same(3.0); // coins presque carrés : look machine

    v.override_text_color = Some(TEXTE);
    v.panel_fill = PANNEAU;
    v.window_fill = PANNEAU;
    v.window_stroke = Stroke::new(1.0_f32, BORDURE);
    v.window_rounding = r;
    v.extreme_bg_color = FOND; // champs texte, console, DRO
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

    for s in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.rounding = r;
    }
    ctx.set_visuals(v);

    // Gros boutons pour le tactile (Pi 4) et les doigts pleins de copeaux
    ctx.style_mut(|s| {
        s.spacing.button_padding = vec2(14.0, 10.0);
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.interact_size = vec2(48.0, 44.0);
        s.spacing.scroll.bar_width = 14.0;
    });
}

/// Couleur du bandeau d'état selon l'état GRBL (Idle, Run, Hold, Alarm…).
pub fn couleur_etat(etat: &str) -> Color32 {
    match etat {
        e if e.starts_with("Run") || e.starts_with("Jog") || e.starts_with("Home") => ETAT_RUN,
        e if e.starts_with("Hold") || e.starts_with("Door") => ETAT_HOLD,
        e if e.starts_with("Alarm") => ETAT_ALARME,
        _ => ETAT_IDLE,
    }
}

/// Texte secondaire (étiquettes, valeurs inactives) : entre GRIS et TEXTE_DOUX.
pub const TEXTE_DIM: Color32 = Color32::from_rgb(0x93, 0x9B, 0xA1);
/// Cartes : entre PANNEAU et PANNEAU_HAUT.
pub const CARTE: Color32 = Color32::from_rgb(0x1F, 0x29, 0x32);
/// Champs de saisie : un cran sous FOND.
pub const CHAMP: Color32 = Color32::from_rgb(0x0C, 0x12, 0x17);
