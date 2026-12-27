/**
 * English and Brazilian Portuguese message catalogs for Revenue-Centric Design
 * across the in-app billing suite (`/billing`, `/billing/plans`,
 * `/billing/subscription`, `/billing/payments`).
 *
 * Registered idempotently by `BillingSubNav.svelte` via `registerMessages` and
 * spread into `lib/i18n.ts`.
 */
export const billingRcdEnMessages: Readonly<Record<string, string>> = {
  'billing.rcd.subNavAria': 'Billing navigation',
  'billing.rcd.subNav.plans': 'Plans',
  'billing.rcd.subNav.subscription': 'Subscription',
  'billing.rcd.subNav.payments': 'Payments',
  'billing.rcd.subNav.overview': 'Overview',

  'billing.rcd.controlsAria': 'Billing options',
  'billing.rcd.intervalGroupAria': 'Billing cycle',
  'billing.rcd.interval.all': 'All',
  'billing.rcd.interval.monthly': 'Monthly',
  'billing.rcd.interval.annually': 'Yearly',
  'billing.rcd.interval.one_time': 'One-time',
  'billing.rcd.interval.weekly': 'Weekly',
  'billing.rcd.interval.quarterly': 'Quarterly',
  'billing.rcd.interval.semiannually': 'Semiannual',
  'billing.rcd.saveBadge': 'Save {pct}%',
  'billing.rcd.providerGroupAria': 'Payment provider',
  'billing.rcd.providerTechnicalLink': 'View payment provider technical details',
  'billing.rcd.mostPopular': 'Most popular',
  'billing.rcd.freeStripHeading': 'Free plan',
  'billing.rcd.freeStripDescription': 'Explore the essentials at no cost before upgrading.',
  'billing.rcd.checkoutPayerSummary': 'Receipt for {email}',
  'billing.rcd.checkoutPayerEdit': 'Edit',
  'billing.rcd.paymentMethodGroupAria': 'Payment method',
  'billing.rcd.taxIdTypeGroupAria': 'Document type',
  'billing.rcd.ctaClickTriggerPaid': 'Secure checkout · Cancel anytime',
  'billing.rcd.ctaClickTriggerFree': 'Instant access · No card required',

  'billing.rcd.subscriptionEmptyTitle': 'No active subscription yet',
  'billing.rcd.subscriptionEmptyDescription':
    'Unlock full access to your workspace features and pick the billing cycle that fits you.',
  'billing.rcd.subscriptionEmptyCta': 'View plans',
  'billing.rcd.subscriptionEmptyTrigger': 'Switch or cancel anytime · Instant activation',
  'billing.rcd.cancelLossTitle': 'What you will lose',
  'billing.rcd.cancelLossSummaryWithDate':
    'Plan {plan} · active until {date} ({count} active features)',
  'billing.rcd.cancelLossSummaryNoDate': 'Plan {plan} · {count} active features',
  'billing.rcd.cancelLossImmediateNote':
    'Access to these features ends immediately after confirmation.',
  'billing.rcd.cancelLossPeriodEndNote':
    'These features stay active until {date} and will not renew after that.',
  'billing.rcd.cancelLossMoreCount': '+{count} more',
  'billing.rcd.cancelAlternativesTitle': 'Prefer to adjust before canceling?',
  'billing.rcd.cancelAlternativesDescription':
    'You can switch to another plan or talk to support to find a better fit.',
  'billing.rcd.cancelAlternativeSwitchPlan': 'Switch plan',
  'billing.rcd.cancelAlternativeSupport': 'Talk to support',
  'billing.rcd.cancelReasonLabel': 'What was missing for you to stay? (optional)',
  'billing.rcd.cancelReasonPlaceholder': 'Share a quick note so we can improve…',
  'billing.rcd.cancelReasonCount': '{count}/{max}',

  'billing.rcd.paymentsEmptyCta': 'View available plans',
};

/**
 * Brazilian Portuguese (`pt-BR`) catalog for Revenue-Centric Design across the
 * in-app billing suite. Uses natural phrasing with "você".
 */
export const billingRcdPtBrMessages: Readonly<Record<string, string>> = {
  'billing.rcd.subNavAria': 'Navegação de cobrança',
  'billing.rcd.subNav.plans': 'Planos',
  'billing.rcd.subNav.subscription': 'Assinatura',
  'billing.rcd.subNav.payments': 'Pagamentos',
  'billing.rcd.subNav.overview': 'Visão geral',

  'billing.rcd.controlsAria': 'Opções de cobrança',
  'billing.rcd.intervalGroupAria': 'Ciclo de cobrança',
  'billing.rcd.interval.all': 'Todos',
  'billing.rcd.interval.monthly': 'Mensal',
  'billing.rcd.interval.annually': 'Anual',
  'billing.rcd.interval.one_time': 'Pagamento único',
  'billing.rcd.interval.weekly': 'Semanal',
  'billing.rcd.interval.quarterly': 'Trimestral',
  'billing.rcd.interval.semiannually': 'Semestral',
  'billing.rcd.saveBadge': 'Economize {pct}%',
  'billing.rcd.providerGroupAria': 'Provedor de pagamento',
  'billing.rcd.providerTechnicalLink': 'Ver detalhes técnicos do provedor de pagamento',
  'billing.rcd.mostPopular': 'Mais popular',
  'billing.rcd.freeStripHeading': 'Plano gratuito',
  'billing.rcd.freeStripDescription': 'Explore o essencial sem custo antes de fazer upgrade.',
  'billing.rcd.checkoutPayerSummary': 'Recibo para {email}',
  'billing.rcd.checkoutPayerEdit': 'Editar',
  'billing.rcd.paymentMethodGroupAria': 'Forma de pagamento',
  'billing.rcd.taxIdTypeGroupAria': 'Tipo de documento',
  'billing.rcd.ctaClickTriggerPaid': 'Checkout seguro · Cancele quando quiser',
  'billing.rcd.ctaClickTriggerFree': 'Acesso imediato · Sem cartão',

  'billing.rcd.subscriptionEmptyTitle': 'Você ainda não tem uma assinatura ativa',
  'billing.rcd.subscriptionEmptyDescription':
    'Desbloqueie todos os recursos do seu workspace e escolha o ciclo de cobrança ideal para você.',
  'billing.rcd.subscriptionEmptyCta': 'Ver planos',
  'billing.rcd.subscriptionEmptyTrigger': 'Troque ou cancele quando quiser · Ativação imediata',
  'billing.rcd.cancelLossTitle': 'O que você vai perder',
  'billing.rcd.cancelLossSummaryWithDate':
    'Plano {plan} · ativo até {date} ({count} recursos ativos)',
  'billing.rcd.cancelLossSummaryNoDate': 'Plano {plan} · {count} recursos ativos',
  'billing.rcd.cancelLossImmediateNote':
    'O acesso a esses recursos termina imediatamente após a confirmação.',
  'billing.rcd.cancelLossPeriodEndNote':
    'Esses recursos continuam ativos até {date} e não serão renovados depois disso.',
  'billing.rcd.cancelLossMoreCount': '+{count} outros',
  'billing.rcd.cancelAlternativesTitle': 'Prefere ajustar antes de cancelar?',
  'billing.rcd.cancelAlternativesDescription':
    'Você pode trocar de plano ou falar com nosso suporte para encontrar a melhor opção.',
  'billing.rcd.cancelAlternativeSwitchPlan': 'Trocar de plano',
  'billing.rcd.cancelAlternativeSupport': 'Falar com suporte',
  'billing.rcd.cancelReasonLabel': 'O que faltou para você continuar? (opcional)',
  'billing.rcd.cancelReasonPlaceholder': 'Conte em poucas palavras como podemos melhorar…',
  'billing.rcd.cancelReasonCount': '{count}/{max}',

  'billing.rcd.paymentsEmptyCta': 'Ver planos disponíveis',
};
