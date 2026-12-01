# Insertion VPS au curseur, ENTRÉE pour accepter (#34) — design court

## Intention
Depuis le VPS, « ajouter au programme » ou « ajouter en MDI » : VANADIUM passe sur EDIT ou MDI, l'opérateur place le bloc à l'endroit voulu, et **ENTRÉE** accepte. Comme sur une Haas, on voit où le code va tomber avant de valider.

## Approches
- **A — Aperçu qui suit le curseur (choisie par l'utilisateur).** Le bloc VPS apparaît en surbrillance à la ligne visée et se déplace avec les flèches ou un clic ; ENTRÉE accepte, RESET / Échap annule. Un seul bouton par cible, les anciens boutons d'insertion sont retirés.
- B — Curseur simple sans aperçu, anciens boutons gardés. Plus simple, mais on ne voit pas le résultat avant ENTRÉE.

## Ce qui est décidé
- **Page VPS** : les boutons deviennent `ADD TO PROGRAM` (EDIT = MEMORY), `ADD TO MDI`, `TO LIST PROG` (inchangé). Retirés : `GENERATE TO MDI`, `INSERT AT L…`, `INSERT BEFORE M30`, la liste des opérations BEFORE / AFTER.
- **Mode placement** : un état `Option<Placing { cible: Edit | Mdi, titre, lignes, at }>`. `at` = numéro de la ligne **avant** laquelle le bloc ira (0 ..= nombre de lignes).
  - Départ : EDIT → ligne du curseur d'EDIT ; MDI → à la fin.
  - Texte cible vide → insertion directe, pas de placement.
- **Pendant le placement** (page EDIT ou MDI) : le texte est affiché **en lecture seule** avec le bloc inséré à `at`, lignes du bloc en surbrillance orange. Bandeau dans la page : « PLACER LE BLOC VPS : ↑ ↓ ou clic · ENTRÉE accepter · RESET annuler ».
  - ↑ / ↓ : une ligne ; Page ↑ / Page ↓ : 10 lignes ; clic sur une ligne : le bloc va avant elle.
  - ENTRÉE : insertion réelle avec `vps::insert_block` (mêmes commentaires de titre qu'aujourd'hui), curseur sur le bloc, même message d'état et même ligne de journal qu'aujourd'hui.
  - RESET (bouton ou touche) / Échap : annule, rien n'est changé.
  - Quitter la page ou lancer un programme : annule.
- Pas de restriction sur l'endroit (avant ou après M30) : l'opérateur décide.

## Contraintes
- Bloqué pendant un programme (comme aujourd'hui).
- Ce mode doit marcher même si la zone de messages (#36) est faite en même temps : le bandeau d'aide du placement est **dans la page EDIT / MDI**, pas dans la zone de messages, car il fait partie de la page.
- Textes FR/EN ; captures d'écran avant de proposer la fusion.

## Laissé au constructeur
- Comment afficher le texte en lecture seule (réutiliser le surlignage de lignes existant de l'éditeur).
- Si `vps::operations` / `Insert::BeforeEnd` ne servent plus nulle part après le retrait des boutons, les supprimer avec leurs tests.
