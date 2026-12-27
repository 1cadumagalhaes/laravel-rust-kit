# Recorte — Mesa de montagem

Protótipo editorial standalone em pt-BR para o pack demonstrativo de skills **Recorte** (`Hierarquia`, `Contraste` e `Espaço`).

## Como executar localmente

```bash
python3 -m http.server 0 --directory templates/landing/originals/desk
```

Abra a URL exibida no terminal. Não há etapa de build, CDN, fonte externa, checkout ou chamadas de rede.

## Estrutura

- `index.html` — marcação semântica em pt-BR com landmarks, comparador acessível, régua de 3 cenas (`role="tablist"`), nota sincronizada, trecho copiável de `SKILL.md` e oferta única demonstrativa.
- `styles.css` — paleta em grafite quente (`#201F1D`), acento lima (`#D9FF53`) e texto `#FCFAF2`; layout fluido (`cqi` dentro do canvas para manter o registro em 375 px e 1280 px) e suporte a `prefers-reduced-motion`.
- `app.js` — divisor antes/depois por mouse, toque e teclado (`ArrowLeft`/`ArrowRight`, `Shift+Arrow`, `Home`/`End`), alternância das 3 cenas, cópia com fallback e simulação local (`--dry-run`) sem gravar arquivos nem acessar a rede.
- `assets/safra-oranges.webp` — arte raster editorial autoral (1600×900) gerada localmente para o anúncio fictício **Safra**.
- `assets/fonts/` — subsets locais em `.woff2` (licença SIL OFL 1.1: Inter, JetBrains Mono e Noto Serif Display).

## Observações

- Produto inteiramente demonstrativo: a instalação simulada e a aquisição do pack apenas exibem o comportamento esperado no navegador, sem cobrança nem envio de dados.
- Nenhuma dependência com `templates/landing`.
