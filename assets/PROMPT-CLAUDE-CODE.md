# Intégrer l'identité VANADIUM NC : consigne à coller dans Claude Code

Copie le dossier `vanadium-assets/` dans `assets/` à la racine du projet, puis colle ceci dans Claude Code :

```
Le logiciel s'appelle maintenant VANADIUM NC. Applique son identité visuelle
sans changer le fonctionnement machine (les tests doivent passer avant et après).
Fais un commit Git avant de commencer.

1. Thème
   - Ajoute src/theme.rs (fourni dans assets/theme.rs) et appelle
     theme::appliquer(&cc.egui_ctx) au démarrage.
   - Remplace les couleurs codées en dur dans ui.rs par les constantes de theme.rs
     (CYCLE_START, FEED_HOLD, RESET, couleur_etat() pour Idle/Run/Hold/Alarm).

2. Logo
   - Ajoute egui_extras (même version qu'egui, feature "image") et image
     (feature "png") dans Cargo.toml, et appelle
     egui_extras::install_image_loaders(&cc.egui_ctx).
   - Bandeau du haut : à gauche, assets/vanadium-bandeau-sombre.png
     (egui::Image avec include_image!, hauteur 36 px) ; au centre, la page
     active (MEMORY, MDI, EDIT, OFFSET, TOOL, VPS) ; à droite, l'état machine
     dans un bloc de la couleur couleur_etat() et l'unité mm/po.
   - Icône de la fenêtre : assets/vanadium-icone-sombre.png via
     eframe::icon_data::from_png_bytes + ViewportBuilder::with_icon.
   - Titre de la fenêtre : "VANADIUM NC".

3. Écran de démarrage
   - Au lancement, avant la connexion : fond FOND, logo
     assets/vanadium-logo-sombre.png centré, sous le logo la version
     (env!("CARGO_PKG_VERSION")) et le bouton Connecter.

4. Style commande industrielle
   - Rangée de touches de mode en bas (MEMORY, MDI, EDIT, OFFSET, TOOL, VPS),
     page active en ACIER avec une bordure VANADIUM.
   - DRO en police monospace, grand (28 px et plus), sur fond FOND.
   - CYCLE START vert, FEED HOLD ambre, RESET rouge : gros, toujours visibles.

5. Renomme le paquet en "vanadium-nc" dans Cargo.toml, puis lance
   cargo build --release, cargo test et cargo run --release (port SIMULATION)
   pour vérifier.
```

## Contenu du dossier

| Fichier | Usage |
|---|---|
| `vanadium-bandeau-sombre.png/.svg` | en-tête de l'interface (fond sombre) |
| `vanadium-logo-sombre.png/.svg` | écran de démarrage |
| `vanadium-icone-sombre.png/.svg` | icône de l'appli (fenêtre, bureau Ubuntu/Pi) |
| `*-clair` | documents, site, fond blanc |
| `*-mono` | gravure laser, plaque usinée sur la machine |
| `theme.rs` | thème egui 0.29 (couleurs, gros boutons tactiles, couleurs d'état) |
