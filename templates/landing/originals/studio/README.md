# VÃO — Estúdio de impressão 3D (vitrine de demonstração)

Landing page standalone em **pt-BR** apresentando a **Luminária Duna** e sua família de objetos domésticos impressos em 3D (**Vaso Sopro** e **Bandeja Maré**).

> **Aviso de demonstração:** preços, prazos, sacola local (`localStorage`), simulação de pedido e formulário de encomenda personalizada são apenas ilustrativos e funcionam exclusivamente no navegador. Não há cobrança, envio de dados, telemetria ou requisições externas.

## Conteúdo da vitrine

- `index.html` — marcação semântica pt-BR, SEO/OpenGraph/JSON-LD (`Product`), **CSP estrita** sem JS inline e sem CSS inline (`default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'none'; form-action 'none'; base-uri 'self'; object-src 'none';`).
- `styles.css` — sistema de tokens semânticos com alternância dia/crepúsculo (`data-light="day" | "dusk"`), tipografia fluida (`clamp`) com `tabular-nums`, `:focus-visible`, `@media (hover: hover)` e respeito integral a `prefers-reduced-motion`.
- `app.js` — alternância de luz dia/crepúsculo preservando a oferta, troca real de acabamento nas 3 peças (dia e crepúsculo no hero), sacola local persistente com `<dialog>` modal e controle de quantidade, simulação de pedido de demonstração e validação acessível do formulário de encomenda personalizada.
- `assets/*.webp` — 21 renders fotográficos 3D autorais gerados localmente em CUDA (`target/studio-qa/render_studio.cu` + `target/studio-qa/postprocess.py`):
  - Hero desktop (`1600×1000`) e mobile (`960×760`): **Marfim translúcido**, **Âmbar mel** e **Grafite mineral** em luz do dia e crepúsculo.
  - `exploded-duna.webp` (`1200×1200`): corte explodido da mesma Luminária Duna revelando cúpula vazada, anel difusor, lâmpada LED E27, soquete, lastro de aço, base com canaleta, fio têxtil laranja e interruptor físico.
  - `macro-duna.webp` (`1200×920`): close-up sob luz rasante evidenciando as microestrias horizontais FDM.
  - `shelf-familia.webp` (`1600×760`): prateleira contínua de concreto reunindo Luminária Duna, Vaso Sopro e Bandeja Maré em escala coerente.
  - `vaso-*.webp` (`960×1040`) e `bandeja-*.webp` (`1080×780`): retratos individuais nos 3 acabamentos.
- `fonts/adwaita-sans-vf.woff2` — fonte variável local (58 KB, subconjunto Latino + português + `tnum`), SIL OFL 1.1.
- `favicon.svg` — ícone geométrico original.
- `LICENSES.md` e `licenses/AdwaitaSans-OFL-1.1.txt` — licenças e procedência completas.

## Como executar localmente

```bash
python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/studio
```

Abra o endereço `http://127.0.0.1:<PORTA>/` exibido pelo servidor.

## Como regenerar os renders 3D (requer GPU NVIDIA + CUDA `nvcc`)

```bash
/opt/cuda/bin/nvcc -O3 -arch=sm_86 -use_fast_math target/studio-qa/render_studio.cu -o target/studio-qa/render_studio
python3 target/studio-qa/build_assets.py
```

## Verificação

O script `target/studio-qa/verify.mjs` sobe o `python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/studio`, valida HTTP 200, CSP, zero erros/requisições externas, ausência de overflow em 375/1280/1440 px, visibilidade na primeira dobra, interações de luz/acabamento/sacola/formulário, navegação por teclado, `prefers-reduced-motion`, axe-core (quando disponível localmente) e encerra o servidor automaticamente ao final.
