# Fontes locais e licenças — Enxerto

Todas as fontes em `templates/landing/originals/orchard/assets/fonts/` foram copiadas e reduzidas (subset) localmente a partir do pacote do sistema `noto-fonts` (`/usr/share/fonts/noto/`), sem uso de CDN ou requisições externas.

- **Origem:** Google Noto Project (`https://github.com/notofonts/latin-greek-cyrillic`), `Copyright 2022 The Noto Project Authors`
- **Licença:** SIL Open Font License, Version 1.1 (`OFL-1.1.txt`), sem Reserved Font Name (`OFL-1.1-no-RFN`).
- **Arquivos incluídos:**
  - `noto-serif-display-condensed-black.ttf` (subset de `NotoSerifDisplay-CondensedBlack.ttf`)
  - `noto-serif-regular.ttf` (subset de `NotoSerif-Regular.ttf`)
  - `noto-serif-italic.ttf` (subset de `NotoSerif-Italic.ttf`)
  - `noto-serif-semibold.ttf` (subset de `NotoSerif-SemiBold.ttf`)
  - `noto-sans-mono-medium.ttf` (subset de `NotoSansMono-Medium.ttf`)
- **Subset aplicado:** `fontTools.subset` mantendo `U+0020-007E, U+00A0-00FF, U+2010-2015, U+2018-201D, U+2022, U+2026, U+2190-2193, U+00B0, U+00BA, U+00AA, U+00D7, U+00B7, U+2192, U+2713` e recursos OpenType `kern, liga, clig, tnum, lnum, onum, pnum` para português brasileiro e números tabulares.
