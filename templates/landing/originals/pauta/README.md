# PAUTA — gestão de eventos independentes (landing original)

Landing page standalone em pt-BR para o **PAUTA**, um SaaS fictício de bilheteria, lista e portaria para produtoras de eventos independentes. Estética de pôster de festival de jazz brasileiro: papel amarelo-manteiga texturizado, tipografia condensada preta enorme, tinta azul bic, fitas adesivas e tira contínua picotada conduzindo um único show de demonstração (**Quarteto Mareia · Casa do Largo**).

## Executar localmente

```bash
python3 -m http.server 0 --bind 127.0.0.1 --directory templates/landing/originals/pauta
```

Abra a URL `http://127.0.0.1:<porta>/` exibida pelo servidor.

## CSP, privacidade e modo demonstração

- **Zero rede externa e zero CDN**: `<meta http-equiv="Content-Security-Policy">` declara `default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none';`.
- **Sem JS ou CSS inline**: lógica e dados residem em módulos ES externos (`data.js`, `app.js`) e folha `styles.css`.
- **Demonstração em memória**: todos os 46 convidados iniciais, vendas simuladas, check-ins, detecção de duplicidade e o canhoto destacável de criação de evento operam **exclusivamente na memória do navegador** — sem envio de dados, sem cobrança, sem pedidos reais e sem `localStorage`.

## Fluxo interativo

1. **Primeiro viewport (pôster + app vivo + ingresso físico)**: H1, rótulo explícito, preço (`R$ 0 até 50 convidados, depois R$ 49 por evento`), CTAs (`Criar evento grátis` / `Ver demo`), console vivo de bilheteria sincronizado e ingresso físico do assento `PT-014` (Marina Nogueira) com gravura de saxofonista.
2. **Ato 1 — Venda (`#venda`)**: resumo de lotes (`Lote 1 — Pista`, `Lote 2 — Mesas`, `Lista — Cortesia`), cálculo real de taxa Pauta (`R$ 0` até 50, `R$ 49` a partir de 51) e simulação de nova venda em memória que emite ingresso e atualiza todas as telas.
3. **Ato 2 — Lista (`#lista`)**: borderô pesquisável e filtrável (`Todos`, `Aguardando`, `Na casa`, `Cortesias`) com check-in direto na linha e alternância entre visualização resumida e lista completa (46+ registros sem truncamento).
4. **Ato 3 — Entrada (`#entrada`)**: validação de ingresso por código ou nome (`PT-014` confirma entrada e carimba o ingresso físico do hero; segundo check-in em `PT-014` ou `PT-007` acusa duplicidade sem somar na lotação; código inválido orienta a correção) + botão `Resetar demo`.
5. **Canhoto destacável (`#criar`)**: oferta honesta (`R$ 0 até 50 convidados · R$ 49 por evento`) e criação simulada de evento que destaca o canhoto e exibe recibo fictício local.

## Acessibilidade e movimento reduzido

- Navegação completa por teclado com link de pulo (`Pular para o conteúdo`) e `:focus-visible` de alto contraste.
- Estados sempre comunicados por cor + texto + ícone (`✓`, `!`, `×`), labels explícitos em todos os campos e anúncios via `role="status"` / `role="alert"`.
- `@media (prefers-reduced-motion: reduce)` desativa transições, carimbos animados e deslocamento do canhoto destacável.

## Recursos e licenças

Veja [LICENSES.md](LICENSES.md).

## Regenerar recursos e verificar QA

```bash
python3 target/pauta-qa/generate_fonts.py
python3 target/pauta-qa/generate_assets.py
python3 target/pauta-qa/generate_og.py
node target/pauta-qa/verify.mjs
```
