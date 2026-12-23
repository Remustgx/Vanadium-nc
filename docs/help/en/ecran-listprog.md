<!-- words: list prog programs files folder usb copy rename delete load -->
# LIST PROG screen

The programs in the **machine folder**. Its path is shown at the top; change it in MACHINE › SETTING.

The list shows .nc .ngc .gcode .tap .cnc .txt .gc .nci files. The **[MEMORY]** and **[EDIT]** tags tell where a file is open.

## At the top

- **COPY IN…**: copy a file (USB stick, other folder) into the machine. If it already exists, you are asked first.
- **NEW**: new program in EDIT.
- **SELECT**: tick several programs (**ALL**, **NONE**), then **DELETE (n)**.
- **REFRESH**: read the folder again.

## A chosen program

Touch a program to see its lines, estimated time, X Y Z limits and toolpath preview.

- **LOAD MEMORY** (or double-touch): load it into [MEMORY](ecran-memory.md). Nothing starts.
- **OPEN EDIT**: open it in [EDIT](ecran-edit.md).
- **COPY OUT…**: copy it elsewhere (USB stick). A file with the same name is never overwritten.
- **DELETE**: erase the file from the disk, after a confirmation.
- **RENAME**: type the new name first. Without an extension, .nc is added.

## Pitfalls

- MEMORY and EDIT show the same program: if EDIT has unsaved changes, you are asked before another one is loaded.
- **DELETE** really erases: make a copy with COPY OUT… first.
- While a program runs, you can look at the list but not load, copy, rename or delete.

See also: [MEMORY](ecran-memory.md), [EDIT](ecran-edit.md), [VPS](ecran-vps.md).
