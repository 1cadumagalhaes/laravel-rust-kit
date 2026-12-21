// Microficção autoral (pt-BR) — "Insônia FM", São Paulo, 1998.
// Três transmissões piratas distintas + encarte fictício do álbum em fita K7.

export const TUNER_MIN = 88.0;
export const TUNER_MAX = 108.0;
export const INITIAL_FREQ = 91.2; // Começa na estática, convidando a girar a roda!

export const STATIONS = [
  {
    id: 'ultima-linha',
    freq: 88.7,
    code: 'A1',
    duration: '04:12',
    shortTitle: 'Última Linha (175T)',
    title: 'Linha 175T · Última Viagem',
    location: 'Terminal Bandeira → Vila Brasilândia · 00h42',
    summary: 'O cobrador da última linha conta notas úmidas de um real enquanto o rádio do painel vaza a pirata.',
    beats: [
      '00h42. Terminal Bandeira. O para-brisa bate no mesmo compasso cansado desde a Sé.',
      'Seu Valdir alisa três notas verdes de um real dentro da gaveta de lata e deixa o troco em moedas.',
      'O ônibus inteiro cheira a capa de chuva molhada, óleo diesel quente e pó de café requentado.',
      'Lá no fundo, um rapaz dorme abraçado a uma caixa branca de padaria amarrada com barbante azul.',
      'Na cabine, o radinho de pilha chia até achar a 88,7 — e o motorista aumenta só um fio na subida da Paulista.',
      '“Se alguém aí atrás ainda estiver acordado”, diz uma voz baixa no chiado, “esse ponto não fecha nunca.”'
    ]
  },
  {
    id: 'orelhao-praca',
    freq: 94.3,
    code: 'A2',
    duration: '03:54',
    shortTitle: 'Orelhão do Ponto Final',
    title: 'Orelhão da Praça · Ponto Final',
    location: 'Santana · 02h18',
    summary: 'Um orelhão azul da Telesp toca sozinho no ponto final vazio sob a luz alaranjada de sódio.',
    beats: [
      '02h18. Ponto final em Santana. Nenhum ônibus no pátio, só o vapor amarelo do poste em cima da poça.',
      'O orelhão azul da Telesp começa a tocar sozinho, trêmulo, como se a chuva estivesse batendo no gancho.',
      'A estudante do noturno tira do bolso um cartão de vinte créditos já furado e encara o fio enrolado.',
      'Na terceira chamada ela atende. Do outro lado não tem música: só água correndo no ralo e alguém respirando.',
      '“O 411 ainda desce pro Anhangabaú hoje?” pergunta a voz, muito perto, como se falasse do outro lado da rua.',
      'Quando ela olha em volta, a praça continua vazia — mas o rádio do bar fechado mudou sozinho pra 94,3.'
    ]
  },
  {
    id: 'cancao-inexistente',
    freq: 101.9,
    code: 'A3',
    duration: '05:08',
    shortTitle: 'Canção Inexistente',
    title: 'A Canção que Ainda Não Existe',
    location: 'Consolação · 9º andar · 03h41',
    summary: 'Uma DJ pirata recebe uma ligação pedindo uma música que ninguém gravou ainda.',
    beats: [
      '03h41. Nono andar da Consolação. Antena de cabide presa na grade da cozinha com fita crepe bege.',
      'Cíntia baixa o volume da fita C-60 quando a luz vermelha do telefone emprestado começa a piscar.',
      'Um homem pede uma faixa que ela jura nunca ter ouvido na Galeria do Rock nem nas caixas de sebo.',
      '“Ela começa com chuva no ônibus e um acorde meio torto de piano”, ele murmura. “Você toca daqui a pouco.”',
      'Ele assobia quatro compassos lentos. O som vaza na linha com o cheiro de São Paulo acordando em outro ano.',
      'Antes de desligar, Cíntia aperta REC na fita com etiqueta torta. Não rebobina. Deixa girar até o lado acabar.'
    ]
  }
];

export const SIDE_B_TRACKS = [
  { code: 'B1', title: 'Chuva no Viaduto do Chá', duration: '03:27', note: 'Gravação de janela aberta' },
  { code: 'B2', title: 'Estática das 03h15', duration: '04:05', note: 'Oscilador AM e gerador' },
  { code: 'B3', title: 'Sinal Perdido (Cauda)', duration: '02:49', note: 'Fita magnética gasta' }
];

export const EDITIONS = [
  {
    id: 'cassette',
    label: 'Fita K7 + Encarte Digital',
    price: 28,
    priceText: 'R$ 28,00',
    desc: 'Caixa acrílica cereja, fita C-60 dublada e encarte ilustrado (item fictício).'
  },
  {
    id: 'flac',
    label: 'Download FLAC Local',
    price: 16,
    priceText: 'R$ 16,00',
    desc: 'Áudio sem perdas + microficção em PDF para ouvir offline (item fictício).'
  }
];
