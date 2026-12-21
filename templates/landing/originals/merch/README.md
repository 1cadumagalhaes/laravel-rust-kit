# entrelinha — lookbook comprável (demonstração standalone)

Loja minimalista estática em pt-BR para a direção autoral **entrelinha**: roupas e acessórios para quem escreve código, sem códigos de marketing, sem estética de terminal, sem neons, gradientes ou prova social inventada.

## O que contém

- `index.html` — página standalone semântica em `pt-BR`, metadados SEO / Open Graph locais, JSON-LD de demonstração e `<meta http-equiv="Content-Security-Policy">` estrita sem `'unsafe-inline'`.
- `styles.css` — sistema de design de papel branco frio (`#f4f5f6`), tinta preta (`#111214`) e um único ponto de costura vermelho (`#b8251e`), grid editorial assimétrico, tipografia `Inter` local (`tabular-nums`), foco visível, alvos táteis `>= 40–44px` e respeito a `prefers-reduced-motion`.
- `app.js` — módulo ES local responsável por:
  - alternância assinatura **Peça / Ponto** (flat lay ↔ macro da trama e bordado) em cada produto;
  - seleção de cores (troca real de placas de estúdio) e tamanho obrigatório com validação acessível;
  - modal **Guia de medidas** (`<dialog>`) com tabela completa em centímetros e retorno de foco;
  - gaveta **Sacola** (`<dialog>`) editável em memória (quantidade, remoção, subtotal e total em `R$`);
  - **Checkout simulado** explícito (sem cobrança, sem envio de dados, sem coleta ou cookies).
- `assets/fonts/` — subset local da fonte **Inter** (400, 500, 600) em WOFF2.
- `assets/img/` — 18 placas de estúdio em WebP (`1200×1500`): 3 peças × 3 cores × 2 vistas (`Peça` e `Ponto`).
- `LICENSES.md` — origem e licenciamento dos ativos locais.

## Como executar localmente

```bash
python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/merch
```

Abra a URL impressa no terminal (ex.: `http://127.0.0.1:<porta>/`).

## Regenerar ativos e evidências QA (em `target/merch-qa/`)

- `python3 target/merch-qa/subset_fonts.py` — gera os arquivos `.woff2` em `assets/fonts/`.
- `python3 target/merch-qa/generate_assets.py` — gera todas as placas PBR em `assets/img/`.
- `python3 target/merch-qa/verify_merch.py` — sobe servidor local efêmero, executa Playwright (Chromium) em `375×812` e `1280×800`, testa todas as interações, CSP, overflow, erros de console, `prefers-reduced-motion`, foco via teclado e `axe-core` (quando presente localmente), salva capturas em `target/merch-qa/screenshots/` e encerra o servidor.

## Limitações conhecidas (demonstração)

- **Oferta de demonstração explícita:** preços, estoque, sacola e pedido gerado (`DEMO-XXXX`) são inteiramente simulados em memória local. Nenhum pagamento, analytics ou requisição externa é executado.
- **Fotografia:** as placas `assets/img/*.webp` são sínteses PBR autorais locais; em produção podem ser substituídas 1:1 por fotografias físicas de estúdio mantendo os mesmos nomes de arquivo e proporção `4:5`.
- **Canonical / OG URL:** omitidos por não haver domínio público fixo nesta compilação estática; defina `<link rel="canonical">` e `og:url` absolutos ao publicar.
