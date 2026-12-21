# Prova de impressão — Protótipo editorial standalone

Landing page demonstrativa em `pt-BR` para o livro digital fictício **«O que acontece depois do clique?»** (*Edições de Código*). Sem build, sem CDN, sem inline JS e sem integração de pagamento.

## Estrutura

- `index.html` — marcação semântica, hero editorial, spread navegável com 3 páginas reais de amostra (págs. 18, 19 e 20), notas marginais interativas, diagramas vetoriais atravessando a dobra, índice ilustrativo, card de aquisição demonstrativo, colofão e `<dialog>` de simulação local.
- `styles.css` — paleta marfim `#F5F0E5`, tinta ultramar `#192E99`, vermelhão `#E54B29` (e `#B93216` para texto pequeno com contraste WCAG AA), fontes locais WOFF2, layout responsivo (`375 px` a `1440+ px`) e suporte a `prefers-reduced-motion`.
- `app.js` — navegação acessível entre as páginas 18–20 (`tablist` + setas do teclado + botões Anterior/Próxima), destaque cruzado entre notas marginais e nós dos diagramas, revelação sutil do spread ao rolar e validação local da reserva fictícia.
- `assets/livro-capa.{webp,png}` — natureza-morta autoral 3D do livro em capa dura ultramar (lombada tipográfica, corte de páginas creme, baixo-relevo, retícula de escadaria impossível, fita vermelhão, folha quadriculada e sombra de contato).
- `assets/mark.svg` — marca de impressor (3 folhas deslocadas).
- `assets/fonts/` — subconjuntos locais WOFF2 (SIL OFL 1.1) de Noto Serif Display, Noto Serif, Inter e JetBrains Mono.

## Como executar localmente

```bash
python3 -m http.server 0 --directory templates/landing/originals/press
```

Abra a URL local exibida no terminal. Todos os recursos são relativos e locais.

## Escopo demonstrativo

O preço (`R$ 49`) e o diálogo **Comprar edição digital** são puramente ilustrativos: nenhuma cobrança é processada e nenhum dado sai do navegador.
