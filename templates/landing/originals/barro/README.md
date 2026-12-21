# BARRO — Kit de cerâmica de mesa para duas pessoas

Protótipo standalone demonstrativo em português brasileiro (`pt-BR`) concebido como capa de revista de interiores e história contínua de uma tarde sobre gesso lavanda, com tipografia em berinjela e imagens fotorrealistas geradas localmente via ray tracing físico em CUDA.

> **Aviso de simulação offline:** este protótipo é 100% demonstrativo. Não faz requisições externas, não usa CDN, não envia nem armazena dados pessoais, não realiza pedidos reais nem cobranças. Endereço, logística de R$ 24 e valores exibidos são demonstrativos.

## Arquivos

- `index.html` — HTML semântico (`lang="pt-BR"`) com CSP restrita (`default-src 'self'; img-src 'self'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'none'; form-action 'none'; base-uri 'self'`) e metadados Open Graph.
- `styles.css` — layout contínuo sem overlays ilegíveis, fita de argila sinuosa ligando a narrativa, chamadas manuscritas ao redor da caixa explodida no desktop e grade legível no mobile (`375px`), `:focus-visible`, `@media (hover: hover)` e `prefers-reduced-motion: reduce`.
- `app.js` — estado local em memória:
  1. Troca sincronizada dos 3 esmaltes (**Aveia salpicada**, **Ameixa mate**, **Sálvia de cinza**) entre o seletor compacto do hero, a galeria de amostras, a foto principal, a prateleira do forno e o resumo.
  2. Controle de quantidade (`1` a `4` kits, exibindo o total de canecas em `tabular-nums`) e alternância de logística local em São Paulo (retirada em Pinheiros vs entrega/coleta demonstrativa).
  3. Validação acessível do formulário demonstrativo (`aria-invalid`, `aria-describedby`, foco no campo inválido) com geração de resumo local e botão de limpeza.
- `assets/` — fotografias renderizadas localmente por `target/barro-qa/render_barro.cu` (path tracing Monte Carlo em CUDA, sem ativos externos), superfície de gesso lavanda e fita sinuosa de argila geradas em `target/barro-qa/generate_surfaces.py`, `favicon.svg` e fontes Noto subsetadas localmente (`assets/fonts/`, SIL OFL 1.1).

## Fontes e licenças

Ver [assets/fonts/FONTS-NOTICE.md](assets/fonts/FONTS-NOTICE.md) e [assets/fonts/OFL-1.1.txt](assets/fonts/OFL-1.1.txt). Todas as fontes (`Noto Serif Display` e `Noto Sans`) vêm do Google Noto Project (`Copyright 2022 The Noto Project Authors`), sob **SIL Open Font License 1.1**. Todas as imagens e texturas foram geradas proceduralmente neste repositório sem material de terceiros.

## Como regenerar e verificar localmente

```bash
python3 target/barro-qa/subset_fonts.py
python3 target/barro-qa/generate_surfaces.py
/opt/cuda/bin/nvcc -O3 -arch=sm_86 target/barro-qa/render_barro.cu -o target/barro-qa/render_barro
bash target/barro-qa/render_all.sh
python3 target/barro-qa/postprocess_renders.py
node target/barro-qa/verify.mjs
```
