# Enxerto — Oficina ilustrada de fruticultura de quintal

Protótipo standalone em português brasileiro (`pt-BR`), concebido como **cartaz de feira em litografia botânica brasileira** e mini-aula interativa contínua da copa às raízes, sobre fundo **rosa goiaba** lavado com fibra de papel.

> **Aviso de simulação offline:** este protótipo é 100% demonstrativo. Não faz requisições externas, não usa CDN, não coleta nem armazena dados pessoais e não realiza inscrições ou cobranças reais. Valores (`R$ 85`), datas e vagas exibidas no envelope de sementes são fictícios.

## Arquivos do protótipo

- `index.html` — HTML estático semântico (`lang="pt-BR"`) com CSP restrita (`default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'none'; form-action 'none'`).
- `styles.css` — layout contínuo da árvore monumental em desktop (`1440×3800`) e composição vertical própria para mobile (`750×4750`, abaixo de `760px`), sem cartões de SaaS ou barra superior.
- `app.js` — estado local em memória:
  1. Escolha do ramo cítrico (**Limão-taiti**, **Laranja-pera** ou **Mexerica-poncã**) via etiquetas amarradas (`<fieldset>` + `<input type="radio">`), com consequência visual na copa (frutos inteiros, em corte e morfologia foliar), no cavaleiro enxertado, no broto/fruto final e no resumo do envelope.
  2. Prática ampliada na cicatriz do tronco com arraste/toque direto **e** controles equivalentes por botão/teclado (`Encaixar o ramo`, 5 voltas de fita com `<input type="range">` e calendário biológico honesto: dia 0 → dia 10 → dia 21 → dia 45 → ~2 anos).
  3. Envelope de sementes nas raízes com validação acessível (`aria-invalid`, `aria-describedby`, foco no primeiro campo inválido), carimbo visual `RESERVADO` em simulação local e botão de limpeza.
- `assets/` — pranchas WebP originais geradas proceduralmente via Cairo + NumPy + SciPy + Pillow, `favicon.svg` autoral e fontes Noto subsetadas localmente em `assets/fonts/`.

## Fontes locais e licenças

Ver [assets/fonts/FONTS-NOTICE.md](assets/fonts/FONTS-NOTICE.md) e [assets/fonts/OFL-1.1.txt](assets/fonts/OFL-1.1.txt). Todas as fontes (`Noto Serif Display Condensed Black`, `Noto Serif`, `Noto Sans Mono`) são distribuídas localmente sob **SIL Open Font License 1.1** (`noto-fonts`, `Copyright 2022 The Noto Project Authors`).

## Como regenerar a arte e verificar localmente

Os scripts de geração e evidências de QA ficam em `target/orchard-qa/`:

```bash
# 1. Regenerar pranchas botânicas (determinístico)
python3 target/orchard-qa/generate_assets.py

# 2. Servir localmente (ou deixar verify.mjs subir e encerrar automaticamente)
python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/orchard

# 3. Executar suíte Playwright (375px / 1280px, mouse, toque, teclado, reduced motion)
node target/orchard-qa/verify.mjs
```

## Limitações conhecidas da verificação

- `axe-core` não está instalado no ambiente local (`axeAvailable: false` em `target/orchard-qa/report.json`). As checagens de acessibilidade foram executadas diretamente via Playwright (um único `<h1>`, `alt` em todas as imagens, `width`/`height`, `<label>` em todos os campos, alvos `>= 24×24`, caminhada de `Tab` com `:focus-visible`, amostras de contraste WCAG `6.39:1`–`11.28:1` e `prefers-reduced-motion: reduce`).
