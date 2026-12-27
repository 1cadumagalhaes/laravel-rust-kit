//! Kit-managed product metadata.
//!
//! `kit-cli new` renders this file from the answers given at generation time.
//! Do not read these values from the environment: they are compiled in
//! so a deployment cannot silently disagree with the generated code about the
//! account mode or the billing providers.

use kit_core::billing::BillingProviderId;
use kit_core::mail::AuthMailDriver;
use kit_core::tenancy::AccountMode;

/// The application's display name.
pub const APP_NAME: &str = "Kit App";

/// The frontend shell compiled into this application (`vue`, `react`, or `svelte`).
pub const FRONTEND: &str = "vue";

/// The account shapes this application allows.
pub const ACCOUNT_MODE: AccountMode = AccountMode::Both;

/// The driver transactional auth mail goes through.
pub const MAIL_DRIVER: AuthMailDriver = AuthMailDriver::Log;

/// The billing providers compiled into this application.
pub const BILLING_PROVIDERS: &[BillingProviderId] = &[];

/// The locale served when the request names none.
pub const DEFAULT_LOCALE: &str = "en";

/// The timezone used to render dates when the request names none.
pub const DEFAULT_TIMEZONE: &str = "UTC";
