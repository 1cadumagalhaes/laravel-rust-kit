# Ausente — Arquivo 04 (Santos, 1976)

Protótipo estático *standalone* em português brasileiro do clube de mistérios **Ausente** (uma carta física por mês). A experiência é apresentada como uma mesa de fórmica verde-bilhar vista de cima, sem estrutura de página de marketing.

## O que contém

- `index.html`: marcação semântica estática em pt-BR, com Política de Segurança de Conteúdo (`Content-Security-Policy`) restritiva (`default-src 'self'; connect-src 'none'; form-action 'none'`), sem JavaScript inline, sem `<style>` inline e sem CDNs.
- `assets/styles.css`: layout full-bleed responsivo (`1280px` mesa livre e `375px` mesa recortada com visualização de um objeto por vez), `:focus-visible`, `prefers-reduced-motion`, `@media (hover: hover)` e contraste verificado.
- `assets/maps.js`: coordenadas exatas (em `%`) das 16 janelas da fachada e dos 4 módulos da planta baixa, geradas a partir das mesmas dimensões dos scripts gráficos.
- `assets/app.js`: abertura por arraste/puxada da aba, clique ou teclado; arraste livre, flip frente/verso, lupa de inspeção (`<dialog>`), movimento por setas, índice acessível, validação da contradição espacial real (`4º andar, 3ª coluna` + `vão de 6,00 m entre 402 e 404`), revelação visual na própria fotografia e simulação estritamente local do canhoto de assinatura.
- `assets/img/`: 14 imagens WebP autorais geradas localmente por scripts procedurais e um raytracer PBR em C (em `target/archive-qa/generators/`), sem copiar ativos externos:
  - Mesa de fórmica verde-bilhar gasta e camada de luz diagonal de persiana (`desk-surface.webp`, `desk-slats.webp`).
  - Envelope aéreo creme *par avion* com bordas azul/vermelha, canto superior direito amassado, selo autoral de ponte pênsil, carimbo postal de Santos (14 jul 1976), carimbo violeta `AUSENTE`, aba separada e forro interno (`envelope-body.webp`, `envelope-flap.webp`, `envelope-interior.webp`).
  - Chave antiga de latão com plaqueta gravada `403` (`key-403.webp`), traçada em 3D SDF PBR (Cook-Torrance/GGX) com sombra direcional.
  - Fotografia analógica prata-gelatina do Edifício Solimar antes e depois da revelação, mais verso carimbado (`photo-fachada-bw.webp`, `photo-fachada-revelada.webp`, `photo-verso.webp`).
  - Planta heliográfica dobrada do 4º pavimento e verso com corte vertical da prumada (`blueprint-front.webp`, `blueprint-back.webp`).
  - Bilhete manuscrito de hotel (`Hotel Atlântico do Boqueirão`) e verso com registro do claviculário (`hotel-note-front.webp`, `hotel-note-back.webp`).
  - Papel timbrado com dobra tripla para a carta de resposta (`letter-paper.webp`).
- `assets/fonts/`: subconjuntos WOFF2 locais (cobertura pt-BR e pontuação tipográfica) de fontes OFL do sistema, acompanhados de suas licenças em `assets/fonts/LICENSES/`:
  - `Noto Serif`, `Noto Serif Display` e `Noto Sans` (`LICENSE-noto-fonts.txt`).
  - `Liberation Mono` (`LICENSE-ttf-liberation.txt`).

## Aquisição e dados (somente exemplo)

Os valores exibidos no canhoto postal dentro da carta de resposta (`R$ 49,00 / mês` e `R$ 132,00 / trimestre`) são **preços de exemplo fictícios**. O formulário não envia requisições pela rede, não usa `localStorage`/cookies nem coleta dados pessoais: apenas valida localmente e exibe uma confirmação simulada no próprio navegador.

## Como executar localmente

```bash
python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/archive
```

Abra a URL `http://127.0.0.1:<porta>/` exibida pelo servidor.

## Como regenerar imagens, fontes e evidências de QA

Os scripts reproduzíveis ficam em `target/archive-qa/` (fora da pasta servida):

- `target/archive-qa/generators/build_fonts.py`: gera os `.woff2` e copia as licenças OFL.
- `target/archive-qa/generators/gen_desk.py`, `gen_envelope.py`, `gen_key_tag.py` + `gen_key.c`, `gen_facade.py`, `gen_blueprint.py`, `gen_hotel_note.py`, `make_maps.py`: geram todos os ativos WebP e `assets/maps.js`.
- `node target/archive-qa/verify.mjs`: sobe `http.server`, testa `375px`/`1280px`, rede local, console/CSP, arraste, toque, teclado, foco, `prefers-reduced-motion` e `axe-core` WCAG 2.2 AA, gravando capturas e `qa-report.json` em `target/archive-qa/evidence/`.
