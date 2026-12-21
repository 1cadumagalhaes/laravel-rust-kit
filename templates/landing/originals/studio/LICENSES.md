# Licenças e procedência dos recursos

Todos os recursos servidos por `templates/landing/originals/studio/` são locais e carregados sem dependências ou requisições externas.

## Tipografia

- **Adwaita Sans (Variable Font: `opsz` 14–32, `wght` 100–900)** — arquivo `fonts/adwaita-sans-vf.woff2` (58 KB, subconjunto Latino + português + `tnum`).
  - Origem local: `/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf` (derivada de Inter v4.001, © 2016 The Inter Project Authors).
  - Licença: **SIL Open Font License, Version 1.1**. Texto integral preservado em `licenses/AdwaitaSans-OFL-1.1.txt`.

## Imagens 3D autorais

- Todas as fotografias/renders em `assets/*.webp` (Luminária Duna em dia/crepúsculo e nos 3 acabamentos, corte explodido, detalhe macro FDM, prateleira contínua da família, Vaso Sopro e Bandeja Maré) são **obras autorais originais**, geradas localmente via ray tracing/path tracing Monte Carlo em CUDA (`target/studio-qa/render_studio.cu` + pós-processamento HDR em `target/studio-qa/postprocess.py`), sem banco de imagens externo e sem marcas de terceiros.

## Marca vetorial e ícones

- A marca vazada **VÃO**, o `favicon.svg` e eventuais ícones geométricos mínimos são vetores SVG originais criados exclusivamente para esta vitrine de demonstração.

## Código HTML, CSS e JavaScript

- `index.html`, `styles.css` e `app.js` são código autoral sem bibliotecas externas em runtime.
