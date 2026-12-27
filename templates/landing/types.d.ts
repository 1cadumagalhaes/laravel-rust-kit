/**
 * Typed configuration and API contract for the reusable landing page module.
 * Dependency-free: consumed via JSDoc types in .mjs files or directly in TypeScript.
 */

export type LandingTheme = 'precision' | 'editorial' | 'playful';
export type ConversionMode = 'waitlist' | 'lead' | 'sale' | 'pwyw';
export type PricingIntervalId = 'monthly' | 'annual' | 'one_time';
export type ColorScheme = 'light' | 'dark' | 'system';
export type LandingAnalyticsProvider =
  | 'none'
  | 'ga4'
  | 'plausible'
  | 'posthog'
  | 'umami'
  | 'custom';

export interface LandingAnalyticsConfig {
  provider: LandingAnalyticsProvider;
  scriptUrl?: string;
  siteId?: string;
  apiHost?: string;
  policyVersion?: string;
  configEndpoint?: string;
}

export interface PricingIntervalOption {
  id: PricingIntervalId;
  label: string;
  badge?: string;
}

export type SectionId =
  | 'hero'
  | 'proof'
  | 'showcase'
  | 'comparison'
  | 'architecture'
  | 'conversion'
  | 'faq';

export interface NavLinkConfig {
  label: string;
  href: string;
}

export interface FooterLinkConfig {
  label: string;
  href: string;
}

export interface BrandConfig {
  name: string;
  tagline: string;
  logoMarkText?: string;
  homeHref: string;
  legalNote: string;
}

export interface SeoConfig {
  lang: string;
  title: string;
  description: string;
  canonicalUrl?: string;
  ogImage?: string;
  twitterCard?: 'summary' | 'summary_large_image';
  applicationCategory?: string;
  operatingSystem?: string;
  license?: string;
}

export interface CtaConfig {
  label: string;
  href: string;
  microcopy?: string;
}

export interface HeroThemeCopy {
  headline: string;
  subheadline: string;
  primaryCtaLabel: string;
  /** Optional per-conversion-mode primary CTA labels resolved before primaryCtaLabel. */
  primaryCtaByMode?: Partial<Record<ConversionMode, string>>;
  secondaryCta?: CtaConfig;
  microcopy?: string;
  /** Optional per-conversion-mode hero microcopy resolved before microcopy. */
  microcopyByMode?: Partial<Record<ConversionMode, string>>;
}

export interface HeroConfig {
  /** Shared fallback copy when a theme override omits a field. */
  default: HeroThemeCopy;
  /** Optional theme-specific voice & positioning overrides. */
  byTheme?: Partial<Record<LandingTheme, Partial<HeroThemeCopy>>>;
}

export interface ProofItemConfig {
  value: string;
  label: string;
  detail: string;
}

export interface ProofConfig {
  heading: string;
  lead: string;
  /** Clear attribution explaining these are verifiable repository facts, not vanity proof. */
  attribution: string;
  items: ProofItemConfig[];
}

export interface DemoTabConfig {
  id: string;
  label: string;
  filename: string;
  description: string;
  code: string;
  commandNote?: string;
}

export interface ModuleToggleConfig {
  id: string;
  label: string;
  defaultEnabled?: boolean;
}

export interface WalkthroughStepConfig {
  id: string;
  title: string;
  summary: string;
  artifact: string;
  code: string;
  svgNodeId: 'stack' | 'rls' | 'adapters' | 'ship';
}

export interface ShowcaseConfig {
  heading: string;
  lead: string;
  /** Precision interactive demo tabs and module builder. */
  demoTabs: DemoTabConfig[];
  modules: ModuleToggleConfig[];
  /** Playful numbered walkthrough linked to the inline SVG illustration. */
  walkthroughHeading: string;
  walkthroughSteps: WalkthroughStepConfig[];
}

export interface ComparisonRowConfig {
  area: string;
  before: string;
  after: string;
}

export interface StoryParagraphConfig {
  text: string;
}

export interface ComparisonConfig {
  heading: string;
  lead: string;
  storyTitle: string;
  storyParagraphs: StoryParagraphConfig[];
  beforeLabel: string;
  afterLabel: string;
  rows: ComparisonRowConfig[];
}

export interface ArchitectureItemConfig {
  title: string;
  summary: string;
  spec: string;
}

export interface ArchitectureConfig {
  heading: string;
  lead: string;
  items: ArchitectureItemConfig[];
  deferredHeading: string;
  deferredSummary: string;
  deferredItems: string[];
}

export interface WaitlistConversionConfig {
  heading: string;
  lead: string;
  emailLabel: string;
  emailPlaceholder: string;
  submitLabel: string;
  clickTrigger: string;
  /** Real POST endpoint URL. Empty string keeps safe clearly-labeled demo mode. */
  action: string;
  method?: 'post' | 'POST';
  hiddenFields?: Record<string, string>;
  demo?: boolean;
  demoNotice: string;
  privacyNote: string;
}

export type LeadFieldType = 'text' | 'email' | 'url' | 'textarea' | 'select';

export interface LeadFieldOptionConfig {
  value: string;
  label: string;
}

export interface LeadFieldConfig {
  name: string;
  label: string;
  type: LeadFieldType;
  required?: boolean;
  placeholder?: string;
  autocomplete?: string;
  inputmode?: 'text' | 'email' | 'url' | 'search' | 'tel' | 'numeric';
  helpText?: string;
  options?: LeadFieldOptionConfig[];
}

export interface LeadConversionConfig {
  heading: string;
  lead: string;
  fields: LeadFieldConfig[];
  submitLabel: string;
  clickTrigger: string;
  /** Real POST endpoint URL. Empty string keeps safe clearly-labeled demo mode. */
  action: string;
  method?: 'post' | 'POST';
  hiddenFields?: Record<string, string>;
  demo?: boolean;
  demoNotice: string;
  privacyNote: string;
}

export interface PlanIntervalPrice {
  priceDisplay: string;
  billingCycle?: string;
  note?: string;
  /** HTTPS hosted checkout URL for this interval when demo is false. */
  checkoutUrl?: string;
}

export interface SalePlanConfig {
  id: string;
  name: string;
  priceDisplay: string;
  billingCycle: string;
  summary: string;
  features: string[];
  ctaLabel: string;
  /** HTTPS hosted checkout URL when demo is false. */
  checkoutUrl: string;
  recommended?: boolean;
  note?: string;
  /** Optional per-billing-interval price overrides toggled by the interval switch. */
  pricesByInterval?: Partial<Record<PricingIntervalId, PlanIntervalPrice>>;
}

export interface SaleOfferSpecConfig {
  label: string;
  value: string;
}

export interface SaleConversionConfig {
  heading: string;
  lead: string;
  /** Optional label describing adaptable offer kind (template, skills, guide, etc.). */
  offerKindLabel?: string;
  /** Optional editable "Who it is for" list. */
  audienceHeading?: string;
  audienceItems?: string[];
  /** Optional editable "What you receive" deliverables list. */
  deliverablesHeading?: string;
  deliverables?: string[];
  /** Optional editable format, access, and delivery details. */
  formatHeading?: string;
  formatSpecs?: SaleOfferSpecConfig[];
  /** Optional real editable sample preview CTA linking to an anchor or HTTPS URL. */
  sampleLabel?: string;
  sampleHref?: string;
  transparencyNote: string;
  providerNote: string;
  refundPolicy: string;
  demo?: boolean;
  demoNotice: string;
  plans: SalePlanConfig[];
  /** Optional billing interval switch rendered above the plan grid (more than one entry). */
  pricingIntervals?: PricingIntervalOption[];
  defaultInterval?: PricingIntervalId;
}

export interface PwywConversionConfig {
  heading: string;
  lead: string;
  /** Real POST endpoint URL. Empty string keeps safe clearly-labeled demo mode. */
  action: string;
  method?: 'post' | 'POST';
  hiddenFields?: Record<string, string>;
  demo?: boolean;
  demoNotice: string;
  privacyNote?: string;
  currency: string;
  /** Suggested amount pre-filled in the custom amount input. */
  suggestedAmount: number;
  /** Lowest accepted paid amount. */
  minAmount: number;
  /** When true, 0 is a valid amount and the free CTA label is offered. */
  allowZero: boolean;
  /** Suggested one-click amounts. */
  presets: number[];
  /** Optional per-billing-interval preset amounts. */
  presetsByInterval?: Partial<Record<PricingIntervalId, number[]>>;
  /** Optional billing interval switch (more than one entry). */
  pricingIntervals?: PricingIntervalOption[];
  defaultInterval?: PricingIntervalId;
  ctaLabel: string;
  freeCtaLabel: string;
  emailLabel: string;
  emailPlaceholder?: string;
  consentLabel?: string;
  successMessage: string;
}

export interface ConversionConfig {
  waitlist: WaitlistConversionConfig;
  lead: LeadConversionConfig;
  sale: SaleConversionConfig;
  pwyw: PwywConversionConfig;
}

export interface FaqItemConfig {
  question: string;
  answer: string;
}

export interface FaqConfig {
  heading: string;
  lead: string;
  items: FaqItemConfig[];
}

export interface LandingConfig {
  theme: LandingTheme;
  mode: ConversionMode;
  /** Optional override for the header primary CTA label. */
  headerCtaLabel?: string;
  defaultScheme: ColorScheme;
  sections: SectionId[];
  brand: BrandConfig;
  seo: SeoConfig;
  nav: NavLinkConfig[];
  hero: HeroConfig;
  proof: ProofConfig;
  showcase: ShowcaseConfig;
  comparison: ComparisonConfig;
  architecture: ArchitectureConfig;
  conversion: ConversionConfig;
  faq: FaqConfig;
  footerLinks: FooterLinkConfig[];
  /** Optional consent-gated analytics & runtime telemetry endpoint configuration. */
  analytics?: LandingAnalyticsConfig;
}

export interface BuildOptions {
  outDir: string;
  theme?: LandingTheme;
  mode?: ConversionMode;
  scheme?: ColorScheme;
  showcase?: boolean;
  /** Asset URL prefix such as "./" (default) or "/landing/" when index.html is served at "/". */
  assetBase?: string;
}

export interface BuildResult {
  outDir: string;
  theme: LandingTheme;
  mode: ConversionMode;
  showcase: boolean;
  assetBase: string;
  filesWritten: string[];
}
