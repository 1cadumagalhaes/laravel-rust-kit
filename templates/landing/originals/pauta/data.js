/**
 * Dados fictícios determinísticos para a demonstração local do PAUTA.
 * Um único show contínuo atravessa toda a página: Quarteto Mareia · Casa do Largo.
 * Todos os números da interface são derivados diretamente destes registros (zero mock truncado).
 */

export const SHOW = Object.freeze({
  id: 'QM-2026-1018',
  artist: 'Quarteto Mareia',
  subtitle: 'Noite de Jazz Instrumental',
  venue: 'Casa do Largo · Pinheiros, SP',
  dateShort: 'Sáb · 18 Out',
  dateFull: 'Sábado, 18 de outubro · 21h00',
  doors: 'Portas 20h00',
  gate: 'Portaria Principal',
  capacity: 60,
  freeLimit: 50,
  paidEventPrice: 49,
  featuredCode: 'PT-014',
});

export const LOTS = Object.freeze([
  { id: 'pista', label: 'Lote 1 — Pista', short: 'Pista', price: 40, allocation: 32 },
  { id: 'mesas', label: 'Lote 2 — Mesas', short: 'Mesas', price: 65, allocation: 18 },
  { id: 'cortesia', label: 'Lista — Cortesia', short: 'Cortesia', price: 0, allocation: 10 },
]);

/**
 * 46 convidados únicos em memória:
 *   - 24 Lote 1 — Pista (R$ 40) = R$ 960
 *   - 14 Lote 2 — Mesas (R$ 65) = R$ 910
 *   -  8 Lista — Cortesia (R$ 0) = R$ 0
 *   Total emitido inicial = 46/60 lugares (46/50 no plano grátis)
 *   Receita estimada demo = R$ 1.870,00
 *   Já entraram = 22 | Aguardando = 24
 *   Destaque físico no hero: PT-014 · Marina Nogueira (Pendente — pronta para o 1º check-in!)
 *   Exemplo já validado:    PT-007 · Heitor Vasconcelos (Na casa às 21:08 — testa duplicidade!)
 */
const RAW_GUESTS = [
  // Lote 1 — Pista (24)
  ['PT-001', 'Aline Ferreira', 'pista', 'Plateia · Fila A · 01', '20:42'],
  ['PT-002', 'Bruno Cavalcante', 'pista', 'Plateia · Fila A · 02', '20:45'],
  ['PT-003', 'Camila Duarte', 'pista', 'Plateia · Fila A · 03', null],
  ['PT-004', 'Diego Tavares', 'pista', 'Plateia · Fila A · 04', '20:51'],
  ['PT-005', 'Eduarda Mendes', 'pista', 'Plateia · Fila A · 05', null],
  ['PT-006', 'Felipe Azevedo', 'pista', 'Plateia · Fila A · 06', '20:56'],
  ['PT-007', 'Heitor Vasconcelos', 'pista', 'Plateia · Fila A · 07', '21:08'],
  ['PT-008', 'Isabela Rocha', 'pista', 'Plateia · Fila A · 08', null],
  ['PT-009', 'João Pedro Lima', 'pista', 'Plateia · Fila B · 09', '21:02'],
  ['PT-010', 'Karina Souza', 'pista', 'Plateia · Fila B · 10', null],
  ['PT-011', 'Lucas Barreto', 'pista', 'Plateia · Fila B · 11', '21:05'],
  ['PT-012', 'Lívia Cardoso', 'pista', 'Plateia · Fila B · 12', null],
  ['PT-013', 'Mateus Ribeiro', 'pista', 'Plateia · Fila B · 13', '21:11'],
  ['PT-014', 'Marina Nogueira', 'pista', 'Plateia · Fila B · 14', null],
  ['PT-015', 'Natália Peixoto', 'pista', 'Plateia · Fila B · 15', null],
  ['PT-016', 'Otávio Correia', 'pista', 'Plateia · Fila B · 16', '21:14'],
  ['PT-017', 'Paula Moreira', 'pista', 'Plateia · Fila C · 17', null],
  ['PT-018', 'Rafael Batista', 'pista', 'Plateia · Fila C · 18', '21:16'],
  ['PT-019', 'Sabrina Teixeira', 'pista', 'Plateia · Fila C · 19', null],
  ['PT-020', 'Thiago Nóbrega', 'pista', 'Plateia · Fila C · 20', '21:18'],
  ['PT-021', 'Vânia Martins', 'pista', 'Plateia · Fila C · 21', null],
  ['PT-022', 'Wesley Almeida', 'pista', 'Plateia · Fila C · 22', null],
  ['PT-023', 'Yasmin Oliveira', 'pista', 'Plateia · Fila C · 23', '21:20'],
  ['PT-024', 'Artur Pinto', 'pista', 'Plateia · Fila C · 24', null],

  // Lote 2 — Mesas (14)
  ['PT-025', 'Beatriz Sampaio', 'mesas', 'Salão · Mesa 01 · A', '20:38'],
  ['PT-026', 'Carlos Eduardo Prado', 'mesas', 'Salão · Mesa 01 · B', '20:38'],
  ['PT-027', 'Daniela Guedes', 'mesas', 'Salão · Mesa 02 · A', null],
  ['PT-028', 'Erick Fonseca', 'mesas', 'Salão · Mesa 02 · B', null],
  ['PT-029', 'Fernanda Araújo', 'mesas', 'Salão · Mesa 03 · A', '20:49'],
  ['PT-030', 'Gustavo Henrique Dias', 'mesas', 'Salão · Mesa 03 · B', '20:49'],
  ['PT-031', 'Helena Farias', 'mesas', 'Salão · Mesa 04 · A', null],
  ['PT-032', 'Igor Monteiro', 'mesas', 'Salão · Mesa 04 · B', '21:04'],
  ['PT-033', 'Julia Macedo', 'mesas', 'Salão · Mesa 05 · A', null],
  ['PT-034', 'Leandro Vieira', 'mesas', 'Salão · Mesa 05 · B', null],
  ['PT-035', 'Marcela Campos', 'mesas', 'Salão · Mesa 06 · A', '21:12'],
  ['PT-036', 'Nelson Santana', 'mesas', 'Salão · Mesa 06 · B', null],
  ['PT-037', 'Priscila Coelho', 'mesas', 'Salão · Mesa 07 · A', null],
  ['PT-038', 'Renato Guimarães', 'mesas', 'Salão · Mesa 07 · B', '21:19'],

  // Lista — Cortesia (8)
  ['PT-039', 'Sônia Queiroz', 'cortesia', 'Imprensa · Balcão 01', '20:33'],
  ['PT-040', 'Tadeu Rezende', 'cortesia', 'Convidado banda · 02', null],
  ['PT-041', 'Úrsula Machado', 'cortesia', 'Produção local · 03', '20:25'],
  ['PT-042', 'Vinícius Cunha', 'cortesia', 'Convidado banda · 04', null],
  ['PT-043', 'Alice Braga Melo', 'cortesia', 'Curadoria · Balcão 05', null],
  ['PT-044', 'Caio Neves', 'cortesia', 'Foto/registro · 06', '20:54'],
  ['PT-045', 'Clara Siqueira', 'cortesia', 'Convidado casa · 07', null],
  ['PT-046', 'Davi Lopes', 'cortesia', 'Apoio técnico · 08', null],
];

const LOT_MAP = Object.fromEntries(LOTS.map((l) => [l.id, l]));

export const SYNTHETIC_EXTRA_NAMES = Object.freeze([
  'Elisa Moura',
  'Fábio Bastos',
  'Giovana Reis',
  'Hugo Lacerda',
  'Inês Vasques',
  'Jonas Peres',
  'Laura Pimentel',
  'Murilo Amaral',
  'Nádia Braga',
  'Pedro Ivo Ramos',
  'Raquel Diniz',
  'Samuel Toledo',
  'Tânia Freire',
  'Vitor Borges',
]);

export function createInitialGuests() {
  return RAW_GUESTS.map(([code, name, lotId, seat, checkedInAt]) => ({
    code,
    name,
    lotId,
    lotLabel: LOT_MAP[lotId].short,
    price: LOT_MAP[lotId].price,
    seat,
    checkedInAt,
    gate: checkedInAt ? SHOW.gate : null,
    duplicateAttempts: 0,
    isNewSale: false,
  }));
}

export function createInitialDoorLog() {
  return [
    {
      id: 'log-init-3',
      kind: 'ok',
      code: 'PT-023',
      name: 'Yasmin Oliveira',
      time: '21:20',
      detail: 'Entrada confirmada · Plateia · Fila C · 23',
    },
    {
      id: 'log-init-2',
      kind: 'ok',
      code: 'PT-038',
      name: 'Renato Guimarães',
      time: '21:19',
      detail: 'Entrada confirmada · Salão · Mesa 07 · B',
    },
    {
      id: 'log-init-1',
      kind: 'ok',
      code: 'PT-007',
      name: 'Heitor Vasconcelos',
      time: '21:08',
      detail: 'Entrada confirmada · Plateia · Fila A · 07',
    },
  ];
}
