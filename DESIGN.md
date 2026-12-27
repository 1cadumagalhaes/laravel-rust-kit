# Design Contract

Durable visual, interaction, and copy decisions for the web interface. Implementation structure and component paths live in code, not in this document.

## Visual Direction

- **Public guest checkout — Split Vitrine + Balcão** (Gumroad / Stripe Checkout anchor): a calm, trustworthy two-zone stage where a flat tonal vitrine displays what the visitor receives alongside a generous, distraction-free conversion corridor for pricing and delivery details.
- **Admin email editor — Split Studio** (Resend / Postmark anchor): a full-width two-pane authoring workspace pairing structured template controls and variable insertion with a live rendered preview pane (HTML and plain text) so edits are verified in context before saving or sending tests.

## Foundations

- **Color tokens:** use semantic theme tokens only (`background`, `card`, `muted`, `foreground`, `muted-foreground`, `primary`, `border`, `input`, `ring`, `success`, `warning`, `destructive`, `info`) with separate light and dark palettes. Never hardcode raw palette names in interface markup.
- **Contrast:** maintain WCAG 2.2 AA contrast against painted surfaces — at least `4.5:1` for body text and `3:1` for large text, focus rings, and interactive control boundaries. Pair state colors with text, icons, or shape; never signal state by color alone.
- **Typography:** `Instrument Sans` for interface copy, controls, labels, and tabular values; `Instrument Serif` (weight `400`, never faux-bold) when the editorial heading axis is active. Apply `tabular-nums` to all monetary amounts, live totals, presets, counters, references, and timestamps.
- **Elevation and surfaces:** flat tonal fills and crisp `1px` borders define hierarchy. Resting cards, vitrines, receipts, and selector tiles carry zero drop shadows. Reserve subtle elevation strictly for transient overlays and popovers.
- **Radii:** keep nested corner radii concentric (`inner = max(0, outer - padding - border)`), stepping from outer containers down to inner panels and controls.
- **Iconography:** Lucide outline icons matching the active theme stroke weight, sized optically to adjacent text and aligned to the baseline.
- **Motion:** name explicit CSS properties in transitions (`border-color`, `background-color`, `color`, `opacity`) — never `transition: all`. Gate hover styling inside `@media (hover: hover)` and honor `prefers-reduced-motion: reduce`.

## Component Decisions

- **Option selection:** use visible segmented toggle pills (`aria-pressed`) instead of `<select>` whenever a group has five or fewer choices (prices, providers, payment methods, short mode switches). Fall back to native `<select>` only when there are more than five options.
- **Native semantics first:** `<button>` for actions, `<a>` for navigation, `<label for>` bound to every input, `<dl>` for receipts and metadata lists, and `<input type="checkbox">` for binary consent.
- **Hit targets:** minimum `40px` height on desktop and `44px` on touch viewports with clear spacing between neighboring targets and zero overlap.
- **Focus and validation:** keep `:focus-visible` ring styling visible on every interactive element. Give every field a visible label, appropriate `type`/`inputmode`/`autocomplete`, `aria-invalid="true"`, and `aria-describedby` error wiring. On failed submit, move focus to the first invalid field.
- **Primary actions:** solid flat `primary` fill, full width inside conversion corridors, showing the dynamic total in `tabular-nums` and an inline spinner + disabled state while submitting.
- **Free vs. paid parity:** treat free (`0`) pricing as a first-class option alongside paid presets. When a paid amount is entered without a configured payment provider and a free tier is permitted, provide a calm warning notice containing a direct one-click switch to the free amount so visitors are never dead-ended.
- **Receipts and outcomes:** render post-checkout grant summaries and inline payment codes (such as PIX copy-and-paste) on the same flat bordered receipt surface with copy buttons, explicit status badges (icon + label), and clear recovery or exit links.
- **Empty, loading, and error states:** state clearly what happened and offer a concrete next action (switch to free, retry, contact support, or return home).
- **Rich previews:** never inject untrusted markup through DOM HTML sinks in checkout or template previews.

## Layout and Navigation

- **Public guest checkout:** centered container up to `6xl` with an asymmetric 12-column desktop split — left 5 columns for the flat vitrine (miniature workspace preview crafted strictly from semantic tokens, plan details, feature checklist, live receipt footer, and trust strip) and right 7 columns for the conversion corridor (plan selector when multiple plans exist, price pills, hero amount input, free/paid state notice, email/name/consent fields, and primary submit button).
- **Mobile checkout (`<lg`, down to `375px`):** collapse the vitrine into a compact expandable summary bar at the top showing plan name, live total, and toggle control so the amount input and e-mail field remain immediately visible above the fold.
- **Admin email editor:** full-width split studio keeping template selection, subject/body fields, and allowed variable chips on one side and live rendered HTML/plain-text preview plus test sending on the other, stacking cleanly on narrow screens.
- **Viewport overscroll and pull-to-refresh:** keep `<meta name="theme-color">` and root document background synchronized live with the active theme preset and color scheme on both application and landing pages. On touch viewports, reveal a collapsed-at-rest tonal pull-to-refresh strip using semantic tokens and soft SPA reload so dark and custom themes never flash white.
- **Application sidebar navigation:** group routes into four ordered categories — Core (pinned open), Workspace (collapsible, open by default), Account and Administration (collapsible, closed by default and auto-expanded when active) — with Support pinned in the bottom utility area. Support a persisted desktop icon-only rail (`68px` ↔ `256px`, `Ctrl/Cmd + \`) with Portal tooltips and side-opening compact account/user menus.
- **Wide workspace containers:** default standard forms to a comfortable reading column (`5xl`), widen multi-column pricing grids (`6xl`), and let split authoring studios expand to full workspace width so side-by-side panes and control bars breathe without orphan wrapping.
- **Focused guest checkout chrome:** hide navigation exits (sign-in, registration, dashboard, and extra footer links) during public checkout, keeping brand identity, a secure lock badge, locale/theme controls, and legal-only footer links. Show a concise lock click trigger beneath the submit button on both desktop and mobile, and collapse optional name input behind a one-click trigger on free grants.
- **In-app billing and expansion flow:** share a four-tab horizontal sub-navigation ordered by revenue priority (Plans, Subscription, Payments, Overview) across all billing screens. Structure plan selection with Good-Better-Best emphasis, billing-cycle toggle with savings badge, pill-based checkout controls, collapsible signed-in recipient summary, loss-aversion cancellation dialog with retention alternatives and optional feedback, directional empty states, and a calm dismissible sidebar expansion cue for unpaid workspaces.

## Voice

- **Languages:** Brazilian Portuguese using `você` (never `tu`) and concise natural English, with full key parity and zero duplicate or colliding keys.
- **Tone:** direct, honest, and calm. State pricing, currency, delivery timing, and card requirements transparently (*"Sem cartão para R$ 0,00 · Entrega imediata · Sem cobranças ocultas"*).
- **Microcopy:** lead with the action or fact, keep labels brief, and avoid marketing filler or urgency gimmicks.

## Non-Goals

- No `"1." / "2."` numbered step headings in checkout flows.
- No uppercase pill eyebrows floating above page titles.
- No gradient buttons, glowing accents, or decorative background blobs.
- No icon-in-tinted-circle feature tiles.
- No grey placeholder lorem bars or decorative fake charts inside previews.
- No resting drop shadows on cards, vitrines, or receipt containers.
- No `transition: all`, raw palette utility classes, or unsafe HTML injection sinks.
