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

1. Page [TOOL](ecran-tool.md) : la **charte de coupe**, une ligne par matériau et épaisseur. Recopie les valeurs de la charte de ton poste plasma. **+ LIGNE** copie la ligne utilisée. Le courant est un aide-mémoire : il se règle sur le poste.
2. Page [VPS](ecran-vps.md) : choisis la **tôle** dans la charte, puis ouvre un dessin DXF ou SVG. Les trous sont coupés avant le contour.
3. Fais le zéro Z sur la tôle, puis un DRY RUN.

⚠ Un programme déjà créé garde ses valeurs : si tu changes de tôle, refais-le dans VPS.

## Hauteur de torche (THC)

| Contrôleur | THC |
|---|---|
| grblHAL | dans la carte, avec le module plasma ; tension et état affichés |
| GRBL 1.1 | boîtier externe, que VANADIUM ne voit pas |
| FluidNC | boîtier externe, que VANADIUM ne voit pas |

Un THC externe peut décaler le Z : refais le zéro Z avant chaque programme.

Voir aussi : [Sécurité](securite.md), [M3 / M5](m03.md).
