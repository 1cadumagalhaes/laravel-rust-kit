# Farol — Cartografia Noturna (`atlas`)

Protótipo standalone de landing page em **pt-BR** para o starter kit Laravel Rust, seguindo a direção visual **Cartografia noturna**: fundo oceano índigo profundo `#07182A`, traços hidrográficos ciano pálido e rotas/CTAs em âmbar `#FFB74B`.

## Estrutura

- `index.html` — HTML5 semântico standalone, sem JavaScript inline e sem dependências de CDN.
- `styles/atlas.css` — tokens semânticos, tipografia humanista/mono local, layout full-bleed desktop, mapa panorâmico mobile, estados acessíveis e suporte a `prefers-reduced-motion`.
- `scripts/atlas.js` — sincronia entre hotspots do mapa (Acesso, Equipes, Cobrança), faixa de diário de bordo, abas das interfaces demonstrativas e oferta pague quanto quiser (`R$ 0` explícito, sem checkout real).
- `assets/atlas-chart.webp` — carta náutica noturna desktop (`2560×1440`) de arquipélago vulcânico de 3 ilhas com batimetria, rochedos, hachuras topográficas e sondagens.
- `assets/atlas-chart-mobile.webp` — recorte panorâmico (`1200×750`) focado nas três ilhas para a primeira tela em mobile.
- `assets/farol-mark.svg` e `assets/favicon.svg` — marca **Farol** com feixe de luz gravado.

## Servir localmente

```bash
python3 -m http.server 0 --directory templates/landing/originals/atlas
```

## Status demonstrativo

Esta página é um protótipo estático sem backend, sem checkout real, sem rede de pagamentos e sem chamadas externas. Os dados de login, membros, planos e seleção de valor operam apenas em memória para demonstração.
