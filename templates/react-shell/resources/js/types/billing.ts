/**
 * Inertia page prop contracts for `kit-billing`.
 *
 * All DTOs are re-exported verbatim from `./generated/billing` and shared
 * billing primitives from `./generated`. This module is omitted from lean
 * applications generated without the `billing` module.
 */
export type {
  BillingIntervalDto,
  BillingOverviewPageProps,
  EntitlementDto,
  EntitlementSourceTypeDto,
  PayerMetadataFormDto,
  PaymentDto,
  PaymentKindDto,
  PaymentMethodKindDto,
  PaymentStatusDto,
  PlanDto,
  PlanPriceDto,
  PricingModeDto,
  ProviderCapabilityDto,
  PublicCheckoutPageProps,
  PublicCheckoutPlanDto,
  PublicLeadGrantDto,
  SubscriptionDto,
  SubscriptionStatusDto,
} from './generated/billing';

export type {
  BillingEnvironment,
  BillingProviderId,
  Money,
  ProviderCapabilities,
  TaxIdPolicy,
} from './generated';
