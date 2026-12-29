# Plan d'essais sur la machine — VANADIUM NC 0.1.7
*Machine test plan — VANADIUM NC 0.1.7*

Ces fonctions ont été testées automatiquement et sur le simulateur, **pas encore sur une vraie machine**. Coche chaque case quand l'essai est fait. Un problème ? Bouton **REPORT** dans VANADIUM (le rapport part avec la version, le firmware et le système).
*These features were tested automatically and on the simulator, not yet on a real machine. Tick each box when done. A problem? REPORT button in VANADIUM.*

## 0. Sécurité d'abord / Safety first

- [ ] **Sans outil, ou outil bien au-dessus de la pièce**, pour tous les essais de mouvement. *No tool, or tool well above the part.*
- [ ] La main près de **FEED HOLD** (espace) et du **RESET** (Échap) ; l'arrêt d'urgence de la machine accessible. *Hand near FEED HOLD and RESET; machine E-stop reachable.*
- [ ] Noter la carte et la version affichées à la connexion (console : `[Contrôleur : …]`). *Note the board and version shown at connection.*

## 1. Roulette de jog (#21) — surtout grbl-Mega-5X / *Handwheel, mainly grbl-Mega-5X*

1. Page **JOG**, pas moyen (0.1 mm). Tourner vite, s'arrêter net, recommencer 20 fois.
2. Tourner, **inverser le sens** en pleine rotation, s'arrêter. Recommencer 20 fois.
3. Changer d'axe pendant que ça tourne.

- [ ] La machine s'arrête **tout de suite** quand la roulette s'arrête (moins d'1/4 s). *Stops right away.*
- [ ] La roulette **ne fige jamais** : après chaque arrêt, un nouveau tour fait bouger la machine. *Never freezes.*
- [ ] Le jog par boutons marche toujours après. *Button jog still works.*

## 2. CYCLE START seulement en MEMORY ou MDI (#20)

- [ ] Programme chargé, page **EDIT** ou **JOG** : CYCLE START → rien ne bouge, message orange « passe en MEMORY ou MDI » dans la zone de messages. *Nothing moves, amber message in the zone.*
- [ ] Clic sur la zone → bouton **MEMORY** → page MEMORY. CYCLE START → le programme démarre. *Program starts.*
- [ ] Pendant un programme : FEED HOLD, changer de page, CYCLE START → **reprise** normale. *Resume works from any page.*

## 3. Programmes VPS : haut de la machine avant X Y (#24)

Avec homing (`$22=1`), après **HOME ALL** :
- [ ] Générer un surfaçage VPS → MEMORY → CYCLE START **à vide**. Ordre : la broche démarre, **Z monte tout en haut**, puis X Y, puis descente au Z sécuritaire. *Z to the top first, then X Y.*
- [ ] À la fin : Z sécuritaire, puis **tout en haut**, puis arrêt broche. *Back to the top at the end.*
- [ ] Le haut ne touche pas le fin de course Z (pas d'alarme). *No limit alarm at the top.*

Sans homing (`$22=0`) :
- [ ] Le programme contient la note « pas de homing… attention aux brides » et **aucun G53**. *No G53, warning in the program.*

## 4. VPS : 9 références, outil sur la ligne, hélice (#27, #23, #25)

- [ ] Poche rectangulaire, référence **haut-droit** (bouton ↗ de la grille), X Y saisis : à vide, la poche est bien sous le coin haut-droit. *Pocket placed from its upper right corner.*
- [ ] Contour rectangle **ON LINE** : l'outil suit le tracé (pas de décalage), et descend **sur** la ligne (pas d'entaille d'entrée). *Tool on the line, plunges on it.*
- [ ] Perçage en grille **HELIX**, Ø du trou plus grand que l'outil : à vide puis dans une chute, le trou a le bon diamètre (mesurer). *Hole diameter right (measure).*
- [ ] HELIX avec un trou ≤ Ø outil → message rouge, pas de programme. *Refused with a message.*

## 5. DRY RUN : passe à vide décalée en Z (#31)

Zéro pièce Z fait sur la pièce, programme connu en MEMORY :
- [ ] **DRY RUN** → décalage 10 mm (ou 0.5 po) → START : la broche tourne, tout se passe comme d'habitude mais **10 mm plus haut**. Message orange DRY RUN dans la zone pendant le cycle. *Runs normally, 10 mm higher.*
- [ ] À la fin : **pas de pièce comptée**, ligne « DRY RUN terminé » dans l'historique. *No part counted.*
- [ ] Ensuite **CYCLE START normal** (sans couper : chute ou bien au-dessus) : le programme repart **sans décalage**. *Next normal run has no offset.*
- [ ] RESET pendant une passe à vide, puis CYCLE START : **sans décalage**. *No offset after RESET.*
- [ ] Programme avec palpage (G38) → DRY RUN refusé avec la raison. *Refused with the reason.*
- [ ] L'origine G54 Z n'a **pas** changé après la passe à vide (page OFFSET). *G54 Z unchanged.*

## 6. MM / INCH partout (#22)

- [ ] Bouton **INCH** en haut → page VPS : les champs (avance, profondeur, Z sécuritaire…) sont en pouces et convertis. Retour **MM** → reconvertis. *VPS follows the unit.*

## 7. LIST PROG : suppression multiple (#29)

- [ ] **SELECT** → cocher 2 programmes → **DELETE (2)** → une confirmation qui les liste → ils disparaissent, les autres restent. *Ticked programs deleted, others kept.*

## 8. Fenêtre REPORT (#28)

- [ ] Envoyer un rapport (ou BROWSER FORM) → la fenêtre **se ferme**, message vert dans la zone ; clic → bouton OPEN pour le lien. *Window closes, green message in the zone.*

## 9. Pause + jog + retour (#14)

- [ ] Remplacé par FEED HOLD + JOG : voir la section 16. *Replaced by FEED HOLD + JOG, see 16.*

## 10. Zone de messages (#36) / *Message zone*

- [ ] Provoquer une alarme (fin de course ou RESET pendant un jog) : le message apparaît **en rouge dans la zone à droite de BLOCK DELETE**, la page **ne bouge pas**. *Red message in the zone, the page does not move.*
- [ ] Clic sur la zone → fenêtre **MESSAGES** avec `$H HOMING` / `$X UNLOCK` ; `$X` débloque. *MESSAGES window with its buttons.*
- [ ] Deux messages en même temps (ex. DRY RUN + entretien dû) : la zone montre le plus grave et **« +1 »**, la fenêtre montre les deux. *Most serious first, "+1".*
- [ ] **RESET machine à l'arrêt** efface les messages à lire **sans demander de homing** (état IDLE gardé, GO TO toujours permis). *RESET at rest clears messages, no homing asked.*
- [ ] Les messages d'état (DRY RUN, pause, routine) restent **tant que leur état dure**, même après RESET. *State messages stay while the state lasts.*
- [ ] Changement d'outil M6 avec invite : l'invite est **la première** dans la zone et **en gros** dans la fenêtre. *Tool change prompt first and large.*

## 11. VPS → programme ou MDI, ENTRÉE pour accepter (#34) / *VPS placed at the cursor*

- [ ] Page VPS, un parcours valide → **ADD TO PROGRAM** : on arrive dans EDIT, **une seule ligne orange « INSERTION ICI »** à la ligne du curseur (pas le code du parcours, #41), rien n'est encore écrit. *One "INSERT HERE" marker line, not the code; nothing written yet.*
- [ ] Flèches **haut / bas**, **Page haut / bas**, **clic sur une ligne** : la ligne « INSERTION ICI » se déplace ; **la machine ne jogge pas** pendant ce temps. *Marker moves, no jog.*
- [ ] **ENTRÉE** (ou ACCEPT) : le bloc est inséré à la place de la ligne « INSERTION ICI », MEMORY l'a ; **SAVE** l'écrit dans le fichier. *Inserted at the marker, SAVE writes it.*
- [ ] Recommencer, puis **RESET** (ou CANCEL) : rien n'est changé. Changer de page pendant le placement : annulé aussi. *Cancelled, text unchanged.*
- [ ] **TO MDI** : remplace le programme MDI ; s'il contient des lignes pas encore exécutées, confirmation d'abord (#72). *Replaces the MDI program; asks first if its lines were never run.*
- [ ] Pendant un placement en MDI, **Ctrl+Entrée** lance le MDI (CYCLE START) au lieu d'insérer. *Ctrl+Enter still runs.*

## 12. Gravure G47 (#26) / *G47 engraving*

Dans une chute, outil à graver, zéro pièce Z sur le dessus :
- [ ] VPS → **ENGRAVE**, texte « TEST 12 », hauteur 5 mm → ADD TO PROGRAM → à vide d'abord, puis dans la chute : le texte est lisible, à la bonne place (coin bas-gauche = X Y avec la référence bas-gauche), à la bonne profondeur. *Readable, right place, right depth.*
- [ ] Entre les lettres, l'outil remonte au plan R ; avant de descendre, il va d'abord en X Y à sa hauteur. *Retracts to R; XY before going down.*
- [ ] Après la ligne G47, le programme continue en **G1** à la bonne avance (pas de rapide dans la matière). Mettre exprès un `G1 X0 Y0 F200`, puis le G47, puis `Z-1` et `X40` : ces deux mouvements sont lents. *Back in G1 after G47.*
- [ ] **Numéro de série** (P1, `####`) : 3 pièces de suite → 0001, 0002, 0003. RESET au milieu d'une gravure, puis redémarrage : le **même numéro** est regravé. *Serial counts, same number after a RESET.*
- [ ] **SINGLE BLOCK** : arrêt après chaque trait. *Stops after each stroke.*
- [ ] Un `G81` sans `G80` avant la gravure : avertissement orange « G80 ajouté avant le G47 ligne N », et la gravure ne perce pas de trou. *G80 added, warning shown.*
- [ ] `G55 G47 …` sur une même ligne : programme bloqué avec « à mettre sur sa propre ligne ». *Extra words refused.*
- [ ] **DRY RUN** sur un programme avec gravure : tout se passe 10 mm plus haut. *Dry run shifts the engraving too.*

## 13. Import DXF / SVG (#30) / *DXF / SVG import*

Avec un dessin simple (plaque avec 2 trous et une poche), d'abord à vide :
- [ ] VPS → **IMPORT DXF/SVG** → OPEN FILE… : seuls les .dxf / .svg apparaissent ; le schéma montre les contours numérotés, la taille est juste. *Only drawings listed, right size.*
- [ ] Unités : un DXF en pouces est présélectionné en **po** ; un fichier sans unité est en **mm** avec un avertissement ; changer l'unité change la taille. *Units preselected or mm with a warning.*
- [ ] **Hors tout X / Y** : affichés dans l'**unité du dessin** (po ou mm), même si le programme est dans l'autre ; taper une taille, l'autre côté suit (LOCKED) ou non (FREE) ; **1:1** reprend la taille du fichier. Couper dans une chute et **mesurer**. *Overall size, in the units of the drawing: the other side follows (LOCKED) or not (FREE).*
- [ ] Les rôles proposés sont justes (plaque = OUTSIDE, trous = INSIDE, poche = POCKET) ; on peut les changer contour par contour. *Roles right and editable.*
- [ ] Dans une chute, **mesurer** : la plaque a la bonne taille (le décalage est **à l'extérieur**), les trous ont le bon diamètre (décalage **à l'intérieur**). *Measure: offsets on the right side.*
- [ ] Les trous et la poche sont faits **avant** le contour extérieur ; une pièce dessinée dans un trou est coupée **avant** ce trou. *Insides first.*
- [ ] Une poche avec un îlot : l'îlot reste, la poche est propre (pas de reste avec un pas latéral de 50 % du Ø outil ou moins). Au-dessus de 50 % : refusé avec un message. *Island kept, clean pocket, stepover over 50 % of tool Ø refused.*
- [ ] **Attaches** en TRAPEZOID puis en RECT : elles tiennent la pièce, à la bonne hauteur, et se cassent proprement. *Tabs hold the part.*
- [ ] Traits ouverts (ON LINE) : case cochée → gravés à leur petite profondeur ; décochée → pas faits. *Open lines optional, own depth.*
- [ ] Un arc du DXF sort en **G2/G3** dans le programme (pas en petits segments). *Arcs as G2/G3.*

Attaches par contour, entrée/sortie, hélice (#46, #47) — une plaque avec un trou carré et un trou rond assez grands (ex. vitres du tracteur) :
- [ ] À l'ouverture : chaque contour OUTSIDE a le nombre « Attaches par défaut (OUTSIDE) », chaque INSIDE a 0. Changer le défaut change les OUTSIDE restés au défaut. Passer un contour en OUTSIDE (avec 0) lui donne le défaut. *Default tabs on OUTSIDE, 0 on INSIDE.*
- [ ] Mettre **2 attaches** sur un trou (INSIDE) : les carrés rouges apparaissent sur le trou dans le schéma ; à l'usinage, la chute du trou **reste tenue** par 2 attaches à la même hauteur que celles de l'extérieur. POCKET / ON LINE / IGNORE : pas de champ ATTACHES. *Tabs on an inside contour hold the slug.*
- [ ] Trop d'attaches pour un petit trou : erreur qui donne le **numéro du contour**. *Too many tabs: error names the contour.*
- [ ] **Entrée / sortie** : l'outil plonge **dans la chute** (à côté du contour, pas dessus), entre en quart de cercle tangent et ressort pareil ; **aucune marque** sur la pièce ni sur la paroi du trou au point de départ. *Tangent lead in/out, no mark.*
- [ ] Un trou à peine plus grand que l'outil : arc d'entrée plus petit, ou plongée sur le contour avec la note « pas de place pour l'arc d'entrée ». *Small hole: smaller arc or a note.*
- [ ] **Descente HELIX** (APERÇU en ISO) : une seule plongée en haut, l'outil descend en continu le long du contour (au plus une passe en Z par tour), un tour à plat au fond, puis la sortie. Les attaches sont **respectées** (même hauteur qu'en PASSES). *Helix: one plunge, continuous descent, flat last turn, tabs kept.*
- [ ] HELIX avec une poche ou un trait ON LINE : ils restent en passes, note « HÉLICE : … restent en passes ». *Pockets and ON LINE stay in passes.*
- [ ] Ordre inchangé : les trous d'abord, l'extérieur en dernier, chaque contour fini avant le suivant. *Same cutting order.*

## 14. Mise à jour (à faire quand la 0.1.8 sortira)

- [ ] Depuis la 0.1.7 : **UPDATE** → barre de progression (Mo téléchargés), installation, redémarrage → « ✅ Mise à jour réussie : 0.1.7 → 0.1.8 ». *Progress bar, then success message.*
- [ ] Sans internet : UPDATE → fenêtre « ❌ Échec » avec l'explication et le lien pour installer à la main. *Failure explained.*
- [ ] **Debian 13 (Qosmio), .deb (#50)** : avant, `which curl gh pkexec` (noter ce qui manque). Installer la 0.1.8 à la main : `sudo apt install ./vanadium-nc_0.1.8_amd64.deb` → apt installe aussi curl et pkexec. *Debian: the .deb now pulls curl and pkexec.*
- [ ] Debian : au démarrage, la console dit « Nouvelle version … disponible » (quand il y en a une) ou « À jour » dans RÉGLAGES › UPDATES ; si la vérification rate, une ligne « [Vérification impossible : …] » avec quoi faire (plus de silence). *Check result or failure shown in the console.*
- [ ] Debian : UPDATE → fenêtre du mot de passe (pkexec), installation, redémarrage. *Password window, install, restart.*
- [ ] Premier démarrage d'une nouvelle version : fenêtre **NOUVEAUTÉS DE LA 0.1.8** avec les notes de la release (il faut internet) ; OK, puis relancer : elle ne revient pas. *What's new window once per version.*

## 15. Réchauffement machine (#51) / *Machine warm-up*

- [ ] SETTING : case **Proposer le réchauffement machine** cochée, délai en heures, durée par palier. Décochée → CYCLE START démarre le programme sans rien proposer, même après une longue pause. *OFF: never offered.*
- [ ] MACHINE › MACROS → **WARM-UP** : la macro d'origine = S… M3 / G4 P… à 25, 50, 75, 100 % de la vitesse max, puis M5 ; **aucun mouvement d'axe**. L'aperçu des étapes montre les vitesses en tr/min. *Default: spindle steps only.*
- [ ] Broche arrêtée plus longtemps que le délai (ou mettre un délai court) → CYCLE START → fenêtre « Réchauffement machine » avec les lignes de la macro. CONFIRM : la broche monte palier par palier, les axes ne bougent pas, M5 à la fin, message « Réchauffement machine terminé ». Le programme **ne démarre pas** : réappuyer CYCLE START. *Runs, then CYCLE START again.*
- [ ] SKIP : noté dans l'historique (MACHINE), rien ne démarre, le CYCLE START suivant lance le programme. *SKIP noted.*
- [ ] Modifier la macro avec un petit mouvement d'axe (ex. `G91 G0 X10` puis `G0 X-10`, `G90`), SAVE. Après la mise sous tension **sans** ZERO RET : la fenêtre donne la raison (« fais ZERO RET ($H) d'abord »), CONFIRM est grisé, SKIP marche. Après ZERO RET : CONFIRM fait le mouvement. *Axis move needs ZERO RET.*
- [ ] DEFAULT remet la macro d'origine. EXPORT / IMPORT `.vanadium` : la macro WARM-UP modifiée et la case ON/OFF suivent. *Default and export/import.*

## 16. FEED HOLD + JOG (0.1.9) / *Jog during a FEED HOLD*

- [ ] **À vide d'abord**, outil levé (DRY RUN). Programme en cours, FEED HOLD au milieu d'une **droite** : arrêt net, message « FEED HOLD : CYCLE START reprend… ». CYCLE START **sans** jog : reprend comme avant. *Plain hold unchanged.*
- [ ] FEED HOLD, attendre l'arrêt complet, puis un jog (touche, bouton ou manivelle) : si la broche ou l'arrosage est en marche dans le programme, une fenêtre demande d'abord la confirmation. CANCEL : rien ne repart, CYCLE START reprend. CONFIRM : message « FEED HOLD + JOG : arrêt dans la ligne N », **pas d'alarme**, la position ne change pas, la broche et l'arrosage repartent. Le jog marche après une fraction de seconde. *First jog: asked first if the spindle or coolant restarts; then buffer emptied, no alarm, spindle back.*
- [ ] Jogger Z+ et X, arrêter la broche (SPINDLE STOP), CYCLE START : la fenêtre montre Z sûr, XY, broche, descente, puis la fin du bloc. CONFIRM : l'outil revient **exactement** au point d'arrêt, la broche repart, le programme continue. *Back to the stop point, program goes on.*
- [ ] Même chose au milieu d'un **arc** (G2/G3) : la fin de l'arc suit le même cercle. *Arc: same circle.*
- [ ] FEED HOLD dans un **cycle de perçage** (G81…G89) ou un **G47** : le jog est refusé avec un message ; CYCLE START continue. *Refused in a cycle.*
- [ ] Grbl 1.1 (Mega-5X), grblHAL et FluidNC si possible : aucune alarme au vidage. *Each firmware: no alarm.*

## 17. Macros perso (#19) et compensation G41/G42 (#32) / *Custom macros, cutter comp*

- [ ] MACHINE › MACROS › **+ NOUVELLE MACRO** : M101 avec un titre et du G-code, SAVE. Appel `M101` en MDI puis dans un programme ; bouton RUN (confirmation). Une macro avec mouvement d'axe exige ZERO RET. *Custom macro M100-M199.*
- [ ] TOOL : colonnes **Usure Ø** et **Usure long.** Un contour en `G41 D1` : la simulation montre le parcours décalé ; à vide, mesurer le décalage. Changer l'usure Ø : le décalage suit. *Offset path, wear.*
- [ ] RESTART au milieu du contour compensé : l'approche va sur le parcours décalé (pas sur la cote du programme). *Restart inside G41/G42.*

## 18. Lot 0.1.10 : ZERO RET, VPS, simulation / *ZERO RET lamp, VPS, simulation*

- [ ] CONNECT sur la vraie carte : **pas de fenêtre POWER UP** ; le bouton **ZERO RET** clignote à côté du logo. Le toucher : `$H`, il reste allumé pendant le homing puis disparaît. *Flashing ZERO RET, touch = $H.*
- [ ] Provoquer une alarme qui fait perdre la position (ex. fin de course) puis RESET : ZERO RET clignote de nouveau. Avec `$22=0` en alarme : le bouton devient **UNLOCK** (`$X`). SETTING › OFF : plus de bouton. *After an alarm; UNLOCK; setting off.*
- [ ] MEMORY › GRAPHICS d'un programme avec G81/G83 : les descentes de perçage sont un **trait vertical**, plus de cylindres. *Drill plunges as one line.*
- [ ] VPS › TOOLPATHS : la colonne des paramètres a la largeur des champs, la barre de défilement est collée ; à droite, **SCHÉMA / APERÇU** dans une seule grande case. *One big box SKETCH / PREVIEW.*
- [ ] VPS › PARAMÈTRES COMMUNS : toucher un nom avec **(?)** montre son dessin et son explication ; SCHÉMA ou APERÇU revient. Vérifier le dessin CLIMB / CONVENTIONAL. *Parameter help in pictures.*

## 19. HELP (#11) et contours groupés (#60) — 0.1.11 / *Built-in help, grouped contours*

- [ ] Bouton **HELP** (barre du haut) dans EDIT ou MEMORY, curseur sur une ligne `G81` : la fiche G81 s'ouvre ; ligne avec plusieurs codes : choix du code. Sur JOG, OFFSET, TOOL : l'aide de l'écran. *Help of the code under the cursor, or of the screen.*
- [ ] INDEX, RETOUR, recherche (« 83 », « débourrage ») ; exemple dessiné, **COPIER EN MDI** met l'exemple dans MDI sans le lancer. *Index, search, copy to MDI.*
- [ ] Historique › une alarme › **? AIDE** : la fiche des alarmes à la bonne ligne. Langue anglaise : fiches en anglais. *Alarm help, English sheets.*
- [ ] VPS › IMPORT d'un DXF : PARAMÈTRES COMMUNS au-dessus de CONTOURS ; groupes OUTSIDE / INSIDE… repliés ; « Tout le groupe : » et « Attaches de tous » + TOUS ; un contour se change encore seul. *Grouped contours.*

## 20. Sécurité : erreur en usinage, RESTART après perçage, DRY RUN / *Safety fixes*

- [ ] Programme avec une ligne refusée par la carte (ex. `G1 X5` sans F au début) suivie de mouvements : à l'`error:`, la machine s'arrête (FEED HOLD), les lignes suivantes ne bougent pas. CYCLE START est refusé avec un message ; RESET puis RESTART. *error:X stops the buffered lines too; CYCLE START refused until RESET.*
- [ ] Programme de perçage `G98 G81 … Z-5 R2` puis `G80` et `G0 X.. Y..` : RESTART sur la ligne `G80` ou le `G0` : le préambule ne descend pas au fond du trou (Z de départ en G98, plan R en G99). *RESTART after a drilling cycle stays at the retract height.*
- [ ] DRY RUN d'un programme qui appelle une macro M1xx contenant `G10`, `G92` ou `G38` : refusé, la macro est nommée. Programme avec `G65` : refusé aussi. *DRY RUN refused when a called macro writes an origin, or with G65.*

## 21. Sécurité (2) : lignes longues, G41/G42, G47 / *Safety fixes (2)*

- [ ] FluidNC : programme avec une ligne de plus de 126 caractères : PROGRAM CHECK la bloque avant CYCLE START (« ligne trop longue »). *Lines longer than the buffer are refused.*
- [ ] G41/G42 avec un appel de macro `M101` entre G41 et G40 : refusé (« G40 d'abord »). En G91 avec un Z jamais donné en G90 : refusé (« position Z inconnue »). *Macro or unknown Z in compensation refused.*
- [ ] Programme en G2/G3 (modal), puis `G47`, puis une ligne `X.. Y.. I.. J..` sans G2 : l'arc est fait en G2 (la ligne envoyée commence par G2), pas d'error. *Arc mode back after G47.*

## 22. Fin de programme et mots illisibles / *Program end, unreadable words*

- [ ] Programme avec des lignes après `M30` (ex. un deuxième programme collé dessous) : PROGRAM CHECK avertit « N ligne(s) après le M30 … ignorées » ; à l'usinage, la machine s'arrête au M30 et rien de ce qui suit ne bouge. *Nothing after M30 / M2 is sent.*
- [ ] Ligne `G1 X10 Y` ou `G1 Y1.2.3` : PROGRAM CHECK la marque en erreur et CYCLE START est bloqué, aussi dans un bloc G41/G42 et dans un cycle de perçage. *A word without a readable value is refused.*

## 23. VPS et import DXF/SVG : passe de vérification / *VPS and import check*

- [ ] IMPORT d'un DXF avec un contour qui se croise lui-même (un « 8 » ou un nœud papillon fermé) en OUTSIDE, INSIDE ou POCKET : refusé, le contour est nommé. En ON LINE : accepté, l'outil suit le trait. *A self-crossing contour is refused.*
- [ ] IMPORT de deux pièces OUTSIDE séparées de moins que le Ø de l'outil : la note « à moins d'un Ø d'outil » s'affiche ; le programme est quand même créé. *Parts too close: warned.*
- [ ] POCKET d'un IMPORT avec un îlot à 40 % : refusé (« au moins 50 % ») ; à 50 % : la poche est propre, aucune paroi fine ne reste autour de l'îlot. *Pocket under 50 % refused.*
- [ ] POCHE RECTANGULAIRE à 10 % et SURFAÇAGE SPIRALE à 10 % : refusés (« au moins 15 % ») ; à 15 % : les coins sont propres. Le surfaçage en zigzag accepte encore 5 %. *Rect pocket and spiral under 15 % refused.*
- [ ] Ouvrir un SVG ou un DXF abîmé (coordonnée immense) : message « coordonnées invalides », le logiciel ne gèle pas. *Broken file refused at once.*

## 24. Cycles, G41/G42 et RESTART : vérification par fuzz / *Cycles, G41/G42 and RESTART check*

- [ ] En l'air : `G81 X10 Y5 Z-5 R2 F100 L0` puis `X20` : rien ne bouge sur la ligne L0, un seul trou à X20. *L0 stores the cycle, no hole.*
- [ ] En l'air, programme en G91 avec un G81 et `L50` sur des valeurs à 4 ou 5 décimales : la position finale affichée est celle du programme, sans écart. *G91 cycles: no drift.*
- [ ] `G83 … Q0.000006` : PROGRAM CHECK refuse la ligne (« Q trop petit »), le logiciel ne gèle pas. *Tiny peck refused.*
- [ ] Une ligne `G98` ou `G99` seule, ou `G80 G98` : le programme passe sans `error:20`. *G98 / G99 alone are not sent.*
- [ ] Poche G41 qui démarre et finit sur un coin (ex. carré de 0 à 20, départ en X0 Y0) : l'entrée et la sortie s'arrêtent sur le coin raccordé (X3 Y3 avec un Ø6), la paroi d'à côté n'est pas entaillée. *Pocket started at a corner: no gouge.*
- [ ] En l'air, contour G41 avec deux droites presque alignées (`X20` puis `X40 Y-0.0001`) : l'outil passe droit, il ne fait jamais un cercle complet au coin. *Tiny corner: never a full circle.*
- [ ] RESET pendant un cycle de perçage modal (sur une ligne `X-40` seule), puis RESTART sur cette ligne : le trou est percé, les trous suivants aussi. *RESTART on a hole line drills it.*
- [ ] RESET pendant le tout premier rapide du programme : la ligne affichée est celle du rapide (pas une ligne plus loin) ; un RESTART dessus ne saute rien. *Active line shown before the tool is found on the path.*

## 25. Palpage, M6, fichiers et mise à jour / *Probing, M6, files and update*

- [ ] `$13=1` (dans SETTING ou en MDI) : les positions affichées restent en mm, identiques à `$13=0`. Un palpage surface Z donne le même Z0 qu'en `$13=0`. Remettre `$13=0` après. *Inch reports turned into mm.*
- [ ] En l'air, DRY RUN (10 mm) d'un programme en `G20` : FEED HOLD, jog, CYCLE START. Z reste 10 mm au-dessus du programme, il ne part pas vers le haut. *Inch DRY RUN resumed after a jog: still 10 mm up.*
- [ ] PROBE, « Recul entre 2 touches » à -2 : le palpage est refusé avec le nom du réglage, rien ne bouge. *Negative back-off refused.*
- [ ] Copie de atelier.txt, puis y écrire n'importe quoi et relancer : message en haut de l'écran, l'ancien est dans atelier-illisible.txt. Remettre la copie. *Unreadable counters kept aside.*
- [ ] En l'air, macro PROBE START avec une ligne fausse (ex. `G70`) suivie d'un mouvement : la routine s'arrête en FEED HOLD sur l'erreur, le mouvement d'après ne part pas, CYCLE START est refusé jusqu'au RESET. *Error in a routine: everything stops.*
- [ ] Programme avec `T7 M6` (T7 absent de TOOL) : fenêtre « hors table ». Annuler arrête le programme ; OK fait le changement d'outil sans correction de longueur. *M6 to a tool not in the table asks.*
- [ ] En l'air, sans homing (UNLOCK au lieu de ZERO RET, `$22=1`) : RESTART est refusé ; un programme avec `T2 M6` s'arrête au M6 et Z ne bouge pas ; NEXT TOOL est refusé. Après ZERO RET, les trois marchent. *RESTART and M6 refused without homing.*
- [ ] En l'air, avec `$22=0` : RESTART affiche un avertissement, M6 demande une confirmation avant de bouger. Annuler arrête le programme. *Homing disabled: asked first.*
- [ ] Programme `G1 Z-5 F100`, `G53 G0 Z0`, `G0 X100 Y80`, `G0 Z5`, `G1 X0 F100` : RESTART est refusé sur la ligne `G0 X100 Y80` et le message donne la ligne `G1 X0`, où il marche. *RESTART refused while an axis is unknown after G53.*
- [ ] Programme `G0 X1 Y1 Z5`, `T2 M6`, `S1000 M3`, `G0 X5 Y5`, `G0 Z5` : RESTART marche sur la ligne `T2 M6`, il est refusé sur les lignes d'après jusqu'à celle qui suit `G0 Z5`. *RESTART after a tool change: at the M6, or once X Y Z are given.*
- [ ] En l'air, sans homing, programme avec la broche en marche avant `T2 M6` : le programme s'arrête au M6 et la broche aussi. *M6 refused: spindle stopped too.*
- [ ] En l'air, sans homing, FEED HOLD + jog puis CYCLE START : la fenêtre donne la hauteur du retour, et Z ne descend jamais avant le retour en XY. *Return without homing never goes down first.*
- [ ] IMPORT d'un fichier `.vanadium` ancien : l'outil en broche et le numéro de série G47 ne reculent pas. *Import keeps the spindle tool and the serial.*
- [ ] Machine à l'arrêt : couper l'alimentation de la carte en gardant la connexion (carte réseau), ou débrancher le câble réseau. En 2 à 3 secondes : « LA CARTE NE RÉPOND PLUS » et NO REPLY à la place de l'état. *Silent board: shown within 2 to 3 seconds.*
- [ ] ZERO RET, même long : ce message n'apparaît pas pendant le homing. *Not shown while homing.*
- [ ] Copie de tools.txt, puis y écrire n'importe quoi et relancer : message « Table d'outils illisible », l'ancienne est dans tools-illisible.txt. Remettre la copie. *Unreadable tool table kept aside.*
- [ ] À vide, carte avec une porte de sécurité : ouvrir la porte pendant un programme. Tout s'arrête, message « PORTE OUVERTE », CYCLE START ne relance rien. Refermer : rien ne repart tout seul, puis CYCLE START reprend. *Safety door: resumes only when closed, and only with CYCLE START.*
- [ ] À vide : ouvrir puis refermer la porte pendant l'invite d'un changement d'outil : un premier CYCLE START libère la carte, un deuxième continue le programme. *Door during a tool change: CYCLE START twice.*
- [ ] Mise à jour depuis le logiciel : elle se fait comme avant ; le dossier de téléchargement est ~/.config/grbl-sender/update. *Update still works.*

## 26. Type de machine et plasma / *Machine type and plasma*

Expérimental, essayé seulement avec les simulateurs. **Torche débranchée** pour les premiers essais. *Experimental, simulators only. Unplug the torch for the first tests.*

- [ ] Première connexion d'une carte : la question FRAISEUSE / PLASMA apparaît. Choisir, puis taper `$I` en MDI : la réponse contient `VANADIUM:MILL` ou `VANADIUM:PLASMA`. *The type is asked once and written in the board.*
- [ ] Le type choisi (FRAISEUSE, PLASMA ou TOUR) est écrit à droite du logo, sur tous les écrans. *The type is shown right of the logo, on every screen.*
- [ ] Brancher la même carte sur un autre ordinateur : le bon type est repris sans question. *Known again on another computer.*
- [ ] Carte qui contient déjà un texte à toi (`$I=...`) : il n'est pas remplacé. SETTING le montre, avec un bouton REMPLACER CE TEXTE. *Your own text is never replaced without asking.*
- [ ] Plasma, torche débranchée (regarder le relais ou un voyant) : FEED HOLD pendant une coupe éteint la torche en moins d'une seconde. CYCLE START demande avant de la rallumer. *FEED HOLD switches the torch off; the resume asks first.*
- [ ] Plasma : TORCHE ON demande un appui d'une seconde, un toucher court ne fait rien. TORCHE OFF pendant un programme arrête aussi les axes. *One second press for ON; OFF during a program is a FEED HOLD.*
- [ ] Plasma, SINGLE BLOCK : le programme ne s'arrête jamais torche allumée, un contour se coupe en entier. *SINGLE BLOCK never stops with the torch on.*
- [ ] Plasma : `$32=1` refuse CYCLE START avec la raison. *Laser mode refused.*
- [ ] Plasma, page VPS, Import DXF/SVG : les trous sont coupés avant le contour, le perçage se fait dans la chute. *Holes first, pierce in the scrap.*
- [ ] Plasma, page TOOL : remplir deux lignes de la charte (deux épaisseurs), en choisir une dans VPS : la vitesse, le perçage et la saignée du programme sont ceux de cette ligne. Fermer et rouvrir : la charte est gardée. *Cut chart: the program uses the chosen line; the chart is kept after a restart.*
- [ ] Plasma, sortie à 0 : la torche s'éteint au point où le contour se ferme, sans continuer dans le vide. S'il reste une attache, essayer 1 mm. *Lead-out 0: the torch goes off where the contour closes; try 1 mm if the part still holds.*
- [ ] Plasma, DRY RUN : tout le programme tourne, la torche ne s'allume jamais. *DRY RUN: the torch never lights.*
- [ ] grblHAL avec le module plasma : la tension d'arc et l'état du THC s'affichent dans la case TORCHE. *Arc voltage and THC state in the TORCH tile.*
- [ ] GRBL 1.1 ou FluidNC avec un THC externe : après une coupe, noter si le Z affiché correspond encore à la hauteur réelle. *External THC: does the displayed Z still match after a cut?*

## 27. Tour et filetage / *Lathe and threading*

Expérimental, essayé seulement avec le simulateur. Le filetage demande grblHAL avec un encodeur de broche. **Premiers essais sans pièce, X loin du mandrin.** *Experimental, simulator only. Threading needs grblHAL with a spindle encoder. First tests without a part.*

- [ ] Choisir TOUR dans MACHINE › SETTING : seuls X et Z restent, la vue est de côté. *Only X and Z, side view.*
- [ ] X est affiché en diamètre (XØ) : un jog de 1 mm change le diamètre de 1 mm et déplace l'outil de 0,5 mm. À vérifier au comparateur. *A 1 mm step changes the diameter by 1 mm, the tool moves 0.5 mm.*
- [ ] Flèches du clavier : droite = Z+, haut = X+ (s'éloigne de la pièce). *Arrow keys: right = Z+, up = X+ (away from the part).*
- [ ] Zéro X : toucher une pièce de diamètre connu, page OFFSET, WORK X, SET, taper le diamètre. *Set X with a known diameter.*
- [ ] `G0 X20` amène l'outil au diamètre 20, pas au rayon 20. *X20 is a diameter.*
- [ ] X+ éloigne bien l'outil de la pièce (RESTART et GO TO comptent dessus). *X+ must move away from the part.*
- [ ] Assistant de la page VPS : filet M12 x 1,75, une dizaine de passes, le pas mesuré à la jauge. *VPS assistant: M12 x 1.75, check the lead with a gauge.*
- [ ] Page VPS, PERÇAGE : le foret reste sur l'axe, ressort à chaque débourrage et s'arrête à la profondeur demandée. D'abord sans pièce. *Drilling: on the axis, out at each peck, stops at the depth.*
- [ ] Page TOOL en TOUR : outils de tour seulement. Revenir en FRAISEUSE : la table des fraises n'a pas changé. *Lathe tools only; the mill table is unchanged.*
- [ ] Mesure d'outils : mesurer T1 et T2 (X et Z) sur la même pièce, revenir à T1, toucher la face et le diamètre en jog lent : les positions affichées correspondent. Refaire avec T2. *Measure T1 and T2, switch back: the shown positions match the part.*
- [ ] Nouvelle pièce : zéro Z refait avec T1 seulement, UTILISER T2 : la face est à Z0 pour T2 aussi. *New part: Z zero with T1 only, T2 follows.*
- [ ] Outil pas mesuré EN PLACE : CYCLE START est refusé avec la raison. *Tool not measured: CYCLE START refused.*
- [ ] FEED HOLD pendant une passe : la machine s'arrête seulement à la fin de la passe. *FEED HOLD waits for the end of the pass.*
- [ ] GRBL 1.1 en TOUR : un G76 est refusé avec la raison, un tournage simple passe. *GRBL 1.1: G76 refused with the reason, plain turning runs.*

## 28. Changeur d'outils / *Tool changer*

Expérimental, essayé seulement avec le simulateur. Il faut FluidNC et sa macro `m6_macro` (RapidChange), avec une broche qui tourne dans les deux sens. **Ordre des essais : simulateur, puis machine sans outil, puis un seul outil. Main sur l'arrêt d'urgence.** *Experimental, simulator only. FluidNC with its RapidChange `m6_macro`. Try without a tool first, hand on the E-stop.*

- [ ] TOOL › ATC : la macro de la carte est reconnue, mettre le nombre de pochettes et choisir qui donne la longueur. *The macro is found; set the pockets and the length source.*
- [ ] CHARGER T1 broche vide : question de sécurité la première fois, puis message CHANGEMENT EN COURS. *Safety question the first time, then the message.*
- [ ] Après le changement : outil en broche juste, longueur juste (toucher le Z0 avec deux outils différents). *Right tool, right length: touch Z0 with two tools.*
- [ ] Pendant le changement : FEED HOLD et corrections refusés, RESET arrête tout. *FEED HOLD and overrides refused, RESET stops everything.*
- [ ] Après un RESET pendant le changement : OUTIL EN BROCHE INCONNU, aucun programme ne part avant d'indiquer l'outil. *No program starts before the tool is told.*
- [ ] Éteindre et rallumer la carte avec un outil en broche, puis changer : l'outil est bien rangé dans sa pochette. *Power cycle with a tool in the spindle: it is put back in its pocket.*
- [ ] Capteur qui ne voit pas l'outil : programme arrêté, pas de reprise automatique. *Sensor failure: program stopped, never resumed by itself.*

## 29. Carte Mach3 USB (RNR) / *Mach3 USB board*

Bêta, essayé seulement avec le simulateur. Fiche d'aide : « Carte Mach3 USB (RNR) ». **Ordre : moteurs coupés, puis sans outil, la main sur l'arrêt d'urgence câblé.** *Beta, simulator only so far. Motors off first, then no tool, hand on the wired emergency stop.*

- [ ] Carte branchée, Mach3 fermé : le port MACH3 USB (RNR) apparaît (noter Windows, Mac ou Linux). *The port shows up (tell which system).*
- [ ] Linux : AUTORISER, puis la connexion marche sans redémarrer. *Linux: ALLOW, then it connects.*
- [ ] IMPORT MACH3 : les valeurs sont celles de Mach3 (pas/mm, vitesses, accélérations, entrées). *Imported values match Mach3.*
- [ ] Avant ENREGISTRER, un jog est refusé. *Before SAVE, a jog is refused.*
- [ ] EXPORT de la machine (`.vcnc`), IMPORT sur un autre ordinateur : mêmes valeurs. *Export the machine, import it on another computer: same values.*
- [ ] Moteurs coupés : chaque capteur, le palpeur et l'arrêt d'urgence s'affichent dans ENTRÉES. *Each input shows up.*
- [ ] Jog de 1 mm, puis 100 mm par axe : bon sens, bonne distance (à mesurer). *Right direction and distance.*
- [ ] Machine sans capteur : pas de homing demandé, le programme part après le zéro pièce. Capteurs ajoutés ensuite : ZERO RET est demandé. *No switches: no homing asked. Switches added: homing asked.*
- [ ] ZERO RET deux fois : même position au comparateur. *Homing twice: same position.*
- [ ] Après ZERO RET, la position machine affichée est le recul du capteur (ex. -0.5), pas la distance parcourue. Puis RESET, UNLOCK et un jog de 1 mm : la position continue d'où elle était. *After homing the machine position is the pull-off, not the distance travelled. RESET, UNLOCK, 1 mm jog: it goes on from there.*
- [ ] Capteur de limite touché à la main pendant un jog lent : noter ce qui se passe. *Limit switch pressed during a slow jog: tell what happens.*
- [ ] Arrêt d'urgence pendant un mouvement : arrêt immédiat, ALARM 90, homing redemandé. *Emergency stop: stops at once, ALARM 90.*
- [ ] Câble USB débranché pendant un mouvement lent : la machine s'arrête, la broche aussi ? *USB unplugged: does it stop, spindle too?*
- [ ] Programme à vide de 10 minutes, retour à X0 Y0 : même position qu'au départ. *10 minutes in the air, back to zero: same position.*
- [ ] S-curve à 0, 20 puis 50 ms, même programme à vide : moins de chocs ou de vibrations ? Même position à la fin ? *S-curve at 0, 20, 50 ms: fewer shocks, same end position?*
- [ ] Broche : vitesse à 100 % et 50 %, arrosage, brouillard sur les bonnes sorties. *Spindle, flood and mist outputs.*

## 30. Plan d'usinage et porte-outil / *Work plan and tool holder*

Essayé seulement par calcul et simulation. **Premier passage outil levé, sans pièce.** *Checked by simulation only. First run with the tool up, no part.*

- [ ] VPS › WORK PLAN : deux opérations, deux outils → PROGRAM TO LIST PROG → **à vide** : ordre juste, M6 au bon moment, broche arrêtée et outil en haut avant le changement. *Right order, M6 at the right time, spindle stopped and tool up before the change.*
- [ ] Même plan dans une chute : les cotes mesurées sont celles du plan, avec et sans finition. *In scrap: measured sizes match, with and without finishing.*
- [ ] TOOL › DANS LE PORTE-OUTIL : mesurer la sortie, comparer la marge de la simulation avec la vraie, machine arrêtée. *Compare the clearance of the simulation with the real one, machine stopped.*
- [ ] Filetage à la fraise et chanfrein : essayer d'abord dans une chute, avec la pièce qui va avec. *Thread milling and chamfer: scrap first.*

## 31. Écran à distance (téléphone, tablette) / *Remote screen (phone, tablet)*

Essayé seulement avec le simulateur. **SIMULATION d'abord, puis la machine sans outil, la main sur l'arrêt d'urgence câblé.** *Checked with the simulator only. SIMULATION first, then the machine with no tool and a hand on the wired emergency stop.*

- [ ] MACHINE › SETTING › ÉCRAN À DISTANCE : ON, ouvrir l'adresse sur le téléphone (même Wi-Fi), taper le code. Noter le téléphone et le navigateur. *Turn it ON, open the address on the phone (same Wi-Fi), type the code. Tell the phone and browser.*
- [ ] Scanner le code QR avec l'appareil photo : la page s'ouvre déjà connectée. *Scan the QR code with the camera: the page opens already connected.*
- [ ] JOG par pas, puis CONT : le mouvement s'arrête dès que le doigt se lève. *Step jog, then CONT: it stops when the finger is lifted.*
- [ ] Wi-Fi du téléphone coupé pendant un JOG CONT : arrêt en 1 seconde environ. *Phone Wi-Fi cut during a CONT jog: stops in about 1 second.*
- [ ] Wi-Fi coupé pendant un programme lancé du téléphone : FEED HOLD en 2 secondes environ, rien ne repart au retour du Wi-Fi, CYCLE START reprend. *Wi-Fi cut during a program started from the phone: FEED HOLD in about 2 seconds, nothing restarts by itself, CYCLE START resumes.*
- [ ] Même essai en verrouillant le téléphone. *Same test by locking the phone.*
- [ ] Programme lancé au PC, puis téléphone coupé : le programme continue. *Program started on the PC, phone cut: it goes on.*
- [ ] FEED HOLD et RESET du téléphone pendant un mouvement, avec la fenêtre de Vanadium réduite. *FEED HOLD and RESET from the phone during a move, with the Vanadium window minimized.*
---
Merci ! Un essai réussi ou raté, même court, aide : bouton **REPORT** ou une issue sur GitHub.
*Thanks! Any result helps: REPORT button or a GitHub issue.*
