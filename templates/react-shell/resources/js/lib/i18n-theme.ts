import { useCallback, useMemo } from 'react';
import { useShell } from '@/hooks/useShell';
import type { LocaleDto } from '@/types/generated';

/**
 * Self-contained English catalog for the Theme Studio (style packs, live
 * preview and per-axis controls).
 *
 * Kept separate from `lib/i18n.ts` so Theme Studio copy evolves independently.
 */
export const themeEnMessages: Readonly<Record<string, string>> = {
  'themeStudio.packs.title': 'Style packs',
  'themeStudio.packs.description':
    'One click applies a curated palette, shape and typography combination. Every axis stays adjustable below.',
  'themeStudio.packs.activeBadge': 'Active',
  'themeStudio.packs.customBadge': 'Custom',
  'themeStudio.packs.reset': 'Reset to default',

  'themeStudio.pack.default.name': 'Slate Indigo',
  'themeStudio.pack.default.desc':
    'Balanced neutral surfaces with indigo accents. The safest starting point for most products.',
  'themeStudio.pack.default.trait1': 'Neutral slate surfaces',
  'themeStudio.pack.default.trait2': 'Familiar indigo call to action',

  'themeStudio.pack.precision.name': 'Obsidian Precision',
  'themeStudio.pack.precision.desc':
    'Monochrome, tight and data-dense. Built for operators who read numbers all day.',
  'themeStudio.pack.precision.trait1': 'Monospace headings and labels',
  'themeStudio.pack.precision.trait2': 'Crisp borders, no elevation',

  'themeStudio.pack.editorial.name': 'Editorial Monograph',
  'themeStudio.pack.editorial.desc':
    'Serif headlines, square corners and generous whitespace for long-form reading.',
  'themeStudio.pack.editorial.trait1': 'Instrument Serif headings',
  'themeStudio.pack.editorial.trait2': 'Sharp corners, airy spacing',

  'themeStudio.pack.forest.name': 'Executive Emerald',
  'themeStudio.pack.forest.desc':
    'Deep emerald with an inked sidebar and lifted cards. Reads as calm authority.',
  'themeStudio.pack.forest.trait1': 'Inverted executive sidebar',
  'themeStudio.pack.forest.trait2': 'Elevated cards in deep green',

  'themeStudio.pack.brutal.name': 'Neo-Brutal Studio',
  'themeStudio.pack.brutal.desc':
    'Hard shadows, heavy borders and monospace type. Loud on purpose, still readable.',
  'themeStudio.pack.brutal.trait1': 'Offset solid shadows',
  'themeStudio.pack.brutal.trait2': 'Thick two-pixel borders',

  'themeStudio.pack.soft.name': 'Soft Airy',
  'themeStudio.pack.soft.desc':
    'Rounded pill shapes, soft elevation and wide spacing for a friendly, premium feel.',
  'themeStudio.pack.soft.trait1': 'Pill radii everywhere',
  'themeStudio.pack.soft.trait2': 'Spacious, soft elevation',

  'themeStudio.preview.title': 'Live preview',
  'themeStudio.preview.description':
    'Preview how the current combination reads on a real dashboard surface.',
  'themeStudio.preview.workspace': 'Workspace',
  'themeStudio.preview.navDashboard': 'Dashboard',
  'themeStudio.preview.navAnalytics': 'Analytics',
  'themeStudio.preview.navSettings': 'Settings',
  'themeStudio.preview.kpiLabel': 'Monthly revenue',
  'themeStudio.preview.kpiValue': 'R$ 48,920',
  'themeStudio.preview.kpiDelta': '+12.4% vs last month',
  'themeStudio.preview.statusActive': 'Active',
  'themeStudio.preview.primaryAction': 'Primary action',
  'themeStudio.preview.secondaryAction': 'Secondary',
  'themeStudio.preview.inputLabel': 'Workspace name',
  'themeStudio.preview.inputPlaceholder': 'e.g. Acme Studio',
  'themeStudio.preview.activeSummary': '{pack} · {mode} mode',

  'themeStudio.controls.title': 'Fine tune',
  'themeStudio.controls.description':
    'Every axis applies instantly and is stored in this browser.',
  'themeStudio.controls.paletteLabel': 'Palette',
  'themeStudio.controls.radiusLabel': 'Radius',
  'themeStudio.controls.shadowLabel': 'Shadow',
  'themeStudio.controls.borderLabel': 'Border',
  'themeStudio.controls.fontLabel': 'Typeface',
  'themeStudio.controls.densityLabel': 'Density',
  'themeStudio.controls.sidebarLabel': 'Sidebar',
  'themeStudio.controls.iconStrokeLabel': 'Icon weight',

  'themeStudio.radius.sharp': 'Sharp',
  'themeStudio.radius.sharp.desc': 'Square corners, zero radius.',
  'themeStudio.radius.compact': 'Compact',
  'themeStudio.radius.compact.desc': 'Tighter corners for dense tables.',
  'themeStudio.radius.default': 'Default',
  'themeStudio.radius.default.desc': 'The standard ten-pixel rounding.',
  'themeStudio.radius.soft': 'Soft',
  'themeStudio.radius.soft.desc': 'Gently rounded for a calmer feel.',
  'themeStudio.radius.pill': 'Pill',
  'themeStudio.radius.pill.desc': 'Fully rounded, friendly surfaces.',

  'themeStudio.shadow.flat': 'Flat',
  'themeStudio.shadow.flat.desc': 'No card shadow; borders carry the structure.',
  'themeStudio.shadow.subtle': 'Subtle',
  'themeStudio.shadow.subtle.desc': 'A light shadow that lifts cards just enough.',
  'themeStudio.shadow.elevated': 'Elevated',
  'themeStudio.shadow.elevated.desc': 'Deep shadow for cards that float above the page.',
  'themeStudio.shadow.brutal': 'Brutal',
  'themeStudio.shadow.brutal.desc': 'Hard offset shadow with no blur.',

  'themeStudio.border.subtle': 'Subtle',
  'themeStudio.border.subtle.desc': 'Default one-pixel border at palette contrast.',
  'themeStudio.border.crisp': 'Crisp',
  'themeStudio.border.crisp.desc':
    'Higher-contrast one-pixel border that reaches at least three-to-one contrast.',
  'themeStudio.border.strong': 'Strong',
  'themeStudio.border.strong.desc': 'Two-pixel high-contrast border on cards and inputs.',

  'themeStudio.font.instrument': 'Instrument',
  'themeStudio.font.instrument.desc': 'Instrument Sans across the whole interface.',
  'themeStudio.font.editorial': 'Editorial',
  'themeStudio.font.editorial.desc': 'Instrument Serif headings with a sans-serif body.',
  'themeStudio.font.system': 'System',
  'themeStudio.font.system.desc': 'Native system UI font, nothing to download.',
  'themeStudio.font.mono': 'Mono',
  'themeStudio.font.mono.desc': 'Monospace headings and form controls.',

  'themeStudio.density.compact': 'Compact',
  'themeStudio.density.compact.desc': 'Less padding, more content per screen.',
  'themeStudio.density.comfortable': 'Comfortable',
  'themeStudio.density.comfortable.desc': 'The default balance of padding and content.',
  'themeStudio.density.spacious': 'Spacious',
  'themeStudio.density.spacious.desc': 'Extra breathing room around every block.',

  'themeStudio.sidebar.tinted': 'Tinted',
  'themeStudio.sidebar.tinted.desc': 'Sidebar tinted by the current palette.',
  'themeStudio.sidebar.canvas': 'Canvas',
  'themeStudio.sidebar.canvas.desc': 'Sidebar blends into the page background.',
  'themeStudio.sidebar.inverted': 'Inverted',
  'themeStudio.sidebar.inverted.desc': 'Always-dark, high-contrast sidebar.',

  'themeStudio.iconStroke.thin': 'Thin',
  'themeStudio.iconStroke.thin.desc': 'Light 1.5px icon strokes.',
  'themeStudio.iconStroke.regular': 'Regular',
  'themeStudio.iconStroke.regular.desc': 'The default 1.75px icon strokes.',
  'themeStudio.iconStroke.bold': 'Bold',
  'themeStudio.iconStroke.bold.desc': 'Heavier 2.15px icon strokes for emphasis.',

  'themeStudio.saveThemeButton': 'Save theme',
};

/**
 * Self-contained Brazilian Portuguese catalog for the Theme Studio.
 */
export const themePtBrMessages: Readonly<Record<string, string>> = {
  'themeStudio.packs.title': 'Estilos prontos',
  'themeStudio.packs.description':
    'Um clique aplica uma combinação curada de paleta, forma e tipografia. Todos os eixos continuam ajustáveis abaixo.',
  'themeStudio.packs.activeBadge': 'Ativo',
  'themeStudio.packs.customBadge': 'Personalizado',
  'themeStudio.packs.reset': 'Restaurar padrão',

  'themeStudio.pack.default.name': 'Slate Indigo',
  'themeStudio.pack.default.desc':
    'Superfícies neutras equilibradas com destaque em índigo. O ponto de partida mais seguro para a maioria dos produtos.',
  'themeStudio.pack.default.trait1': 'Superfícies em ardósia neutra',
  'themeStudio.pack.default.trait2': 'Destaque índigo já familiar',

  'themeStudio.pack.precision.name': 'Obsidian Precision',
  'themeStudio.pack.precision.desc':
    'Monocromático, compacto e denso em dados. Feito para quem lê números o dia inteiro.',
  'themeStudio.pack.precision.trait1': 'Títulos e rótulos monoespaçados',
  'themeStudio.pack.precision.trait2': 'Bordas nítidas, sem elevação',

  'themeStudio.pack.editorial.name': 'Editorial Monograph',
  'themeStudio.pack.editorial.desc':
    'Títulos em serifa, cantos retos e muito espaço em branco para leitura longa.',
  'themeStudio.pack.editorial.trait1': 'Títulos em Instrument Serif',
  'themeStudio.pack.editorial.trait2': 'Cantos retos e espaçamento amplo',

  'themeStudio.pack.forest.name': 'Executive Emerald',
  'themeStudio.pack.forest.desc':
    'Verde-esmeralda profundo, barra lateral escura e cartões elevados. Passa autoridade serena.',
  'themeStudio.pack.forest.trait1': 'Barra lateral executiva escura',
  'themeStudio.pack.forest.trait2': 'Cartões elevados em verde profundo',

  'themeStudio.pack.brutal.name': 'Neo-Brutal Studio',
  'themeStudio.pack.brutal.desc':
    'Sombras sólidas, bordas grossas e tipografia monoespaçada. Chamativo de propósito, ainda legível.',
  'themeStudio.pack.brutal.trait1': 'Sombras sólidas deslocadas',
  'themeStudio.pack.brutal.trait2': 'Bordas de dois pixels',

  'themeStudio.pack.soft.name': 'Soft Airy',
  'themeStudio.pack.soft.desc':
    'Cantos arredondados, elevação suave e espaçamento generoso para uma sensação amigável e premium.',
  'themeStudio.pack.soft.trait1': 'Cantos em pílula por toda parte',
  'themeStudio.pack.soft.trait2': 'Elevação suave e espaçosa',

  'themeStudio.preview.title': 'Pré-visualização',
  'themeStudio.preview.description':
    'Veja como a combinação atual fica em uma superfície real de painel.',
  'themeStudio.preview.workspace': 'Área de trabalho',
  'themeStudio.preview.navDashboard': 'Painel',
  'themeStudio.preview.navAnalytics': 'Análises',
  'themeStudio.preview.navSettings': 'Configurações',
  'themeStudio.preview.kpiLabel': 'Receita mensal',
  'themeStudio.preview.kpiValue': 'R$ 48.920',
  'themeStudio.preview.kpiDelta': '+12,4% vs. mês anterior',
  'themeStudio.preview.statusActive': 'Ativo',
  'themeStudio.preview.primaryAction': 'Ação principal',
  'themeStudio.preview.secondaryAction': 'Secundária',
  'themeStudio.preview.inputLabel': 'Nome da área de trabalho',
  'themeStudio.preview.inputPlaceholder': 'ex.: Acme Studio',
  'themeStudio.preview.activeSummary': '{pack} · modo {mode}',

  'themeStudio.controls.title': 'Ajuste fino',
  'themeStudio.controls.description':
    'Cada eixo é aplicado na hora e fica salvo neste navegador.',
  'themeStudio.controls.paletteLabel': 'Paleta',
  'themeStudio.controls.radiusLabel': 'Arredondamento',
  'themeStudio.controls.shadowLabel': 'Sombra',
  'themeStudio.controls.borderLabel': 'Borda',
  'themeStudio.controls.fontLabel': 'Tipografia',
  'themeStudio.controls.densityLabel': 'Densidade',
  'themeStudio.controls.sidebarLabel': 'Barra lateral',
  'themeStudio.controls.iconStrokeLabel': 'Peso dos ícones',

  'themeStudio.radius.sharp': 'Reto',
  'themeStudio.radius.sharp.desc': 'Cantos quadrados, sem arredondamento.',
  'themeStudio.radius.compact': 'Compacto',
  'themeStudio.radius.compact.desc': 'Cantos mais fechados para tabelas densas.',
  'themeStudio.radius.default': 'Padrão',
  'themeStudio.radius.default.desc': 'O arredondamento padrão de dez pixels.',
  'themeStudio.radius.soft': 'Suave',
  'themeStudio.radius.soft.desc': 'Arredondamento leve, com sensação mais tranquila.',
  'themeStudio.radius.pill': 'Pílula',
  'themeStudio.radius.pill.desc': 'Totalmente arredondado, superfícies amigáveis.',

  'themeStudio.shadow.flat': 'Plano',
  'themeStudio.shadow.flat.desc': 'Sem sombra nos cartões; a estrutura fica nas bordas.',
  'themeStudio.shadow.subtle': 'Sutil',
  'themeStudio.shadow.subtle.desc': 'Sombra leve que ergue os cartões na medida.',
  'themeStudio.shadow.elevated': 'Elevado',
  'themeStudio.shadow.elevated.desc': 'Sombra profunda para cartões que flutuam na página.',
  'themeStudio.shadow.brutal': 'Brutal',
  'themeStudio.shadow.brutal.desc': 'Sombra sólida deslocada, sem desfoque.',

  'themeStudio.border.subtle': 'Sutil',
  'themeStudio.border.subtle.desc': 'Borda de um pixel no contraste da paleta.',
  'themeStudio.border.crisp': 'Nítida',
  'themeStudio.border.crisp.desc': 'Borda de um pixel de maior contraste, com pelo menos três para um.',
  'themeStudio.border.strong': 'Forte',
  'themeStudio.border.strong.desc': 'Borda de dois pixels de alto contraste em cartões e campos.',

  'themeStudio.font.instrument': 'Instrument',
  'themeStudio.font.instrument.desc': 'Instrument Sans em toda a interface.',
  'themeStudio.font.editorial': 'Editorial',
  'themeStudio.font.editorial.desc': 'Títulos em Instrument Serif e corpo sem serifa.',
  'themeStudio.font.system': 'Sistema',
  'themeStudio.font.system.desc': 'Fonte nativa do sistema, sem download.',
  'themeStudio.font.mono': 'Mono',
  'themeStudio.font.mono.desc': 'Títulos e controles monoespaçados.',

  'themeStudio.density.compact': 'Compacta',
  'themeStudio.density.compact.desc': 'Menos espaçamento, mais conteúdo por tela.',
  'themeStudio.density.comfortable': 'Confortável',
  'themeStudio.density.comfortable.desc': 'O equilíbrio padrão entre espaço e conteúdo.',
  'themeStudio.density.spacious': 'Espaçosa',
  'themeStudio.density.spacious.desc': 'Mais respiro ao redor de cada bloco.',

  'themeStudio.sidebar.tinted': 'Colorida',
  'themeStudio.sidebar.tinted.desc': 'Barra lateral tingida pela paleta atual.',
  'themeStudio.sidebar.canvas': 'Integrada',
  'themeStudio.sidebar.canvas.desc': 'Barra lateral se funde com o fundo da página.',
  'themeStudio.sidebar.inverted': 'Invertida',
  'themeStudio.sidebar.inverted.desc': 'Barra lateral escura de alto contraste em qualquer tema.',

  'themeStudio.iconStroke.thin': 'Fino',
  'themeStudio.iconStroke.thin.desc': 'Traço fino de 1,5 px nos ícones.',
  'themeStudio.iconStroke.regular': 'Regular',
  'themeStudio.iconStroke.regular.desc': 'Traço padrão de 1,75 px nos ícones.',
  'themeStudio.iconStroke.bold': 'Negrito',
  'themeStudio.iconStroke.bold.desc': 'Traço mais espesso de 2,15 px para destaque.',

  'themeStudio.saveThemeButton': 'Salvar tema',
};

function normalizeLocaleTag(locale: string): string {
  return locale.trim().replace(/_/g, '-').toLowerCase();
}

function primarySubtag(tag: string): string {
  return tag.split('-')[0] ?? tag;
}

function lookupThemeMessage(locale: string, key: string): string | undefined {
  const tag = normalizeLocaleTag(locale);
  if (tag === '') {
    return undefined;
  }
  if (tag === 'pt-br' || tag === 'pt') {
    return themePtBrMessages[key];
  }
  if (tag === 'en') {
    return themeEnMessages[key];
  }
  const base = primarySubtag(tag);
  if (base === 'pt') {
    return themePtBrMessages[key];
  }
  if (base === 'en') {
    return themeEnMessages[key];
  }
  return undefined;
}

function interpolate(template: string, params?: Record<string, string | number>): string {
  if (!params) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (match, token: string) => {
    const value = params[token];
    return value === undefined ? match : String(value);
  });
}

/**
 * Translate a Theme Studio `key` for `localeDto`, falling back to its fallback
 * locale, then `en`, and finally to the key itself. `{name}` placeholders are
 * filled from `params`.
 */
export function translateTheme(
  localeDto: Pick<LocaleDto, 'locale' | 'fallbackLocale'>,
  key: string,
  params?: Record<string, string | number>,
): string {
  const template =
    lookupThemeMessage(localeDto.locale, key) ??
    lookupThemeMessage(localeDto.fallbackLocale, key) ??
    themeEnMessages[key] ??
    key;
  return interpolate(template, params);
}

/**
 * Translation helper bound to the shell's resolved locale contract.
 */
export function useThemeI18n() {
  const { shell } = useShell();
  const locale: LocaleDto = shell.locale;

  const tTheme = useCallback(
    (key: string, params?: Record<string, string | number>): string =>
      translateTheme(locale, key, params),
    [locale],
  );

  return useMemo(() => ({ tTheme }), [tTheme]);
}
