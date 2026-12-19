# SaaS Starter — Product specification

Status: initial agreed specification | 2026-12-19

## 1. Vision

An opinionated, configurable, source-owned starter kit for building full-stack SaaS products and internal tools with Laravel Rust. It should remove repetitive application setup without imposing a second framework, mandatory SaaS infrastructure, or a proprietary hosting service.

The initial implementation is Rust-first. The product specification is language-independent enough that a separate Laravel Go implementation could be built later. Supporting Go is not a requirement for v1.

This is a personal project, separate from Retize's service modernization initiatives.

## 2. Target experience

A developer generates a project, chooses a frontend, account model, optional modules and external providers, and receives a complete editable application with sensible defaults, tests, development tooling and deployment configuration. Additional modules can be installed after generation through the starter's CLI; no runtime loading of executable plugins is required.

Vue is the default frontend; React and Svelte are supported choices through Inertia. The generated product owns its source code. It can customize pages and business logic without being required to synchronize with the starter.

## 3. Agreed scope

| Area | Requirements | Selection |
|---|---|---|
| Core | Application shell, authentication, profiles, user settings, shared layouts, navigation, internationalization | Core |
| Account model | Personal accounts, organizations or both; organizations support memberships and invitations | Choose at generation |
| Authorization | Default owner/admin/member roles where relevant; product-defined roles and permissions; modules register permissions; code checks permissions, not role labels | Included, appropriate to account model |
| Billing | Provider-independent subscriptions/payments and entitlements, independently selectable Stripe, Polar.sh, AbacatePay and Woovi adapters; multiple providers may coexist | Optional |
| External integrations | OAuth connection flows, encrypted credentials, scopes, token refresh and revocation; provider-specific connection adapters | Optional |
| Experimentation | Release gates, percentage rollouts, stable variant assignment, A/B testing, exposure and product-defined conversion events and basic results | Optional |
| Administration | Separate platform administrator area to manage users, tenants, subscriptions, feature flags and background jobs as available | Optional |
| Notifications | In-app center, read/unread state, real-time updates, per-user category/channel preferences, extensible external delivery channels | Included foundation; external channels optional |
| Audit | Extensible event registration and administrative/security action history; accessible to platform administrators initially | Included in administrative capability |
| API and MCP | Optional scoped access, authentication, API keys where appropriate, rate limiting and infrastructure to expose product capabilities | Optional |
| Storage | Provider-independent uploads/storage infrastructure: local, GCS and S3-compatible options; use native Laravel storage when feasible | Configurable |
| Privacy | Account deletion and personal data export; configurable retention; module participation in export, deletion or anonymization; consent support where feasible | Foundation, subject to feasibility |
| Frontend | Vue, Svelte or React; shared logical component/page contracts, existing component library, customizable UI | Choose at generation |

Selection means the product may omit optional capabilities entirely. It does not require every choice to be represented by a separate physical crate or CLI switch. Detailed module granularity will emerge during implementation.

### Authentication

Desired initial capabilities: email/password, social login, email magic links, passkeys (WebAuthn), MFA, verification, password reset and session management. Prefer native or mature libraries rather than homegrown cryptographic protocols. Enterprise SSO (OIDC/SAML) is a lower-priority future capability. Authentication methods must be configurable to suit the application.

Social login is identity authentication. External integrations are separate: a personal account or tenant may connect an external account for API access without using it as a sign-in identity.

### Billing

Developers can select any combination of Stripe, Polar.sh, AbacatePay and Woovi. A product may use different providers in different markets or contexts. Provider selection cannot grant access by itself: entitlement decisions are driven by verified billing state and product policy. Implement provider capabilities explicitly; workflows must not assume identical subscription, currency, checkout or cancellation semantics.

Public documentation:
- Stripe: https://docs.stripe.com/
- Polar: https://polar.sh/docs
- AbacatePay: https://docs.abacatepay.com/
- Woovi: https://developers.woovi.com/

Billing-model details remain open. Free plans, one-time payments, recurring subscriptions, trials, metered billing and prepaid credits were discussed; their exact initial coverage was not finalized. Start with the smallest model needed to validate a real product and document limitations. The billing domain must accommodate provider-specific payer and tax metadata (for example, CPF/CNPJ and phone required by Brazilian Pix providers such as AbacatePay and Woovi) without hardcoding regional fields into the core user identity model.

### Notifications

In-app is the native experience. External notification channels (e.g. Web Push, email, Discord or Slack) implement an extensible delivery interface. No external channel is mandatory at launch; email notifications specifically are not a day-zero requirement. Authentication email remains a separate transactional requirement for the selected authentication flows.

### Internationalization and storage

Include translation infrastructure, localized dates/numbers/currencies and user time zones. The initial translation catalog can be English; support for additional locales should not require architectural changes. GCS is an important first-class storage choice, not an afterthought behind S3. Validate available native/custom drivers.

## 4. Distinct controls

- Entitlements: what a tenant or account is entitled to use.
- Authorization: what the authenticated actor may do.
- Release gates: whether functionality is released to a scope.
- Experiment assignment: which variant a subject receives; separately track actual exposure and outcomes.

These are independent, even when evaluated together in a product. RBAC is not a replacement for feature flags or billing entitlements.

## 5. Explicitly deferred

- Generic multi-provider AI SDK, AI gateway, chat and agent features.
- Outgoing customer-facing webhook subscription and delivery system. Incoming provider webhooks remain required where appropriate.
- Generic quota/usage metering and credits infrastructure, pending real product needs.
- Enterprise SSO and tenant-facing visual role management.
- Product-specific external API client functionality, onboarding flows and analytics beyond the agreed experimentation scope.
- Laravel Go implementation, runtime plugins and independently deployed microfrontends.

Do not add functionality solely because another starter kit includes it.

## 6. Success criteria

- A developer can generate a usable application with chosen modules, frontend and payment adapters, or a lean internal tool without billing.
- Installed modules integrate into a common shell and enforce server-side tenant and permission boundaries.
- A module can be installed later without overwriting unrelated customized code.
- Frontend choice changes UI implementations, not business logic.
- Existing framework and community-package functionality is reused wherever reliable.
- A generated app builds, passes meaningful tests, runs locally and can be deployed without Laravel Cloud or Vercel.
- The developer can inspect, modify, remove or extend generated code and safely update versioned dependencies.
