//! Registry holding coexisting [`BillingProvider`] adapters keyed by
//! `(BillingProviderId, BillingEnvironment)`.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use kit_core::billing::{BillingEnvironment, BillingProvider, BillingProviderId, CountryCode};

use crate::dto::ProviderCapabilityDto;

/// Key combining a provider slug and environment.
type ProviderKey = (u8, u8);

const fn provider_key(provider: BillingProviderId, environment: BillingEnvironment) -> ProviderKey {
    let p = match provider {
        BillingProviderId::Stripe => 0,
        BillingProviderId::Polar => 1,
        BillingProviderId::AbacatePay => 2,
        BillingProviderId::Woovi => 3,
    };
    let e = match environment {
        BillingEnvironment::Sandbox => 0,
        BillingEnvironment::Live => 1,
    };
    (p, e)
}

/// Coexisting registry of [`BillingProvider`] adapters keyed by
/// `(BillingProviderId, BillingEnvironment)`.
///
/// `Debug` lists only the registered `(provider, environment)` pairs.
#[derive(Clone, Default)]
pub struct BillingProviderRegistry {
    providers: BTreeMap<ProviderKey, Arc<dyn BillingProvider>>,
}

impl fmt::Debug for BillingProviderRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let registered: Vec<(&str, &str)> = self
            .providers
            .values()
            .map(|p| (p.id().as_str(), p.environment().as_str()))
            .collect();
        f.debug_struct("BillingProviderRegistry")
            .field("providers", &registered)
            .finish()
    }
}

impl BillingProviderRegistry {
    /// Create an empty provider registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an adapter under its `(provider.id(), provider.environment())` key.
    /// Replaces any previously registered adapter for the same pair.
    pub fn register(&mut self, provider: Arc<dyn BillingProvider>) -> &mut Self {
        let key = provider_key(provider.id(), provider.environment());
        self.providers.insert(key, provider);
        self
    }

    /// Look up the adapter for `(provider, environment)`.
    #[must_use]
    pub fn get(
        &self,
        provider: BillingProviderId,
        environment: BillingEnvironment,
    ) -> Option<Arc<dyn BillingProvider>> {
        self.providers
            .get(&provider_key(provider, environment))
            .cloned()
    }

    /// All registered adapters in deterministic order.
    #[must_use]
    pub fn all(&self) -> Vec<Arc<dyn BillingProvider>> {
        self.providers.values().cloned().collect()
    }

    /// Export capability DTOs for every registered adapter evaluated against
    /// `merchant_country`.
    #[must_use]
    pub fn capability_dtos(&self, merchant_country: CountryCode) -> Vec<ProviderCapabilityDto> {
        self.providers
            .values()
            .map(|provider| ProviderCapabilityDto {
                provider: provider.id(),
                environment: provider.environment(),
                capabilities: provider.capabilities(),
                pix_tax_id_policy: provider.tax_id_policy_for(merchant_country),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use kit_core::billing::{
        BillingError, BillingWebhookEvent, CancelSubscriptionRequest, CanonicalPayment,
        CanonicalSubscription, CheckoutSession, CreateCheckoutRequest, ProviderCapabilities,
        TaxIdPolicy, WebhookError,
    };

    use super::*;

    struct StubProvider {
        id: BillingProviderId,
        env: BillingEnvironment,
        tax_policy: TaxIdPolicy,
    }

    #[async_trait]
    impl BillingProvider for StubProvider {
        fn id(&self) -> BillingProviderId {
            self.id
        }

        fn environment(&self) -> BillingEnvironment {
            self.env
        }

        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                one_time_checkout: true,
                hosted_checkout: true,
                embedded_or_qr_checkout: false,
                recurring_card: true,
                pix_one_time: self.id == BillingProviderId::AbacatePay,
                pix_automatico: false,
                pix_manual_rebilling: false,
                free_trials: true,
                coupons: false,
                seat_quantity_pricing: false,
                metered_usage_billing: false,
                prepaid_credits: false,
                customer_portal: true,
                partial_refunds: self.id == BillingProviderId::Stripe,
                refunds_subscription_charges: self.id == BillingProviderId::Stripe,
                cancel_at_period_end: true,
                mid_cycle_plan_change: false,
                is_merchant_of_record: self.id == BillingProviderId::Polar,
                pix_tax_id_policy: self.tax_policy,
                webhook_has_timestamp: self.id == BillingProviderId::Stripe,
            }
        }

        fn tax_id_policy_for(&self, merchant_country: CountryCode) -> TaxIdPolicy {
            if self.id == BillingProviderId::Stripe && merchant_country == CountryCode::US {
                TaxIdPolicy::Required
            } else {
                self.tax_policy
            }
        }

        async fn create_checkout(
            &self,
            _req: CreateCheckoutRequest,
        ) -> Result<CheckoutSession, BillingError> {
            Err(BillingError::UnsupportedCapability("stub"))
        }

        async fn cancel_subscription(
            &self,
            _req: CancelSubscriptionRequest,
        ) -> Result<CanonicalSubscription, BillingError> {
            Err(BillingError::UnsupportedCapability("stub"))
        }

        async fn verify_webhook(
            &self,
            _headers: &http::HeaderMap,
            _raw_body: &[u8],
        ) -> Result<BillingWebhookEvent, WebhookError> {
            Err(WebhookError::InvalidSignature)
        }

        async fn reconcile_payment(
            &self,
            _provider_payment_id: &str,
        ) -> Result<CanonicalPayment, BillingError> {
            Err(BillingError::UnsupportedCapability("stub"))
        }

        async fn reconcile_subscription(
            &self,
            _provider_subscription_id: &str,
        ) -> Result<CanonicalSubscription, BillingError> {
            Err(BillingError::UnsupportedCapability("stub"))
        }
    }

    #[test]
    fn registry_supports_multi_provider_and_env_coexistence() {
        let mut registry = BillingProviderRegistry::new();
        registry
            .register(Arc::new(StubProvider {
                id: BillingProviderId::Stripe,
                env: BillingEnvironment::Sandbox,
                tax_policy: TaxIdPolicy::Prohibited,
            }))
            .register(Arc::new(StubProvider {
                id: BillingProviderId::Stripe,
                env: BillingEnvironment::Live,
                tax_policy: TaxIdPolicy::Prohibited,
            }))
            .register(Arc::new(StubProvider {
                id: BillingProviderId::AbacatePay,
                env: BillingEnvironment::Sandbox,
                tax_policy: TaxIdPolicy::Optional,
            }));

        assert_eq!(registry.all().len(), 3);
        assert!(
            registry
                .get(BillingProviderId::Stripe, BillingEnvironment::Sandbox)
                .is_some()
        );
        assert!(
            registry
                .get(BillingProviderId::Stripe, BillingEnvironment::Live)
                .is_some()
        );
        assert!(
            registry
                .get(BillingProviderId::AbacatePay, BillingEnvironment::Sandbox)
                .is_some()
        );
        assert!(
            registry
                .get(BillingProviderId::Woovi, BillingEnvironment::Live)
                .is_none()
        );

        let debug = format!("{registry:?}");
        assert!(debug.contains("(\"stripe\", \"sandbox\")"), "{debug}");
        assert!(debug.contains("(\"stripe\", \"live\")"), "{debug}");
        assert!(debug.contains("(\"abacate_pay\", \"sandbox\")"), "{debug}");

        let caps_us = registry.capability_dtos(CountryCode::US);
        assert_eq!(caps_us.len(), 3);
        assert_eq!(caps_us[0].pix_tax_id_policy, TaxIdPolicy::Required);
        assert_eq!(caps_us[2].pix_tax_id_policy, TaxIdPolicy::Optional);

        let caps_br = registry.capability_dtos(CountryCode::BR);
        assert_eq!(caps_br[0].pix_tax_id_policy, TaxIdPolicy::Prohibited);
    }
}
