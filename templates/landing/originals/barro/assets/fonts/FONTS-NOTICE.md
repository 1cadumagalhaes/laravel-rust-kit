# Fontes locais e licenças — BARRO

Todas as fontes em `templates/landing/originals/barro/assets/fonts/` foram copiadas e reduzidas (subset) localmente a partir do pacote do sistema `noto-fonts` (`/usr/share/fonts/noto/`), sem CDN e sem requisições externas.

- **Origem:** Google Noto Project (`https://github.com/notofonts/latin-greek-cyrillic`), `Copyright 2022 The Noto Project Authors`
- **Licença:** SIL Open Font License, Version 1.1 (`OFL-1.1.txt`), sem Reserved Font Name.
- **Arquivos incluídos:**
  - `noto-serif-display-regular.ttf` (subset de `NotoSerifDisplay-Regular.ttf`, peso 400)
  - `noto-serif-display-medium.ttf` (subset de `NotoSerifDisplay-Medium.ttf`, peso 500)
  - `noto-serif-display-italic.ttf` (subset de `NotoSerifDisplay-Italic.ttf`, peso 400 itálico)
  - `noto-sans-regular.ttf` (subset de `NotoSans-Regular.ttf`, peso 400)
  - `noto-sans-medium.ttf` (subset de `NotoSans-Medium.ttf`, peso 500)
  - `noto-sans-semibold.ttf` (subset de `NotoSans-SemiBold.ttf`, peso 600)
- **Subset:** `fontTools.subset` com `U+0020-007E, U+00A0-00FF, U+0152-0153, U+2010-2015, U+2018-201D, U+2022, U+2026, U+2190-2193, U+2212, U+2713` e recursos OpenType `kern, liga, clig, tnum, lnum, onum, pnum, salt` para português brasileiro e números tabulares.
