<!-- mots: list prog liste programmes fichiers dossier usb copier renommer supprimer charger -->
# Écran LIST PROG

Les programmes du **dossier de la machine**. Son chemin est affiché en haut ; il se change dans MACHINE › SETTING.

La liste montre les fichiers .nc .ngc .gcode .tap .cnc .txt .gc .nci. Les étiquettes **[MEMORY]** et **[EDIT]** indiquent où un fichier est ouvert.

## En haut

- **COPY IN…** : copier un fichier (clé USB, autre dossier) dans la machine. S'il existe déjà, une confirmation est demandée.
- **NEW** : nouveau programme dans EDIT.
- **SELECT** : cocher plusieurs programmes (**ALL**, **NONE**), puis **DELETE (n)**.
- **REFRESH** : relire le dossier.

## Un programme choisi

Toucher un programme montre ses lignes, la durée estimée, ses limites X Y Z et l'aperçu du parcours.

- **LOAD MEMORY** (ou double-toucher) : le charger dans [MEMORY](ecran-memory.md). Rien ne démarre.
- **OPEN EDIT** : l'ouvrir dans [EDIT](ecran-edit.md).
- **COPY OUT…** : le copier ailleurs (clé USB). Un fichier du même nom n'est jamais écrasé.
- **DELETE** : effacer le fichier du disque, après confirmation.
- **RENAME** : taper le nouveau nom d'abord. Sans extension, .nc est ajouté.

## Pièges

- MEMORY et EDIT montrent le même programme : si EDIT a des changements pas enregistrés, une confirmation est demandée avant d'en charger un autre.
- **DELETE** efface pour de vrai : fais une copie avec COPY OUT… avant.
- Pendant un programme, on peut regarder la liste, mais pas charger, copier, renommer ni supprimer.

Voir aussi : [MEMORY](ecran-memory.md), [EDIT](ecran-edit.md), [VPS](ecran-vps.md).
