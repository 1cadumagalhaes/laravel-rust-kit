# Licenças e proveniência dos ativos — Entrelinha

Este diretório (`templates/landing/originals/merch/`) é 100% autocontido e offline: nenhum recurso externo (CDN, fonte remota, imagem remota, script de terceiros ou endpoint de coleta) é carregado em tempo de execução.

## 1. Fotografia de estúdio e macros têxteis (`assets/img/*.webp`)

- **Origem:** geração local determinística por síntese PBR de tecidos (`target/merch-qa/generate_assets.py`), utilizando Python, NumPy, SciPy e Pillow.
- **Modelagem:** BRDF Oren-Nayar para algodão fosco, brilho rasante de microfibra (Charlie sheen), oclusão ambiente em múltiplas escalas, sombras direcionais de softbox em duas camadas e geometria analítica de malha jersey, ribana 1×1 / 3×1, sarja diagonal 3/1 e bordado em ponto cheio (satin stitch).
- **Licença:** obra autoral gerada localmente no repositório, sem ativos fotográficos de terceiros e sem restrições de licença externas.
- **Uso editorial:** os arquivos representam a direção de arte e composição de estúdio da marca demonstrativa Entrelinha, prontos para substituição 1:1 por fotografias físicas de estúdio em produção.

## 2. Tipografia (`assets/fonts/inter-*.woff2`)

- **Família:** Inter (pesos 400, 500 e 600), subset local para latim / pt-BR e pontuação tipográfica (incluindo `tnum`, `lnum`, `pnum`, `kern`, `calt`, `ccmp` e `locl`), comprimido em WOFF2 via `fontTools` + `woff2_compress`.
- **Autoria:** The Inter Project Authors / Rasmus Andersson (`https://github.com/rsms/inter`).
- **Licença:** SIL Open Font License, Version 1.1 (`OFL-1.1`).
  - O arquivo de fonte pode ser redistribuído e embutido livremente, inclusive em projetos comerciais, desde que mantida esta atribuição e não seja vendido isoladamente.
  - Texto completo oficial da licença: `https://openfontlicense.org/open-font-license-official-text/`.

## 3. Código da aplicação (`index.html`, `styles.css`, `app.js`)

- Código HTML, CSS e JavaScript vanilla escrito especificamente para esta demonstração, sem dependências externas em tempo de execução e sem código inline de script ou estilo.
