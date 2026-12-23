<!-- mots: mach3 rnr usb a720 rnrmotion carte axes xml profil moteurs ports pins -->
# Carte Mach3 USB (RNR)

⚠ **Expérimental** : essayé seulement avec le simulateur, jamais sur une vraie carte. Premier essai **moteurs coupés**, puis sans outil, la main sur un arrêt d'urgence **câblé qui coupe l'alimentation des moteurs**.

Pour les cartes USB vendues avec Mach3 et le plugin `RnRMotion.dll` (USB `a720:f803`). La carte ne garde aucun réglage et ne connaît pas le G-code : c'est VANADIUM qui calcule tous les mouvements. Mach3 doit être fermé.

## Première connexion

1. Branche la carte, choisis le port **MACH3 USB (RNR)**, puis CONNECT. Sous Linux, AUTORISER la première fois. Sans carte : **SIMULATION Mach3 USB**.
2. Ouvre MACHINE › PARAMETERS. **IMPORT MACH3** lit le profil `.xml` du dossier de Mach3 (souvent `C:\Mach3\Mach3Mill.xml`). Sans profil, remplis la page à la main.
3. Vérifie chaque valeur, puis **ÉCRIRE**. Avant ça, aucun mouvement n'est accepté.
4. Moteurs coupés, appuie sur chaque capteur et sur l'arrêt d'urgence : la ligne ENTRÉES doit les montrer.
5. Moteurs en marche, fais un jog de 1 mm par axe : le sens et la distance doivent être justes. Ensuite seulement, ZERO RET.

Les réglages sont dans le fichier `mach3.txt` du dossier de réglages de VANADIUM : garde une copie.

## S-curve (accélération progressive)

Dans HOMING ET LIMITES, **S-curve** est le temps que met l'accélération à arriver, en ms. À 0, elle arrive d'un coup, comme sur GRBL. Avec 20 à 50 ms, la machine démarre et freine en douceur : moins de chocs et de vibrations.

- Le trajet et la vitesse dans les coins ne changent pas. Le programme dure un peu plus longtemps.
- ⚠ FEED HOLD s'arrête un peu plus loin. L'arrêt d'urgence et RESET ne sont pas adoucis.
- Règle d'abord vitesses et accélérations à 0 ms, puis augmente par pas de 10 ms.

## Sécurité

⚠ La carte ne surveille pas l'ordinateur : s'il plante, la broche peut continuer à tourner. RESET passe par l'USB, il ne remplace pas l'arrêt d'urgence câblé.

L'ordinateur doit rester éveillé pendant un programme : désactive la mise en veille.

## Limites

- Axes X, Y, Z et A ; moteurs dans l'ordre X, Y, Z, A. Pas de homing de A.
- La réaction exacte de la carte aux capteurs de limite n'est pas confirmée.
- Pas les autres cartes Mach3 (Ethernet, port parallèle, autre plugin).
- Pas de THC plasma ni de filetage au tour avec cette carte.

Le protocole de la carte vient du projet libre GRBL2MACH (`github.com/manuprendlair/GRBL2MACH`).

Voir aussi : [MACHINE](ecran-machine.md), [Alarmes](alarmes.md), [Sécurité](securite.md).
