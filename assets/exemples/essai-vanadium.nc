%
(ESSAI VANADIUM NC - les codes machiniste emules par VANADIUM)
(Plaque MDF ou bois 130 x 100 x 12 mm minimum)
(Zero piece G54 : X0 Y0 coin avant gauche du contour, Z0 dessus de la plaque)
(T1 fraise 6 mm qui coupe au centre - T2 pointe a graver - T3 foret 3 mm)
(Regarde le panneau SOUS-PROGRAMME de MEMORY : il montre ce qui est envoye)
G21 G17 G40 G49 G80 G90 G94
G54

(===== 1. CONTOUR : rainure 120 x 90, coins R10, 2 passes de 1.5 mm =====)
T1 M6 (changement d outil emule : macro M6 et demande a l operateur)
S12000 M3
G0 Z5
G0 X60 Y0
G1 Z-1.5 F150
G1 X110 F800
G3 X120 Y10 I0 J10
G1 Y80
G3 X110 Y90 I-10 J0
G1 X10
G3 X0 Y80 I0 J-10
G1 Y10
G3 X10 Y0 I10 J0
G1 X60
G1 Z-3 F150
G1 X110 F800
G3 X120 Y10 I0 J10
G1 Y80
G3 X110 Y90 I-10 J0
G1 X10
G3 X0 Y80 I0 J-10
G1 Y10
G3 X10 Y0 I10 J0
G1 X60
G0 Z5

(===== 2. POCHE 24 x 24 a gauche, profondeur 2 mm =====)
G0 X11 Y36
G1 Z-2 F100
G1 X29 F700
G1 Y39
G1 X11
G1 Y42
G1 X29
G1 Y45
G1 X11
G1 Y48
G1 X29
G1 Y51
G1 X11
G1 Y54
G1 X29
(tour de finition)
G1 Y36
G1 X11
G1 Y54
G1 X29
G0 Z5
M5
M01 (ARRET OPTIONNEL : OPTION STOP pour inspecter)

(===== 3. GRAVURE G47 emulee =====)
T2 M6
S12000 M3
G0 Z5
G47 P0 (VANADIUM) X37.2 Y48 J8 R2 Z-0.3 F400 E100 (texte)
G47 P1 (####) X56.4 Y36 J5 R2 Z-0.3 F400 E100 (numero de serie : +1 a chaque piece)
G0 Z5
M5
M01

(===== 4. PERCAGE : cycles G7x / G8x emules en G0 G1 G4 =====)
T3 M6
S10000 M3
G0 Z5
(rangee du bas, Y12)
G0 X38 Y12
G99 G81 X38 Y12 Z-6 R2 F200 (G81 simple, retour au plan R)
X50 (cycle modal : un X seul = un autre trou)
G98 G83 X92 Y12 Z-8 R2 Q2 F200 (G83 debourrage, G98 = retour au Z de depart)
X104
G80
(rangee du haut, Y78)
G99 G73 X38 Y78 Z-6 R2 Q1 F200 (G73 brise-copeaux)
G82 X50 Y78 Z-4 R2 P0.5 F200 (G82 temporisation au fond)
G91 G81 X10 Y0 Z-8 R0 L3 F200 (G91 + L3 : 3 trous espaces de 10 mm)
G90 G80
G0 Z5
G99 G85 X92 Y78 Z-5 R2 F150 (G85 alesage, remontee en avance)
G89 X104 Y78 Z-5 R2 P0.3 F150 (G89 alesage + temporisation)
G80
/ G0 X0 Y95 (BLOCK DELETE actif : cette ligne est sautee)
G0 Z25
M5
G0 X0 Y95
M30
%
