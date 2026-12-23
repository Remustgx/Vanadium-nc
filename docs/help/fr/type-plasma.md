<!-- mots: plasma torche percage saignee kerf thc hauteur arc decoupe type -->
# Table plasma

⚠ **Expérimental** : essayé seulement avec les simulateurs. Fais les premiers essais torche débranchée.

Le type **PLASMA** se choisit à la première connexion, ou dans MACHINE › SETTING. L'interface passe en vue de dessus et les gabarits de fraisage disparaissent.

## Torche

- **TORCHE ON** : tenir le bouton **1 seconde**. Un toucher court ne fait rien.
- **TORCHE OFF** : pendant un programme, c'est un FEED HOLD, qui éteint la torche.
- **FEED HOLD** éteint la torche. CYCLE START demande une confirmation avant de la rallumer.
- **DRY RUN** : le programme tourne, la torche ne s'allume jamais.
- `$32=1` (mode laser) est refusé.

## Préparer une coupe

1. Page [TOOL](ecran-tool.md) : saignée, vitesse, hauteur et temps de perçage, hauteur de coupe. Prends les valeurs de la table du poste plasma.
2. Page [VPS](ecran-vps.md) : ouvre un dessin DXF ou SVG. Les trous sont coupés avant le contour.
3. Fais le zéro Z sur la tôle, puis un DRY RUN.

## Hauteur de torche (THC)

| Contrôleur | THC |
|---|---|
| grblHAL | dans la carte, avec le module plasma ; tension et état affichés |
| GRBL 1.1 | boîtier externe, que VANADIUM ne voit pas |
| FluidNC | boîtier externe, que VANADIUM ne voit pas |

Un THC externe peut décaler le Z : refais le zéro Z avant chaque programme.

Voir aussi : [Sécurité](securite.md), [M3 / M5](m03.md).
