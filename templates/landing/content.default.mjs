/**
 * Default landing page configuration grounded strictly in verifiable
 * product capabilities from laravel-rust-kit.
 * Zero invented customer logos, testimonials, ratings, vanity metrics,
 * or raw repository counts.
 *
 * All conversion forms default to safe, clearly labeled demo mode so no data
 * is transmitted until you configure live endpoints and HTTPS checkout URLs.
 */

/** @type {import('./types.d.ts').LandingConfig} */
export const DEFAULT_CONFIG = {
  theme: 'precision',
  mode: 'waitlist',
  defaultScheme: 'system',
  sectionsByTheme: {
    precision: ['hero', 'proof', 'showcase', 'conversion', 'faq'],
    editorial: ['hero', 'proof', 'comparison', 'architecture', 'conversion', 'faq'],
    playful: ['hero', 'proof', 'showcase', 'conversion', 'faq'],
  },
  brand: {
    name: 'laravel-rust-kit',
    tagline: 'Source-owned SaaS starter for Laravel Rust',
    logoMarkText: 'K',
    homeHref: '#top',
    legalNote: 'MIT licensed · Self-hostable, Docker-first · No proprietary hosting required.',
  },
  seo: {
    lang: 'en',
    title: 'laravel-rust-kit — Source-owned SaaS starter for Laravel Rust',
    description:
      'Generate a complete, editable Laravel Rust SaaS application with tenant isolation in PostgreSQL 17, typed Rust-to-TypeScript contracts, global and Pix billing adapters, and Vue, React, or Svelte.',
    twitterCard: 'summary',
    applicationCategory: 'DeveloperApplication',
    operatingSystem: 'Linux, macOS, Windows (Docker)',
    license: 'MIT',
  },
  nav: [
    { label: 'Product', href: '#proof' },
    { label: 'Explore', href: '#showcase' },
    { label: 'Comparison', href: '#comparison' },
    { label: 'Boundaries', href: '#architecture' },
    { label: 'FAQ', href: '#faq' },
  ],
  hero: {
    default: {
      headline: 'Own the SaaS beneath your product.',
      subheadline:
        'A source-owned Laravel Rust starter with isolated tenants, passkeys, global and Pix billing, and your choice of Vue, React, or Svelte.',
      primaryCtaLabel: 'Get release notes',
      primaryCtaByMode: {
        waitlist: 'Get release notes',
        lead: 'Request walkthrough',
        sale: 'See plans & pricing',
        pwyw: 'Choose your price',
      },
      secondaryCta: {
        label: 'See the running app',
        href: '#proof',
      },
      microcopy: 'MIT source ownership · Self-host anywhere',
      microcopyByMode: {
        pwyw: 'Start from $0 · No credit card · MIT source-owned',
      },
    },
    byTheme: {
      precision: {
        headline: 'Your SaaS stack. Engineered to own.',
        subheadline:
          'Layered Rust modules, PostgreSQL 17 tenant walls, typed Inertia contracts, and multi-provider billing — compiled into one self-hosted binary.',
        primaryCtaLabel: 'Get release notes',
        primaryCtaByMode: {
          waitlist: 'Get release notes',
          lead: 'Request walkthrough',
          sale: 'See plans & pricing',
          pwyw: 'Choose your price',
        },
        secondaryCta: { label: 'Inspect the live UI', href: '#proof' },
        microcopy: 'MIT licensed · PostgreSQL 17 · Pure-Rust TLS',
      },
      editorial: {
        headline: 'Own every line of your SaaS foundation.',
        subheadline:
          'Opaque kits rent you speed and charge you leverage later. This starter drafts plain Laravel Rust modules, readable policies, and frontends that stay yours.',
        primaryCtaLabel: 'Get release notes',
        primaryCtaByMode: {
          waitlist: 'Get release notes',
          lead: 'Request walkthrough',
          sale: 'See plans & pricing',
          pwyw: 'Choose your price',
        },
        secondaryCta: { label: 'Examine the blueprint', href: '#architecture' },
        microcopy: 'Plain Rust & Inertia source. Zero runtime plugins. Zero cloud lock-in.',
      },
      playful: {
        headline: 'Build the product. Not auth again.',
        subheadline:
          'Pick your modules, connect Stripe, Polar, AbacatePay, or Woovi, choose Vue, React, or Svelte — and launch from code you completely own.',
        primaryCtaLabel: 'Get release notes',
        primaryCtaByMode: {
          waitlist: 'Get release notes',
          lead: 'Request walkthrough',
          sale: 'See plans & pricing',
          pwyw: 'Choose your price',
        },
        secondaryCta: { label: 'See the 4-step journey', href: '#showcase' },
        microcopy: 'MIT license · Docker-ready · Zero SaaS tax',
      },
    },
  },
  proof: {
    heading: 'Inside the generated application',
    lead: 'Sample preview screens rendered from the real shell architecture — populated with fictional demo data from Northwind Labs.',
    attribution: 'Preview data shown (Northwind Labs / Maya Chen) illustrates realistic billing, org, and dashboard states.',
    items: [
      {
        value: 'PG 17',
        label: 'Isolated tenant storage',
        detail: 'Force Row-Level Security keeps every organization query inside transaction-local context.',
      },
      {
        value: 'Typed',
        label: 'Shared UI contracts',
        detail: 'Rust Inertia props export cleanly to TypeScript so Vue, React, and Svelte stay aligned.',
      },
      {
        value: 'Global + Pix',
        label: 'Explicit billing boundary',
        detail: 'Stripe, Polar.sh, AbacatePay, and Woovi coexist with deduplicated incoming webhooks.',
      },
      {
        value: 'Owned',
        label: 'No runtime lock-in',
        detail: 'Generated routes, policies, and pages live in your repository with conflict-checked upgrades.',
      },
    ],
  },
  showcase: {
    heading: 'Try the generator contract',
    lead: 'Toggle the optional modules you want in your app to see the exact command, or inspect how isolation, contracts, and webhooks work underneath.',
    modules: [
      { id: 'auth', label: 'auth', defaultEnabled: true },
      { id: 'tenancy', label: 'tenancy', defaultEnabled: true },
      { id: 'billing', label: 'billing', defaultEnabled: true },
      { id: 'storage', label: 'storage', defaultEnabled: false },
      { id: 'privacy', label: 'privacy', defaultEnabled: false },
      { id: 'notifications', label: 'notifications', defaultEnabled: false },
      { id: 'oauth', label: 'oauth', defaultEnabled: false },
      { id: 'api', label: 'api', defaultEnabled: false },
      { id: 'mcp', label: 'mcp', defaultEnabled: false },
      { id: 'flags', label: 'flags', defaultEnabled: false },
      { id: 'admin', label: 'admin', defaultEnabled: false },
    ],
    demoTabs: [
      {
        id: 'cli',
        label: 'CLI scaffold',
        filename: 'kit-cli new',
        description:
          'Generate an app with your account model, chosen modules, payment adapters, and frontend shell.',
        code: `cargo run -p kit-cli -- new my-app \\
  --account-mode both \\
  --modules auth,tenancy,billing \\
  --billing-providers stripe,abacate_pay \\
  --frontend vue \\
  --kit-path "$PWD"`,
        commandNote: 'Validates dependencies before writing a file. Supports --dry-run and --json.',
      },
      {
        id: 'rls',
        label: 'Tenant RLS',
        filename: 'database/sql/tenant-isolation.sql',
        description:
          'Migrations run as migrator_admin; runtime traffic runs as app_user (NOBYPASSRLS) inside transaction-local context.',
        code: `-- Executed via with_tenant_tx on every tenant-owned statement
SELECT set_config('app.current_account_id', $1, true);

ALTER TABLE projects ENABLE ROW LEVEL SECURITY;
ALTER TABLE projects FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON projects
  USING (account_id = current_setting('app.current_account_id')::uuid);`,
        commandNote: 'Protects web requests, background jobs, exports, and real-time broadcasts.',
      },
      {
        id: 'dto',
        label: 'Rust → TS DTO',
        filename: 'resources/js/types/generated/index.ts',
        description:
          'Typed contracts generated directly from Rust keep page props consistent across Vue, React, and Svelte.',
        code: `// Generated by: kit-cli export-types --out resources/js/types/generated
export type AccountMode = 'personal_only' | 'organizations_only' | 'both';
export type ThemePreference = 'light' | 'dark' | 'system';
export type ThemePreset = 'default' | 'zinc' | 'emerald' | 'amber' | 'rose';`,
        commandNote: 'SHA-256 digests in .kit/manifest.json protect your local customizations on upgrade.',
      },
      {
        id: 'webhook',
        label: 'Webhook dedup',
        filename: 'database/sql/billing-webhooks.sql',
        description:
          'One idempotency ledger deduplicates redeliveries across Stripe, Polar.sh, AbacatePay, and Woovi.',
        code: `CREATE TABLE billing_webhook_events (
  id uuid PRIMARY KEY,
  provider text NOT NULL,
  environment text NOT NULL,
  dedup_key text NOT NULL,
  provider_event_id text,
  UNIQUE (provider, environment, dedup_key)
);`,
        commandNote: 'Signature verification fails closed; incoming webhook routes stay outside CSRF.',
      },
    ],
    walkthroughHeading: 'From blank folder to running SaaS in four beats',
    walkthroughLead:
      'Click any step below to highlight its station on the architecture map — four simple beats from empty folder to a self-hosted app.',
    walkthroughSteps: [
      {
        id: 'pick-stack',
        title: 'Pick your shell and modules',
        summary:
          'Choose personal accounts, organizations, or both. Enable only what your product uses — dependencies are checked before files hit disk.',
        artifact: 'vue · react · svelte',
        svgNodeId: 'stack',
        code: `kit-cli new my-app --account-mode both --modules auth,tenancy,billing --frontend vue`,
      },
      {
        id: 'isolate-tenants',
        title: 'Wall off every tenant in Postgres',
        summary:
          'Every tenant query runs inside transaction-local context with Force Row-Level Security so cross-tenant leaks fail at the database layer.',
        artifact: 'with_tenant_tx · FORCE RLS',
        svgNodeId: 'rls',
        code: `SELECT set_config('app.current_account_id', $1, true);`,
      },
      {
        id: 'wire-providers',
        title: 'Mix card and Pix adapters',
        summary:
          'Run Stripe, Polar.sh, AbacatePay, and Woovi side by side. Each adapter declares its exact capabilities, so unsupported calls fail early.',
        artifact: 'stripe · polar · abacate_pay · woovi',
        svgNodeId: 'adapters',
        code: `kit-cli add billing --app my-app --billing-providers stripe,abacate_pay,woovi`,
      },
      {
        id: 'ship-owned',
        title: 'Upgrade cleanly and self-host',
        summary:
          'Inspect drift with doctor and upgrade without clobbering edited pages. Ship one hardened Docker artifact anywhere.',
        artifact: '/up · /ready · pure-Rust TLS',
        svgNodeId: 'ship',
        code: `kit-cli doctor --app my-app && kit-cli upgrade --app my-app --dry-run`,
      },
    ],
    playfulProofHeading: 'What stays simple after day one',
    playfulProof: [
      {
        tag: 'Tenants',
        title: 'No cross-tenant leaks',
        detail: 'PG 17 Force RLS enforces org boundaries in every query and job.',
      },
      {
        tag: 'Billing',
        title: 'Card + Pix together',
        detail: 'Stripe, Polar.sh, AbacatePay, and Woovi share one dedup ledger.',
      },
      {
        tag: 'UI',
        title: 'Zero JSON drift',
        detail: 'Rust generates TypeScript props for Vue, React, and Svelte.',
      },
      {
        tag: 'Upgrades',
        title: 'Your edits stay safe',
        detail: 'Manifest digests flag conflicts before touching local files.',
      },
    ],
  },
  comparison: {
    heading: 'Assembly by hand vs. owning the foundry',
    lead: 'What changes when your starter gives you plain, inspectable boundaries instead of fragile glue or black-box wrappers.',
    storyTitle: 'Why we drafted a generator instead of a hidden framework',
    storyParagraphs: [
      {
        text: 'Most product teams spend their first month rebuilding the exact same infrastructure: login flows, passkeys, workspace switching, webhook idempotency, permission checks, and drifting JSON types. Worse, traditional starters hide that plumbing behind abstractions you dare not edit.',
      },
      {
        text: 'laravel-rust-kit draws a clean architectural cut: reusable protocol and adapter mechanics live in versioned Cargo crates, while your routes, policies, pages, and stylesheets belong to your repository from day one. When you upgrade later, edited files raise an explicit conflict instead of getting overwritten.',
      },
    ],
    beforeLabel: 'Wiring it by hand',
    afterLabel: 'With laravel-rust-kit',
    rows: [
      {
        area: 'Tenant isolation',
        before: 'Ad-hoc WHERE clauses that are easy to miss inside jobs, exports, or live broadcasts.',
        after: 'Unified Account schema with PostgreSQL 17 Force Row-Level Security and transaction-local context.',
      },
      {
        area: 'Billing & webhooks',
        before: 'Brittle SDK glue assuming cards, Pix, portals, and taxes behave identically.',
        after: 'Explicit capability flags per provider with one deduplicated incoming webhook ledger.',
      },
      {
        area: 'Frontend contracts',
        before: 'Hand-mirrored TypeScript shapes that quietly drift from Rust Inertia handlers.',
        after: 'Generated contracts shared cleanly across Vue, React, and Svelte shells.',
      },
      {
        area: 'Upgrades & ownership',
        before: 'Manual cherry-picks or locked-in runtime plugins you cannot safely modify.',
        after: 'Manifest-tracked file digests with dry-run conflict checks and safe backups.',
      },
    ],
  },
  architecture: {
    heading: 'Four separate controls, never conflated',
    lead: 'Entitlements, permissions, rollouts, and experiments stay distinct in both schema and policy — and deferred work is stated plainly.',
    items: [
      {
        title: 'Entitlements',
        summary: 'What an account may use based on verified billing state and product policy.',
        spec: 'Never granted by redirects or client flags.',
      },
      {
        title: 'Authorization',
        summary: 'What an authenticated actor may perform through code-defined permissions.',
        spec: 'Checks permissions, never hardcoded role labels.',
      },
      {
        title: 'Release gates',
        summary: 'Whether functionality is rolled out to an account, user, or percentage cohort.',
        spec: 'Stable assignment decoupled from billing.',
      },
      {
        title: 'Experiments',
        summary: 'Variant assignment tracked apart from actual exposure and outcome events.',
        spec: 'Included inside the optional flags module.',
      },
    ],
    deferredHeading: 'Deliberately left out of v1',
    deferredSummary:
      'Scope discipline keeps generated apps lean. Do not expect these built in today:',
    deferredItems: [
      'Generic multi-provider AI SDK, chat UI, or agent runtime',
      'Outgoing customer-facing webhook subscription delivery',
      'Metered usage quotas and prepaid credit ledgers',
      'Enterprise SSO (OIDC/SAML) and visual role editors',
    ],
  },
  conversion: {
    waitlist: {
      heading: 'Get release notes and upgrade guides',
      lead: 'Leave your email for low-volume notes when new templates, adapters, and packaging milestones land.',
      emailLabel: 'Email address',
      emailPlaceholder: 'you@company.com',
      submitLabel: 'Notify me',
      clickTrigger: 'Release updates only. No marketing sequences, unsubscribe anytime.',
      action: '',
      method: 'post',
      hiddenFields: { form_type: 'waitlist' },
      demo: true,
      demoNotice:
        'Demo preview: no endpoint is configured. Submitting here validates locally and does NOT send or store your email.',
      privacyNote: 'Your email is never shared or sold.',
    },
    lead: {
      heading: 'Request an architecture walkthrough',
      lead: 'Tell us which frontend and payment setup you are evaluating so the notes match your stack.',
      fields: [
        {
          name: 'name',
          label: 'Your name',
          type: 'text',
          required: true,
          placeholder: 'Maya Chen',
          autocomplete: 'name',
        },
        {
          name: 'email',
          label: 'Work email',
          type: 'email',
          required: true,
          placeholder: 'maya@company.com',
          autocomplete: 'email',
          inputmode: 'email',
        },
        {
          name: 'stack',
          label: 'Preferred frontend',
          type: 'select',
          required: false,
          options: [
            { value: 'vue', label: 'Vue 3.5 (default)' },
            { value: 'react', label: 'React 19' },
            { value: 'svelte', label: 'Svelte 5' },
            { value: 'undecided', label: 'Not decided yet' },
          ],
          helpText: 'Optional — helps tailor the walkthrough.',
        },
      ],
      submitLabel: 'Request walkthrough',
      clickTrigger: 'Three fields only. No phone number required.',
      action: '',
      method: 'post',
      hiddenFields: { form_type: 'lead' },
      demo: true,
      demoNotice:
        'Demo preview: no endpoint is configured. Submitting here validates locally and does NOT transmit or save your details.',
      privacyNote: 'Used only to tailor your architecture walkthrough notes. No spam.',
    },
    sale: {
      heading: 'Own the source. Zero recurring SaaS tax.',
      lead: 'Start free with the MIT source-owned starter, or explore the Pro Bundle packaging with deployment runbooks and multi-provider reconciliation guides. Fixed one-time pricing — no subscriptions, no seat limits, no lock-in.',
      offerKindLabel: 'laravel-rust-kit · Source-owned SaaS starter',
      audienceHeading: 'Built for',
      audienceItems: [
        'Solo founders shipping a multi-tenant SaaS or paid internal tool',
        'Product teams pairing global cards (Stripe, Polar.sh) with Brazilian Pix (AbacatePay, Woovi)',
        'Engineers who want readable Rust, SQL, and Inertia source in their own repo',
      ],
      deliverablesHeading: 'What is included',
      deliverables: [
        'Modular Rust workspace: auth, passkeys, unified accounts, billing boundaries, and RBAC',
        'Matched Vue 3.5, React 19, and Svelte 5 Inertia shells with generated TypeScript DTOs',
        'PostgreSQL 17 Force RLS setup, Docker multi-stage build, and conflict-safe kit-cli upgrades',
      ],
      formatHeading: 'Format & delivery',
      formatSpecs: [
        { label: 'License', value: 'MIT for Core Starter; clear commercial terms for optional add-on packs' },
        { label: 'Format', value: 'Editable Rust crates, SQL migrations, TypeScript contracts, and Dockerfile' },
        { label: 'Upgrades', value: 'SHA-256 manifest tracking with dry-run conflict detection' },
        { label: 'Checkout', value: 'Hosted HTTPS checkout (Stripe, Polar.sh, AbacatePay, or Woovi)' },
      ],
      sampleLabel: 'Inspect the running UI',
      sampleHref: '#proof',
      transparencyNote: 'Prices below are fixed upfront amounts. Applicable taxes appear clearly in hosted checkout before payment.',
      providerNote:
        'Brazil payout note: Polar.sh does not pay out sellers registered in Brazil — choose AbacatePay or Woovi for BRL Pix.',
      refundPolicy: 'Preview tier: attach your final licensing, support window, and refund policy before enabling live checkout.',
      demo: true,
      demoNotice:
        'Demo pricing preview: checkout links stay disabled until live https:// checkout URLs are configured. No payment is processed here.',
      pricingIntervals: [
        { id: 'one_time', label: 'One-time', badge: 'Default' },
        { id: 'monthly', label: 'Monthly' },
        { id: 'annual', label: 'Annual', badge: '2 months free' },
      ],
      defaultInterval: 'one_time',
      plans: [
        {
          id: 'core',
          name: 'Core Starter',
          priceDisplay: '$0',
          billingCycle: 'MIT licensed · forever',
          summary: 'The complete source-owned Laravel Rust SaaS foundation generated directly into your repository.',
          features: [
            'Full kit-cli generator & additive post-generation installs',
            'Vue 3.5, React 19, and Svelte 5 Inertia shells',
            'PostgreSQL 17 Force RLS & pure-Rust TLS baseline',
            'Stripe, Polar.sh, AbacatePay, and Woovi adapters',
          ],
          ctaLabel: 'Start with Core',
          checkoutUrl: '',
          note: 'Preview link — connects to your repository URL in production.',
          pricesByInterval: {
            one_time: { priceDisplay: '$0', billingCycle: 'MIT licensed · forever', checkoutUrl: '' },
            monthly: { priceDisplay: '$9', billingCycle: 'per month · cancel anytime', checkoutUrl: '' },
            annual: { priceDisplay: '$90', billingCycle: 'per year · 2 months free', checkoutUrl: '' },
          },
        },
        {
          id: 'team',
          name: 'Pro Bundle',
          priceDisplay: '$149',
          billingCycle: 'one-time · unlimited projects',
          summary: 'Team-ready commercial bundle packaging architecture runbooks, billing reconciliation playbooks, and upgrade checklists.',
          features: [
            'Everything in Core Starter with full source ownership',
            'Multi-provider card + Pix webhook reconciliation playbook',
            'Production PostgreSQL 17, Redis-optional & Docker ops runbook',
            'Documented upgrade checklists for customized apps',
          ],
          ctaLabel: 'Get Pro Bundle',
          checkoutUrl: '',
          recommended: true,
          note: 'Demo pricing preview — no payment is processed.',
          pricesByInterval: {
            one_time: {
              priceDisplay: '$149',
              billingCycle: 'one-time · unlimited projects',
              checkoutUrl: '',
            },
            monthly: {
              priceDisplay: '$19',
              billingCycle: 'per month · cancel anytime',
              checkoutUrl: '',
            },
            annual: {
              priceDisplay: '$190',
              billingCycle: 'per year · 2 months free',
              checkoutUrl: '',
            },
          },
        },
      ],
    },
    pwyw: {
      heading: 'Choose your price',
      lead: 'Own the full source. Pay what it is worth to you today — including $0 while you are still evaluating.',
      action: '',
      method: 'post',
      hiddenFields: { form_type: 'pwyw' },
      demo: true,
      currency: 'USD',
      suggestedAmount: 29,
      minAmount: 0,
      allowZero: true,
      presets: [0, 15, 29, 79],
      presetsByInterval: {
        one_time: [0, 15, 29, 79],
        monthly: [0, 9, 19, 49],
        annual: [0, 90, 190, 490],
      },
      pricingIntervals: [
        { id: 'one_time', label: 'One-time', badge: 'Default' },
        { id: 'monthly', label: 'Monthly' },
        { id: 'annual', label: 'Annual', badge: '2 months free' },
      ],
      defaultInterval: 'one_time',
      ctaLabel: 'Continue to checkout',
      freeCtaLabel: 'Get it free ($0)',
      emailLabel: 'Delivery email',
      emailPlaceholder: 'you@company.com',
      consentLabel: 'Send me occasional release notes and upgrade notices (optional).',
      successMessage: 'Request received. Check your inbox for next steps.',
      demoNotice:
        'Demo preview: no checkout endpoint is configured. Submitting here validates locally and does NOT send, save, or charge anything.',
      privacyNote:
        'Your email is used only to deliver the source bundle. No card details are collected on this page.',
    },
  },
  faq: {
    heading: 'Questions developers ask first',
    lead: 'Direct answers grounded in the repository design and real trade-offs.',
    items: [
      {
        question: 'Does this landing page ship a JavaScript framework?',
        answer:
          'No. build.mjs compiles semantic HTML, local stylesheets, optimized local artwork, and tiny progressive-enhancement scripts. Every section, form, and FAQ works cleanly with JavaScript turned off.',
      },
      {
        question: 'Can I reuse theme.css inside Vue, React, and Svelte shells?',
        answer:
          'Yes. theme.css preserves every CSS custom property shared by the app shells (--background, --foreground, --primary, --sidebar, --radius, and semantic status tokens) across both light and dark modes.',
      },
      {
        question: 'Are the showcase switcher and 9 variants published by default?',
        answer:
          'No. showcase/index.html is emitted only when you pass --showcase explicitly, and every preview page includes robots noindex, nofollow metadata.',
      },
      {
        question: 'What happens when a form is submitted before configuring a backend?',
        answer:
          'Demo mode is explicit and never fakes a signup or payment. Forms validate fields locally, clearly announce that nothing was transmitted, and keep submit disabled when JavaScript is off.',
      },
      {
        question: 'Which adapters handle Brazilian Pix payouts?',
        answer:
          'Use Stripe, AbacatePay, or Woovi for Pix flows. Polar.sh does not pay out sellers registered in Brazil.',
      },
    ],
  },
  footerLinks: [
    { label: 'Product', href: '#proof' },
    { label: 'Boundaries', href: '#architecture' },
    { label: 'Comparison', href: '#comparison' },
    { label: 'FAQ', href: '#faq' },
    { label: 'Back to top', href: '#top' },
  ],
};
