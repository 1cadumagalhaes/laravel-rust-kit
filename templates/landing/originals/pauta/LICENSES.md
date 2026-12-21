# Licenças e atribuições — PAUTA

Todos os arquivos em `templates/landing/originals/pauta/` são locais, offline e distribuídos sem dependências de CDN ou rede externa.

## Fontes (subset pt-BR local em `fonts/`)

- **Noto Sans** (`ExtraCondensedBlack`, `CondensedBlack`, `CondensedBold`, `Regular`, `Medium`, `Bold`) — © Google / Noto Project. Licença **Apache License 2.0** (`fonts/LICENSE-Noto-Apache2.txt`). Subsets gerados localmente a partir das fontes do sistema (`/usr/share/fonts/noto/`) com `fontTools.subset`, preservando `tnum`, `lnum`, `kern`, `liga`, `ccmp` e `locl`.
- **Liberation Mono** (`Regular`, `Bold`) — © Red Hat / Liberation Fonts Authors. Licença **SIL Open Font License 1.1** (`fonts/LICENSE-Liberation-OFL.txt`). Subsets gerados localmente a partir de `/usr/share/fonts/liberation/`.

## Imagens, gravura e texturas autorais (`assets/`)

Geradas deterministicamente e offline por scripts locais deste repositório (`target/pauta-qa/generate_assets.py` e `target/pauta-qa/generate_og.py`), sem uso de fotografias de terceiros nem APIs externas:

- `assets/sax-engraving.webp` — xilogravura/gravura bicolor autoral de saxofonista (preto tinta + azul bic) em fundo transparente.
- `assets/sax-detail.webp` — recorte vertical do detalhe do saxofone para a tira contínua da jornada.
- `assets/poster-paper.webp` — textura contínua de papel amarelo-manteiga de cartaz serigráfico com fibras.
- `assets/ticket-paper.webp` — textura contínua de papel-algodão creme para ingresso impresso.
- `assets/tape-strip.png` — fita crepe translúcida rasgada com canal alfa.
- `assets/grain.png` — granulação monocromática sutil estática.
- `assets/favicon.svg` — monograma vetorial autoral `P` sobre selo picotado.
- `assets/og-pauta.png` — imagem de prévia social (`1200×630`) composta localmente com os recursos acima.

## Código-fonte

`index.html`, `styles.css`, `data.js` e `app.js` seguem a licença raiz do repositório (`LICENSE`).
