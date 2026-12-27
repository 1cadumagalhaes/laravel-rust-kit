# Insônia FM — São Paulo, 1998

Protótipo standalone em `pt-BR` de um álbum interativo de ficção sonora apresentado como um boombox portátil em plástico translúcido vermelho-cereja apoiado sobre um banco de ônibus azul petróleo estampado, diante de uma janela chuvosa à noite com reflexos de semáforo e luz de sódio.

A página é o próprio aparelho: uma única cena sem rolagem obrigatória, sem cabeçalho e sem hero.

## Executar localmente

```bash
python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/radio
```

Abra o endereço `http://127.0.0.1:<porta>/` exibido pelo servidor.

## Privacidade, CSP e simulações

- **Zero rede externa e zero CDN**: `Content-Security-Policy` declara `connect-src 'none'`, `script-src 'self'`, `style-src 'self'`, `font-src 'self'`.
- **Sem JS ou CSS inline**: toda lógica reside em módulos ES (`app.js`, `audio.js`, `stories.js`, `layout.js`).
- **Sem autoplay**: o `AudioContext` (Web Audio procedural 100% local) só é criado/retomado após o clique no botão **Ligar**.
- **Aquisição fictícia explícita**: o bilhete `PASSAGEM · ENCARTE` preso sob o aparelho abre o encarte em fita K7 (`<dialog>`) e permite simular uma aquisição que gera recibo local apenas em memória (sem cobrança, sem envio de dados, sem `localStorage`).

## Controles e estações

- **Ligar / Desligar**: botão físico no painel (`LIGAR` / `DESL.`).
- **Sintonia (88,0 a 108,0 MHz)**: arraste a roda serrilhada lateral com mouse ou toque, use a rodinha do mouse ou as setas (`ArrowUp`/`ArrowDown`/`ArrowLeft`/`ArrowRight`, `PageUp`/`PageDown`, `Home`/`End`).
- **Volume**: controle rotativo (`VOL`) apoiado em `<input type="range">` nativo.
- **Três estações piratas** (com estática FM e zumbido de 60 Hz nos intervalos):
  - **88,7 MHz — Linha 175T · Última Viagem** (cobrador da última linha)
  - **94,3 MHz — Orelhão da Praça · Ponto Final** (orelhão tocando no ponto final)
  - **101,9 MHz — A Canção que Ainda Não Existe** (alguém pedindo uma música que ainda não existe)
- **Mobile**: composição vertical dedicada em close (`assets/scene-mobile.webp`, 900×1600), ativada em `@media (max-aspect-ratio: 1/1)`, com legendas no topo da janela para manter o bilhete inferior livre.
- **Movimento reduzido**: `@media (prefers-reduced-motion: reduce)` desliga granulação animada, vibração do cone do alto-falante e rotação das bobinas.

## Recursos locais e licenças

- **Cenas 3D autorais**: geradas localmente via raytracer Rust (`target/radio-qa/render_radio.rs`) e pós-processadas localmente (`target/radio-qa/postprocess.py`) com halation e granulação 35mm em `assets/scene-desktop.webp`, `assets/scene-mobile.webp`, `assets/jcard-cover.webp`, `assets/grain.png` e `assets/favicon.svg`.
- **Fontes locais (subset pt-BR em `fonts/`)**:
  - `NotoSans-ExtraCondensedBlack.ttf`, `NotoSans-CondensedBold.ttf`, `NotoSans-Regular.ttf`, `NotoSans-Medium.ttf`, `NotoSans-Bold.ttf` — Apache License 2.0 (`fonts/LICENSE-Noto-Apache2.txt`).
  - `LiberationMono-Regular.ttf`, `LiberationMono-Bold.ttf` — SIL Open Font License 1.1 (`fonts/LICENSE-Liberation-OFL.txt`).

## Reexecutar geração e QA

```bash
# Regenerar cenas 3D e layout.js
rustc -O target/radio-qa/render_radio.rs -o target/radio-qa/render_radio
./target/radio-qa/render_radio
python3 target/radio-qa/postprocess.py

# Rodar verificação Playwright + axe-core (375×812, 375×667, 1280×720, 1280×800)
node target/radio-qa/verify.mjs
```
