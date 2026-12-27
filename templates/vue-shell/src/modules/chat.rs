//! Built-in workspace assistant and support chat module.
//!
//! This source-owned module provides private per-user conversations inside the
//! active tenant account, dual modes (`assistant` and `support`), SSE token
//! streaming over `laravel::http::sse::EventStream`, feedback ratings, and a
//! pluggable [`ChatResponder`] trait registered through
//! [`ChatResponderRegistry`].
//!
//! The default [`WorkspaceChatResponder`] requires no external API keys. It
//! gathers live context from optional tables (`projects`,
//! `billing_subscriptions`, `billing_payments`, `notifications`, and
//! `feature_flags`) using a dedicated `with_tenant_tx` per optional tenant
//! table so missing optional modules never abort a shared PostgreSQL
//! transaction with `25P02`.
//!
//! Every query against `chat_conversations` and `chat_messages` runs inside
//! `kit_core::tenancy::with_tenant_tx` **and** explicitly filters by both
//! `account_id` and `user_id`, so members within the same organization cannot
//! access or mutate another member's private threads.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use kit_core::inertia::NavItemDto;
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{
    NavigationRegistry, NavigationRegistryExt, PageContractDef, PageContractRegistryExt,
};
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId, with_tenant_tx};
use laravel::container::Registrar;
use laravel::db;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::sse::{Event, EventStream};
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode, header};
use laravel::routing::{Params, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// Module identifier for chat.
pub const MODULE_ID: &str = "chat";
/// Inertia component rendered by `GET /chat`.
pub const COMPONENT_INDEX: &str = "Chat/Index";
/// Permission required to access chat routes.
pub const PERMISSION_READ: &str = "account.read";
/// Permission required to query and display billing metrics in chat replies.
const PERMISSION_BILLING_READ: &str = "billing.read";
/// Route prefix for chat pages and endpoints.
pub const ROUTE_PREFIX: &str = "/chat";

const SUPPORT_NAV_ID: &str = "chat-support";
/// Route used by the sidebar shortcut that opens chat in support mode.
pub const SUPPORT_ROUTE: &str = "/chat?mode=support";

const MODE_ASSISTANT: &str = "assistant";
const MODE_SUPPORT: &str = "support";
const STATUS_OPEN: &str = "open";
const STATUS_RESOLVED: &str = "resolved";
const STATUS_ARCHIVED: &str = "archived";

const MAX_TITLE_CHARS: usize = 120;
const AUTO_TITLE_MAX_CHARS: usize = 64;
const MAX_PROMPT_CHARS: usize = 4000;
const MAX_STORED_CONTENT_CHARS: usize = 12000;
const CONVERSATIONS_LIMIT: i64 = 100;
const MESSAGES_LIMIT: i64 = 500;
const SSE_CHUNK_CHARS: usize = 16;
const SSE_DELAY_MS: u64 = 18;

const DEFAULT_TITLE_ASSISTANT_EN: &str = "New chat";
const DEFAULT_TITLE_ASSISTANT_PT: &str = "Nova conversa";
const DEFAULT_TITLE_SUPPORT_EN: &str = "Support request";
const DEFAULT_TITLE_SUPPORT_PT: &str = "Chamado de suporte";

/// Boxed future returned by [`ChatResponder::respond`].
pub type ChatResponderFuture<'a> = Pin<Box<dyn Future<Output = ChatReply> + Send + 'a>>;

/// Registers the chat module, navigation entries, page contract, and default
/// [`ChatResponderRegistry`].
#[derive(Debug, Default, Clone, Copy)]
pub struct ChatServiceProvider;

impl ServiceProvider for ChatServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn register(&self, app: &mut Registrar) {
        register_navigation(app.navigation());
        app.page_contracts().register(PageContractDef::new(
            COMPONENT_INDEX,
            "ChatIndexPageProps",
            MODULE_ID,
        ));
        app.instance(ChatResponderRegistry::new(default_chat_responder_from_env()));
    }
}

/// Registers the chat navigation entries: the main `Chat` link and the
/// `Support` shortcut that opens chat already in support mode.
fn register_navigation(navigation: &mut NavigationRegistry) {
    navigation.register(NavItemDto::new(
        MODULE_ID,
        MODULE_ID,
        "Chat",
        ROUTE_PREFIX,
        "message-square",
        Some(PERMISSION_READ.to_owned()),
        15,
    ));
    navigation.register(NavItemDto::new(
        SUPPORT_NAV_ID,
        MODULE_ID,
        "Support",
        SUPPORT_ROUTE,
        "life-buoy",
        Some(PERMISSION_READ.to_owned()),
        16,
    ));
}

/// Safe relative action link attached to an assistant/support message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatActionLinkDto {
    /// Human-readable label shown on the link chip.
    pub label: String,
    /// Relative application path starting with a single `/`.
    pub href: String,
}

/// Structured metadata stored in `chat_messages.metadata`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageMetadataDto {
    /// Mode active when the message was produced (`assistant` or `support`).
    #[serde(default)]
    pub mode: Option<String>,
    /// Optional module tables consulted while composing the reply.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Sanitized relative navigation links.
    #[serde(default)]
    pub action_links: Vec<ChatActionLinkDto>,
    /// Deterministic support ticket reference (`SUP-XXXXXX`) in support mode.
    #[serde(default)]
    pub ticket_ref: Option<String>,
    /// Optional user feedback rating (`up` or `down`).
    #[serde(default)]
    pub feedback: Option<String>,
}

/// Conversation summary DTO returned to Inertia and JSON clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatConversationDto {
    /// Conversation identifier (UUIDv7 string).
    pub id: String,
    /// Owning account identifier.
    pub account_id: String,
    /// Owning user identifier.
    pub user_id: String,
    /// Conversation display title.
    pub title: String,
    /// Active mode (`assistant` or `support`).
    pub mode: String,
    /// Thread status (`open`, `resolved`, or `archived`).
    pub status: String,
    /// Whether the conversation is pinned to the top of the user's list.
    pub pinned: bool,
    /// Total number of messages in the conversation.
    pub message_count: i64,
    /// Single-line preview of the most recent message, if any.
    pub last_message_preview: Option<String>,
    /// Creation timestamp (RFC 3339 UTC).
    pub created_at: String,
    /// Last update timestamp (RFC 3339 UTC).
    pub updated_at: String,
}

/// Single chat message DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageDto {
    /// Message identifier (UUIDv7 string).
    pub id: String,
    /// Parent conversation identifier.
    pub conversation_id: String,
    /// Sender role (`user`, `assistant`, or `system`).
    pub role: String,
    /// Message markdown/text content.
    pub content: String,
    /// Parsed metadata payload.
    pub metadata: ChatMessageMetadataDto,
    /// Creation timestamp (RFC 3339 UTC).
    pub created_at: String,
}

/// Localized starter prompt chip for assistant and support modes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSuggestionDto {
    /// Stable suggestion identifier.
    pub id: String,
    /// Target mode (`assistant` or `support`).
    pub mode: String,
    /// Short chip label.
    pub label: String,
    /// Full prompt inserted when clicked.
    pub prompt: String,
}

/// Props for the `Chat/Index` Inertia page and JSON endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatIndexPageProps {
    /// User's conversations in the active account, pinned and newest first.
    pub conversations: Vec<ChatConversationDto>,
    /// Selected conversation, if any.
    pub active_conversation: Option<ChatConversationDto>,
    /// Messages belonging to `active_conversation`, oldest first.
    pub messages: Vec<ChatMessageDto>,
    /// Localized starter prompt suggestions.
    pub suggestions: Vec<ChatSuggestionDto>,
    /// Default mode selected in the UI (`assistant` or `support`).
    pub default_mode: String,
    /// Name of the active [`ChatResponder`] implementation.
    pub responder_name: String,
}

/// Input passed to a [`ChatResponder`] when generating a reply.
#[derive(Debug, Clone)]
pub struct ChatReplyContext {
    /// Active tenant account ID.
    pub account_id: AccountId,
    /// Authenticated user ID.
    pub user_id: UserId,
    /// Conversation UUID.
    pub conversation_id: uuid::Uuid,
    /// Mode for this turn (`assistant` or `support`).
    pub mode: String,
    /// Resolved response locale (`pt-BR` or `en`).
    pub locale: String,
    /// Trimmed user prompt.
    pub prompt: String,
    /// Whether the request actor is authenticated.
    pub is_authenticated: bool,
    /// Whether the request actor holds `billing.read`.
    pub can_read_billing: bool,
}

/// Output produced by a [`ChatResponder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatReply {
    /// Markdown response body.
    pub content: String,
    /// Names of data sources consulted while building the reply.
    pub sources: Vec<String>,
    /// Relative links suggested to the user (sanitized before persisting).
    pub action_links: Vec<ChatActionLinkDto>,
    /// Optional deterministic support reference (`SUP-XXXXXX`).
    pub ticket_ref: Option<String>,
}

/// Pluggable responder backend for generating chat replies.
///
/// Applications can swap the default [`WorkspaceChatResponder`] by registering
/// a different [`ChatResponderRegistry`] instance in the container.
pub trait ChatResponder: Send + Sync + fmt::Debug {
    /// Human-readable identifier exposed via `responderName`.
    fn name(&self) -> &'static str;

    /// Generate a reply for the given conversation turn.
    fn respond<'a>(&'a self, ctx: &'a ChatReplyContext) -> ChatResponderFuture<'a>;
}

/// Container-registered holder for the active [`ChatResponder`].
#[derive(Clone, Debug)]
pub struct ChatResponderRegistry {
    responder: Arc<dyn ChatResponder>,
}

impl ChatResponderRegistry {
    /// Wrap a responder implementation for container registration.
    #[must_use]
    pub fn new(responder: Arc<dyn ChatResponder>) -> Self {
        Self { responder }
    }

    /// Borrow the active responder.
    #[must_use]
    pub fn responder(&self) -> &dyn ChatResponder {
        self.responder.as_ref()
    }

    /// Return the active responder's name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.responder.name()
    }
}

/// Zero-key built-in responder backed by live tenant-scoped workspace data.
#[derive(Debug, Default, Clone, Copy)]
pub struct WorkspaceChatResponder;

impl ChatResponder for WorkspaceChatResponder {
    fn name(&self) -> &'static str {
        "WorkspaceChatResponder"
    }

    fn respond<'a>(&'a self, ctx: &'a ChatReplyContext) -> ChatResponderFuture<'a> {
        Box::pin(async move {
            let snapshot = gather_workspace_snapshot(ctx).await;
            let is_pt = is_pt_locale(&ctx.locale);

            if ctx.mode == MODE_SUPPORT {
                build_support_reply(ctx, &snapshot, is_pt)
            } else {
                build_assistant_reply(ctx, &snapshot, is_pt)
            }
        })
    }
}

/// Environment flag that opts into the AI-backed responder (`false` by default).
const AI_CHAT_ENABLED_ENV: &str = "AI_CHAT_ENABLED";
/// Optional provider name for [`LaravelAiChatResponder`], such as `openai`.
const AI_PROVIDER_ENV: &str = "AI_PROVIDER";
/// Optional model id for [`LaravelAiChatResponder`].
const AI_MODEL_ENV: &str = "AI_MODEL";
/// Prior conversation turns replayed to the provider, newest kept.
#[cfg(feature = "ai")]
const AI_HISTORY_LIMIT: usize = 20;
#[cfg(feature = "ai")]
const ROLE_USER: &str = "user";
#[cfg(feature = "ai")]
const ROLE_ASSISTANT: &str = "assistant";

/// Opt-in responder that answers through `laravel::ai` when available.
///
/// [`default_chat_responder_from_env`] only selects it when `AI_CHAT_ENABLED`
/// is truthy *and* the application was built with `--features ai`. Every other
/// path — the flag left off, a binary without the feature, a provider error, or
/// an empty completion — degrades to [`WorkspaceChatResponder`], so the chat
/// page keeps working with zero API keys.
#[derive(Debug, Default, Clone)]
// `provider`/`model` are only read on the feature-gated AI path.
#[cfg_attr(not(feature = "ai"), allow(dead_code))]
pub struct LaravelAiChatResponder {
    fallback: WorkspaceChatResponder,
    provider: Option<String>,
    model: Option<String>,
}

impl LaravelAiChatResponder {
    /// Build the responder from `AI_PROVIDER`/`AI_MODEL`, trimming blanks to
    /// `None` so an empty variable never reaches the provider call.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            fallback: WorkspaceChatResponder,
            provider: trimmed_env(AI_PROVIDER_ENV),
            model: trimmed_env(AI_MODEL_ENV),
        }
    }

    /// Keep an AI reply, or report `None` so the caller falls back.
    ///
    /// Provider failures and empty completions are logged without the API key
    /// or prompt, and never propagate as an `unimplemented`/panic path.
    #[cfg(feature = "ai")]
    fn accept_ai_reply(outcome: laravel::Result<Option<ChatReply>>) -> Option<ChatReply> {
        match outcome {
            Ok(Some(reply)) => Some(reply),
            Ok(None) => {
                tracing::warn!(
                    "chat: ai responder produced an empty reply; answering with WorkspaceChatResponder"
                );
                None
            }
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    "chat: ai responder call failed; answering with WorkspaceChatResponder"
                );
                None
            }
        }
    }

    /// Ask the configured provider, reusing the same tenant snapshot and
    /// history the zero-key responder reads.
    #[cfg(feature = "ai")]
    async fn complete_with_ai(&self, ctx: &ChatReplyContext) -> laravel::Result<Option<ChatReply>> {
        let snapshot = gather_workspace_snapshot(ctx).await;
        let is_pt = is_pt_locale(&ctx.locale);

        let mut request = laravel::ai::agent(ai_system_instructions(ctx, &snapshot, is_pt));
        if let Some(provider) = self.provider.as_deref() {
            request = request.provider(provider);
        }
        if let Some(model) = self.model.as_deref() {
            request = request.model(model);
        }
        let history = ai_history_messages(ctx).await?;
        if !history.is_empty() {
            request = request.messages(history);
        }

        let response = request.prompt(ctx.prompt.clone()).await?;
        let content = response.output.trim().to_owned();
        if content.is_empty() {
            return Ok(None);
        }

        Ok(Some(ChatReply {
            content,
            sources: snapshot.sources.clone(),
            action_links: Vec::new(),
            ticket_ref: (ctx.mode == MODE_SUPPORT).then(|| format_ticket_ref(ctx.conversation_id)),
        }))
    }
}

impl ChatResponder for LaravelAiChatResponder {
    fn name(&self) -> &'static str {
        "LaravelAiChatResponder"
    }

    fn respond<'a>(&'a self, ctx: &'a ChatReplyContext) -> ChatResponderFuture<'a> {
        Box::pin(async move {
            #[cfg(feature = "ai")]
            if let Some(reply) = Self::accept_ai_reply(self.complete_with_ai(ctx).await) {
                return reply;
            }

            #[cfg(not(feature = "ai"))]
            tracing::warn!(
                "chat: built without `--features ai`; answering with WorkspaceChatResponder"
            );

            self.fallback.respond(ctx).await
        })
    }
}

/// Read an optional environment variable, mapping blank values to `None`.
fn trimmed_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Whether an `AI_CHAT_ENABLED` value opts into the AI responder.
fn parse_ai_chat_enabled(raw: Option<&str>) -> bool {
    raw.map(str::trim)
        .is_some_and(|value| value.eq_ignore_ascii_case("1") || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("yes"))
}

/// Select the default responder from `AI_CHAT_ENABLED`.
///
/// Default builds never pull `laravel-rust/ai`: a truthy flag on a binary
/// without the feature logs a hint and keeps [`WorkspaceChatResponder`].
#[must_use]
pub fn default_chat_responder_from_env() -> Arc<dyn ChatResponder> {
    build_default_chat_responder(std::env::var(AI_CHAT_ENABLED_ENV).ok().as_deref())
}

/// Pick the responder for an explicit `AI_CHAT_ENABLED` value.
fn build_default_chat_responder(raw: Option<&str>) -> Arc<dyn ChatResponder> {
    if !parse_ai_chat_enabled(raw) {
        return Arc::new(WorkspaceChatResponder);
    }

    if cfg!(feature = "ai") {
        Arc::new(LaravelAiChatResponder::from_env())
    } else {
        tracing::warn!(
            "chat: AI_CHAT_ENABLED is set but this build lacks the `ai` feature; using WorkspaceChatResponder"
        );
        Arc::new(WorkspaceChatResponder)
    }
}

#[derive(Debug, Clone, db::FromRow)]
struct ConversationRow {
    id: String,
    account_id: String,
    user_id: String,
    title: String,
    mode: String,
    status: String,
    pinned: bool,
    message_count: i64,
    last_message_preview: Option<String>,
    created_at: String,
    updated_at: String,
}

impl From<ConversationRow> for ChatConversationDto {
    fn from(row: ConversationRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            user_id: row.user_id,
            title: row.title,
            mode: row.mode,
            status: row.status,
            pinned: row.pinned,
            message_count: row.message_count.max(0),
            last_message_preview: row.last_message_preview,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Clone, db::FromRow)]
struct MessageRow {
    id: String,
    conversation_id: String,
    role: String,
    content: String,
    metadata: String,
    created_at: String,
}

impl From<MessageRow> for ChatMessageDto {
    fn from(row: MessageRow) -> Self {
        let mut metadata =
            serde_json::from_str::<ChatMessageMetadataDto>(&row.metadata).unwrap_or_default();
        metadata.action_links = sanitize_action_links(metadata.action_links);
        Self {
            id: row.id,
            conversation_id: row.conversation_id,
            role: row.role,
            content: row.content,
            metadata,
            created_at: row.created_at,
        }
    }
}

#[derive(Debug, Clone, db::FromRow)]
struct ProjectCountRow {
    active_count: i64,
    total_count: i64,
}

#[derive(Debug, Clone, db::FromRow)]
struct RecentProjectRow {
    name: String,
    status: String,
}

#[derive(Debug, Clone, db::FromRow)]
struct BillingMrrRow {
    mrr_minor: i64,
    active_count: i64,
    currency: String,
}

#[derive(Debug, Clone, db::FromRow)]
struct BillingPaymentsRow {
    net_minor: i64,
    payments_count: i64,
    currency: String,
}

#[derive(Debug, Clone, db::FromRow)]
struct FlagKeyRow {
    flag_key: String,
}

#[derive(Debug, Default)]
struct ProjectsSnapshot {
    active_count: i64,
    total_count: i64,
    recent: Vec<(String, String)>,
}

#[derive(Debug)]
struct BillingMrrSnapshot {
    mrr_minor: i64,
    active_count: i64,
    currency: String,
}

#[derive(Debug)]
struct BillingPaymentsSnapshot {
    net_minor: i64,
    payments_count: i64,
    currency: String,
}

#[derive(Debug, Default)]
struct WorkspaceSnapshot {
    projects: Option<ProjectsSnapshot>,
    billing_mrr: Option<BillingMrrSnapshot>,
    billing_payments: Option<BillingPaymentsSnapshot>,
    unread_notifications: Option<i64>,
    enabled_flags: Option<Vec<String>>,
    sources: Vec<String>,
}

/// Register the chat routes inside the authenticated/tenant-resolved `web`
/// group.
pub fn register_web_routes(route: &mut Router) {
    route.get(ROUTE_PREFIX, index_page);
    route.get(&format!("{ROUTE_PREFIX}/conversations"), list_conversations);
    route.post(
        &format!("{ROUTE_PREFIX}/conversations"),
        create_conversation,
    );
    route.get(
        &format!("{ROUTE_PREFIX}/conversations/{{id}}/messages"),
        get_conversation_messages,
    );
    route.patch(
        &format!("{ROUTE_PREFIX}/conversations/{{id}}"),
        patch_conversation,
    );
    route.delete(
        &format!("{ROUTE_PREFIX}/conversations/{{id}}"),
        delete_conversation,
    );
    route.post(
        &format!("{ROUTE_PREFIX}/conversations/{{id}}/messages"),
        post_message,
    );
    route.post(
        &format!("{ROUTE_PREFIX}/messages/{{id}}/feedback"),
        post_feedback,
    );
}

struct RouteContext {
    account_id: AccountId,
    user_id: UserId,
    locale: String,
    is_authenticated: bool,
    can_read_billing: bool,
}

/// Fail closed on a missing/unauthenticated actor (`401`) or a missing,
/// mismatched, or unauthorized tenant (`403`).
fn require_context(request: &Request) -> Result<RouteContext, Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    if !actor.is_authenticated() {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    }
    let Some(user_id) = actor.user_id else {
        return Err(error_json(
            StatusCode::UNAUTHORIZED,
            "authentication required",
        ));
    };
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "active account required"));
    };
    if tenant.user_id != user_id {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if actor.active_account_id != Some(tenant.account_id) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if !actor.has_permission(PERMISSION_READ) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }

    Ok(RouteContext {
        account_id: tenant.account_id,
        user_id,
        locale: resolve_locale(actor, request),
        is_authenticated: actor.is_authenticated(),
        can_read_billing: actor.has_permission(PERMISSION_BILLING_READ),
    })
}

async fn resolve_responder_registry() -> ChatResponderRegistry {
    match laravel::resolve::<ChatResponderRegistry>().await {
        Ok(registry) => (*registry).clone(),
        Err(_) => ChatResponderRegistry::new(Arc::new(WorkspaceChatResponder)),
    }
}

/// Picks the conversation the page opens when no explicit conversation was
/// requested: the newest conversation in `default_mode`, or `None`.
fn select_default_conversation(
    conversations: &[ChatConversationDto],
    default_mode: &str,
) -> Option<ChatConversationDto> {
    conversations
        .iter()
        .find(|conv| conv.mode == default_mode)
        .cloned()
}

async fn index_page(request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };

    let query = request.uri().query();
    let requested_conv =
        query_param(query, "conversation").and_then(|raw| uuid::Uuid::parse_str(raw).ok());
    let default_mode = match query_param(query, "mode") {
        Some(MODE_SUPPORT) => MODE_SUPPORT.to_owned(),
        _ => MODE_ASSISTANT.to_owned(),
    };

    let conversations = match fetch_conversations(context.account_id, context.user_id).await {
        Ok(rows) => rows,
        Err(error) => return internal_error(&error),
    };

    let active_conversation = match requested_conv {
        Some(conv_id) => {
            match fetch_conversation_by_id(context.account_id, context.user_id, conv_id).await {
                Ok(Some(conv)) => Some(conv),
                Ok(None) => select_default_conversation(&conversations, &default_mode),
                Err(error) => return internal_error(&error),
            }
        }
        None => select_default_conversation(&conversations, &default_mode),
    };

    let messages = match &active_conversation {
        Some(conv) => match uuid::Uuid::parse_str(&conv.id) {
            Ok(conv_id) => match fetch_messages(context.account_id, context.user_id, conv_id).await
            {
                Ok(rows) => rows,
                Err(error) => return internal_error(&error),
            },
            Err(_) => Vec::new(),
        },
        None => Vec::new(),
    };

    let registry = resolve_responder_registry().await;
    let props = ChatIndexPageProps {
        conversations,
        active_conversation,
        messages,
        suggestions: build_suggestions(&context.locale),
        default_mode,
        responder_name: registry.name().to_owned(),
    };

    if request.wants_json() && !is_inertia_request(&request) {
        Json(props).into_response()
    } else {
        laravel::inertia::render(COMPONENT_INDEX, props).into_response()
    }
}

async fn list_conversations(request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };

    match fetch_conversations(context.account_id, context.user_id).await {
        Ok(conversations) => Json(json!({
            "conversations": conversations,
            "suggestions": build_suggestions(&context.locale),
        }))
        .into_response(),
        Err(error) => internal_error(&error),
    }
}

async fn create_conversation(request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };

    let mode = match parse_optional_mode(&input) {
        Ok(Some(mode)) => mode,
        Ok(None) => MODE_ASSISTANT.to_owned(),
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };

    let title = match parse_create_title(&input, &mode, &context.locale) {
        Ok(title) => title,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };

    match insert_conversation(context.account_id, context.user_id, title, mode).await {
        Ok(conversation) => {
            if is_inertia_request(&request) {
                inertia_redirect(&format!("{ROUTE_PREFIX}?conversation={}", conversation.id))
            } else {
                Json(json!({ "conversation": conversation }))
                    .into_response()
                    .with_status(StatusCode::CREATED)
            }
        }
        Err(error) => internal_error(&error),
    }
}

async fn get_conversation_messages(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(conv_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid conversation id");
    };

    let conversation =
        match fetch_conversation_by_id(context.account_id, context.user_id, conv_id).await {
            Ok(Some(conv)) => conv,
            Ok(None) => return error_json(StatusCode::NOT_FOUND, "conversation not found"),
            Err(error) => return internal_error(&error),
        };

    match fetch_messages(context.account_id, context.user_id, conv_id).await {
        Ok(messages) => Json(json!({
            "conversation": conversation,
            "messages": messages,
        }))
        .into_response(),
        Err(error) => internal_error(&error),
    }
}

async fn patch_conversation(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(conv_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid conversation id");
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };

    let patch = match parse_conversation_patch(&input) {
        Ok(patch) => patch,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };

    match update_conversation(context.account_id, context.user_id, conv_id, patch).await {
        Ok(Some(conversation)) => Json(json!({ "conversation": conversation })).into_response(),
        Ok(None) => error_json(StatusCode::NOT_FOUND, "conversation not found"),
        Err(error) => internal_error(&error),
    }
}

async fn delete_conversation(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(conv_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid conversation id");
    };

    match delete_conversation_by_id(context.account_id, context.user_id, conv_id).await {
        Ok(true) => {
            if is_inertia_request(&request) {
                inertia_redirect(ROUTE_PREFIX)
            } else {
                Json(json!({ "deleted": true, "id": id })).into_response()
            }
        }
        Ok(false) => error_json(StatusCode::NOT_FOUND, "conversation not found"),
        Err(error) => internal_error(&error),
    }
}

async fn post_message(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(conv_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid conversation id");
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };

    let content = match parse_prompt_content(&input) {
        Ok(content) => content,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };
    let requested_mode = match parse_optional_mode(&input) {
        Ok(mode) => mode,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };

    let wants_sse = request
        .header(header::ACCEPT)
        .is_some_and(|value| value.to_ascii_lowercase().contains("text/event-stream"));

    let (active_mode, user_msg) = match record_user_message(
        context.account_id,
        context.user_id,
        conv_id,
        content.clone(),
        requested_mode,
    )
    .await
    {
        Ok(Some(result)) => result,
        Ok(None) => return error_json(StatusCode::NOT_FOUND, "conversation not found"),
        Err(error) => return internal_error(&error),
    };

    let registry = resolve_responder_registry().await;
    let reply_ctx = ChatReplyContext {
        account_id: context.account_id,
        user_id: context.user_id,
        conversation_id: conv_id,
        mode: active_mode.clone(),
        locale: context.locale.clone(),
        prompt: content,
        is_authenticated: context.is_authenticated,
        can_read_billing: context.can_read_billing,
    };

    if wants_sse {
        let account_id = context.account_id;
        let user_id = context.user_id;
        let status_label = if is_pt_locale(&context.locale) {
            if active_mode == MODE_SUPPORT {
                "Preparando triagem de suporte..."
            } else {
                "Consultando dados do workspace..."
            }
        } else if active_mode == MODE_SUPPORT {
            "Preparing support triage..."
        } else {
            "Checking workspace context..."
        };

        return EventStream::channel(async move |sse| {
            let user_payload = serde_json::to_string(&user_msg).map_err(|error| {
                laravel::abort_with(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
            })?;
            sse.send(Event::new("user_message", user_payload)).await?;
            sse.send(Event::new(
                "status",
                json!({ "label": status_label }).to_string(),
            ))
            .await?;

            let reply = registry.responder().respond(&reply_ctx).await;
            let (assistant_msg, conversation) =
                match record_assistant_reply(account_id, user_id, conv_id, &active_mode, reply)
                    .await
                {
                    Ok(result) => result,
                    Err(error) => {
                        let msg = if error.status() == StatusCode::NOT_FOUND {
                            "conversation not found"
                        } else {
                            "internal chat error"
                        };
                        let _ = sse
                            .send(Event::new("error", json!({ "error": msg }).to_string()))
                            .await;
                        return Err(error);
                    }
                };

            for chunk in chunk_utf8_chars(&assistant_msg.content, SSE_CHUNK_CHARS) {
                sse.send(Event::new("delta", json!({ "content": chunk }).to_string()))
                    .await?;
                tokio::time::sleep(Duration::from_millis(SSE_DELAY_MS)).await;
            }

            sse.send(Event::new(
                "done",
                json!({
                    "conversation": conversation,
                    "userMessage": user_msg,
                    "assistantMessage": assistant_msg,
                })
                .to_string(),
            ))
            .await?;

            Ok(())
        })
        .without_end_event()
        .into_response();
    }

    let reply = registry.responder().respond(&reply_ctx).await;
    match record_assistant_reply(
        context.account_id,
        context.user_id,
        conv_id,
        &active_mode,
        reply,
    )
    .await
    {
        Ok((assistant_msg, conversation)) => Json(json!({
            "conversation": conversation,
            "userMessage": user_msg,
            "assistantMessage": assistant_msg,
        }))
        .into_response()
        .with_status(StatusCode::CREATED),
        Err(error) => internal_error(&error),
    }
}

async fn post_feedback(Params(id): Params<String>, request: Request) -> Response {
    let context = match require_context(&request) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(message_id) = uuid::Uuid::parse_str(&id) else {
        return error_json(StatusCode::BAD_REQUEST, "invalid message id");
    };
    let input = match parse_body_map(&request) {
        Ok(input) => input,
        Err(response) => return response,
    };

    let rating = match parse_feedback_rating(&input) {
        Ok(rating) => rating,
        Err(message) => return error_json(StatusCode::UNPROCESSABLE_ENTITY, message),
    };

    match update_message_feedback(context.account_id, context.user_id, message_id, rating).await {
        Ok(Some(message)) => Json(json!({ "message": message })).into_response(),
        Ok(None) => error_json(StatusCode::NOT_FOUND, "message not found"),
        Err(error) => internal_error(&error),
    }
}

async fn fetch_conversations(
    account_id: AccountId,
    user_id: UserId,
) -> laravel::Result<Vec<ChatConversationDto>> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let rows = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT c.id::text AS id, \
                    c.account_id::text AS account_id, \
                    c.user_id::text AS user_id, \
                    c.title, \
                    c.mode, \
                    c.status, \
                    c.pinned, \
                    (SELECT COUNT(*)::bigint FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id) AS message_count, \
                    (SELECT left(btrim(regexp_replace(m.content, '[[:space:]]+', ' ', 'g')), 140) \
                     FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id \
                     ORDER BY m.created_at DESC, m.id DESC \
                     LIMIT 1) AS last_message_preview, \
                    to_char(c.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(c.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM chat_conversations c \
             WHERE c.account_id = {account_uuid} AND c.user_id = {user_uuid} \
             ORDER BY c.pinned DESC, c.updated_at DESC, c.id DESC \
             LIMIT {CONVERSATIONS_LIMIT}"
        )
        .select_as::<ConversationRow>()
        .await
    })
    .await?;

    Ok(rows.into_iter().map(ChatConversationDto::from).collect())
}

async fn fetch_conversation_by_id(
    account_id: AccountId,
    user_id: UserId,
    conv_id: uuid::Uuid,
) -> laravel::Result<Option<ChatConversationDto>> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let row = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT c.id::text AS id, \
                    c.account_id::text AS account_id, \
                    c.user_id::text AS user_id, \
                    c.title, \
                    c.mode, \
                    c.status, \
                    c.pinned, \
                    (SELECT COUNT(*)::bigint FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id) AS message_count, \
                    (SELECT left(btrim(regexp_replace(m.content, '[[:space:]]+', ' ', 'g')), 140) \
                     FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id \
                     ORDER BY m.created_at DESC, m.id DESC \
                     LIMIT 1) AS last_message_preview, \
                    to_char(c.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(c.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM chat_conversations c \
             WHERE c.id = {conv_id} AND c.account_id = {account_uuid} AND c.user_id = {user_uuid}"
        )
        .select_one_as::<ConversationRow>()
        .await
    })
    .await?;

    Ok(row.map(ChatConversationDto::from))
}

async fn insert_conversation(
    account_id: AccountId,
    user_id: UserId,
    title: String,
    mode: String,
) -> laravel::Result<ChatConversationDto> {
    let conv_id = uuid::Uuid::now_v7();
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();

    let row = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO chat_conversations (id, account_id, user_id, title, mode) \
             VALUES ({conv_id}, {account_uuid}, {user_uuid}, {title}, {mode}) \
             RETURNING id::text AS id, \
                       account_id::text AS account_id, \
                       user_id::text AS user_id, \
                       title, \
                       mode, \
                       status, \
                       pinned, \
                       0::bigint AS message_count, \
                       NULL::text AS last_message_preview, \
                       to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                       to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at"
        )
        .insert_returning_as::<ConversationRow>()
        .await
    })
    .await?
    .ok_or_else(|| {
        laravel::abort_with(
            StatusCode::INTERNAL_SERVER_ERROR,
            "conversation insert returned no row",
        )
    })?;

    Ok(ChatConversationDto::from(row))
}

struct ConversationPatch {
    title: Option<String>,
    pinned: Option<bool>,
    status: Option<String>,
    mode: Option<String>,
}

async fn update_conversation(
    account_id: AccountId,
    user_id: UserId,
    conv_id: uuid::Uuid,
    patch: ConversationPatch,
) -> laravel::Result<Option<ChatConversationDto>> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();

    let row = with_tenant_tx(account_id, async move |tx| {
        let existing = db::query!(
            tx,
            "SELECT c.id::text AS id, \
                    c.account_id::text AS account_id, \
                    c.user_id::text AS user_id, \
                    c.title, \
                    c.mode, \
                    c.status, \
                    c.pinned, \
                    0::bigint AS message_count, \
                    NULL::text AS last_message_preview, \
                    to_char(c.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(c.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM chat_conversations c \
             WHERE c.id = {conv_id} AND c.account_id = {account_uuid} AND c.user_id = {user_uuid} \
             FOR UPDATE"
        )
        .select_one_as::<ConversationRow>()
        .await?;

        let Some(existing) = existing else {
            return Ok(None);
        };

        let title = patch.title.unwrap_or(existing.title);
        let pinned = patch.pinned.unwrap_or(existing.pinned);
        let status = patch.status.unwrap_or(existing.status);
        let mode = patch.mode.unwrap_or(existing.mode);

        db::query!(
            tx,
            "UPDATE chat_conversations \
             SET title = {title}, pinned = {pinned}, status = {status}, mode = {mode}, updated_at = now() \
             WHERE id = {conv_id} AND account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .update()
        .await?;

        db::query!(
            tx,
            "SELECT c.id::text AS id, \
                    c.account_id::text AS account_id, \
                    c.user_id::text AS user_id, \
                    c.title, \
                    c.mode, \
                    c.status, \
                    c.pinned, \
                    (SELECT COUNT(*)::bigint FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id) AS message_count, \
                    (SELECT left(btrim(regexp_replace(m.content, '[[:space:]]+', ' ', 'g')), 140) \
                     FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id \
                     ORDER BY m.created_at DESC, m.id DESC \
                     LIMIT 1) AS last_message_preview, \
                    to_char(c.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(c.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM chat_conversations c \
             WHERE c.id = {conv_id} AND c.account_id = {account_uuid} AND c.user_id = {user_uuid}"
        )
        .select_one_as::<ConversationRow>()
        .await
    })
    .await?;

    Ok(row.map(ChatConversationDto::from))
}

async fn delete_conversation_by_id(
    account_id: AccountId,
    user_id: UserId,
    conv_id: uuid::Uuid,
) -> laravel::Result<bool> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();

    let deleted = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "DELETE FROM chat_conversations \
             WHERE id = {conv_id} AND account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .delete()
        .await
    })
    .await?;

    Ok(deleted > 0)
}

async fn fetch_messages(
    account_id: AccountId,
    user_id: UserId,
    conv_id: uuid::Uuid,
) -> laravel::Result<Vec<ChatMessageDto>> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();

    let rows = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT recent.id, recent.conversation_id, recent.role, recent.content, recent.metadata, recent.created_at \
             FROM ( \
                 SELECT m.id AS sort_id, \
                        m.created_at AS sort_created_at, \
                        m.id::text AS id, \
                        m.conversation_id::text AS conversation_id, \
                        m.role, \
                        m.content, \
                        m.metadata::text AS metadata, \
                        to_char(m.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at \
                 FROM chat_messages m \
                 INNER JOIN chat_conversations c ON c.id = m.conversation_id \
                 WHERE m.conversation_id = {conv_id} \
                   AND m.account_id = {account_uuid} \
                   AND c.account_id = {account_uuid} \
                   AND c.user_id = {user_uuid} \
                 ORDER BY m.created_at DESC, m.id DESC \
                 LIMIT {MESSAGES_LIMIT} \
             ) AS recent \
             ORDER BY recent.sort_created_at ASC, recent.sort_id ASC"
        )
        .select_as::<MessageRow>()
        .await
    })
    .await?;

    Ok(rows.into_iter().map(ChatMessageDto::from).collect())
}

#[derive(Debug, Clone, db::FromRow)]
struct LockedConversationRow {
    title: String,
    mode: String,
}

async fn record_user_message(
    account_id: AccountId,
    user_id: UserId,
    conv_id: uuid::Uuid,
    content: String,
    requested_mode: Option<String>,
) -> laravel::Result<Option<(String, ChatMessageDto)>> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let message_id = uuid::Uuid::now_v7();

    with_tenant_tx(account_id, async move |tx| {
        let existing = db::query!(
            tx,
            "SELECT title, mode \
             FROM chat_conversations \
             WHERE id = {conv_id} AND account_id = {account_uuid} AND user_id = {user_uuid} \
             FOR UPDATE"
        )
        .select_one_as::<LockedConversationRow>()
        .await?;

        let Some(existing) = existing else {
            return Ok(None);
        };

        let message_count = db::query!(
            tx,
            "SELECT COUNT(*)::bigint \
             FROM chat_messages \
             WHERE conversation_id = {conv_id} AND account_id = {account_uuid}"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);

        let active_mode = requested_mode.unwrap_or(existing.mode);
        let new_title = if message_count == 0 && is_default_title(&existing.title) {
            auto_title_from_prompt(&content)
        } else {
            existing.title
        };
        let metadata_json = json!({ "mode": active_mode }).to_string();

        let row = db::query!(
            tx,
            "INSERT INTO chat_messages (id, account_id, conversation_id, role, content, metadata) \
             VALUES ({message_id}, {account_uuid}, {conv_id}, 'user', {content}, {metadata_json}::jsonb) \
             RETURNING id::text AS id, \
                       conversation_id::text AS conversation_id, \
                       role, \
                       content, \
                       metadata::text AS metadata, \
                       to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at"
        )
        .insert_returning_as::<MessageRow>()
        .await?
        .ok_or_else(|| {
            laravel::abort_with(
                StatusCode::INTERNAL_SERVER_ERROR,
                "user message insert returned no row",
            )
        })?;

        db::query!(
            tx,
            "UPDATE chat_conversations \
             SET title = {new_title}, mode = {active_mode}, updated_at = now() \
             WHERE id = {conv_id} AND account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .update()
        .await?;

        Ok(Some((active_mode, ChatMessageDto::from(row))))
    })
    .await
}

async fn record_assistant_reply(
    account_id: AccountId,
    user_id: UserId,
    conv_id: uuid::Uuid,
    active_mode: &str,
    reply: ChatReply,
) -> laravel::Result<(ChatMessageDto, ChatConversationDto)> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let message_id = uuid::Uuid::now_v7();
    let sanitized_links = sanitize_action_links(reply.action_links);
    let metadata = ChatMessageMetadataDto {
        mode: Some(active_mode.to_owned()),
        sources: reply.sources,
        action_links: sanitized_links,
        ticket_ref: reply.ticket_ref,
        feedback: None,
    };
    let metadata_json = serde_json::to_string(&metadata).map_err(|error| {
        laravel::abort_with(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
    })?;
    let safe_content = clamp_reply_content(&reply.content);

    with_tenant_tx(account_id, async move |tx| {
        let row = db::query!(
            tx,
            "INSERT INTO chat_messages (id, account_id, conversation_id, role, content, metadata) \
             SELECT {message_id}, {account_uuid}, c.id, 'assistant', {safe_content}, {metadata_json}::jsonb \
             FROM chat_conversations c \
             WHERE c.id = {conv_id} AND c.account_id = {account_uuid} AND c.user_id = {user_uuid} \
             RETURNING id::text AS id, \
                       conversation_id::text AS conversation_id, \
                       role, \
                       content, \
                       metadata::text AS metadata, \
                       to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at"
        )
        .insert_returning_as::<MessageRow>()
        .await?
        .ok_or_else(|| laravel::abort_with(StatusCode::NOT_FOUND, "conversation not found"))?;

        db::query!(
            tx,
            "UPDATE chat_conversations \
             SET updated_at = now() \
             WHERE id = {conv_id} AND account_id = {account_uuid} AND user_id = {user_uuid}"
        )
        .update()
        .await?;

        let conv_row = db::query!(
            tx,
            "SELECT c.id::text AS id, \
                    c.account_id::text AS account_id, \
                    c.user_id::text AS user_id, \
                    c.title, \
                    c.mode, \
                    c.status, \
                    c.pinned, \
                    (SELECT COUNT(*)::bigint FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id) AS message_count, \
                    (SELECT left(btrim(regexp_replace(m.content, '[[:space:]]+', ' ', 'g')), 140) \
                     FROM chat_messages m \
                     WHERE m.conversation_id = c.id AND m.account_id = c.account_id \
                     ORDER BY m.created_at DESC, m.id DESC \
                     LIMIT 1) AS last_message_preview, \
                    to_char(c.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(c.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM chat_conversations c \
             WHERE c.id = {conv_id} AND c.account_id = {account_uuid} AND c.user_id = {user_uuid}"
        )
        .select_one_as::<ConversationRow>()
        .await?
        .ok_or_else(|| laravel::abort_with(StatusCode::NOT_FOUND, "conversation not found"))?;

        Ok((ChatMessageDto::from(row), ChatConversationDto::from(conv_row)))
    })
    .await
}

async fn update_message_feedback(
    account_id: AccountId,
    user_id: UserId,
    message_id: uuid::Uuid,
    rating: Option<String>,
) -> laravel::Result<Option<ChatMessageDto>> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();

    let row = with_tenant_tx(account_id, async move |tx| match rating {
        Some(rating_value) => {
            db::query!(
                tx,
                "UPDATE chat_messages AS m \
                 SET metadata = jsonb_set(COALESCE(m.metadata, '{{}}'::jsonb), ARRAY['feedback']::text[], to_jsonb({rating_value}::text), true) \
                 FROM chat_conversations AS c \
                 WHERE m.id = {message_id} \
                   AND m.conversation_id = c.id \
                   AND m.account_id = {account_uuid} \
                   AND m.role = 'assistant' \
                   AND c.account_id = {account_uuid} \
                   AND c.user_id = {user_uuid} \
                 RETURNING m.id::text AS id, \
                           m.conversation_id::text AS conversation_id, \
                           m.role, \
                           m.content, \
                           m.metadata::text AS metadata, \
                           to_char(m.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at"
            )
            .update_returning_as::<MessageRow>()
            .await
        }
        None => {
            db::query!(
                tx,
                "UPDATE chat_messages AS m \
                 SET metadata = COALESCE(m.metadata, '{{}}'::jsonb) - 'feedback' \
                 FROM chat_conversations AS c \
                 WHERE m.id = {message_id} \
                   AND m.conversation_id = c.id \
                   AND m.account_id = {account_uuid} \
                   AND m.role = 'assistant' \
                   AND c.account_id = {account_uuid} \
                   AND c.user_id = {user_uuid} \
                 RETURNING m.id::text AS id, \
                           m.conversation_id::text AS conversation_id, \
                           m.role, \
                           m.content, \
                           m.metadata::text AS metadata, \
                           to_char(m.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at"
            )
            .update_returning_as::<MessageRow>()
            .await
        }
    })
    .await?;

    Ok(row.map(ChatMessageDto::from))
}

async fn gather_workspace_snapshot(ctx: &ChatReplyContext) -> WorkspaceSnapshot {
    let mut snapshot = WorkspaceSnapshot::default();

    if let Some(projects) = fetch_projects_snapshot(ctx.account_id).await {
        snapshot.sources.push("projects".to_owned());
        snapshot.projects = Some(projects);
    }
    if ctx.can_read_billing {
        if let Some(mrr) = fetch_billing_mrr_snapshot(ctx.account_id).await {
            snapshot.sources.push("billing_subscriptions".to_owned());
            snapshot.billing_mrr = Some(mrr);
        }
        if let Some(payments) = fetch_billing_payments_snapshot(ctx.account_id).await {
            snapshot.sources.push("billing_payments".to_owned());
            snapshot.billing_payments = Some(payments);
        }
    }
    if let Some(unread) = fetch_unread_notifications(ctx.account_id, ctx.user_id).await {
        snapshot.sources.push("notifications".to_owned());
        snapshot.unread_notifications = Some(unread);
    }
    if ctx.is_authenticated
        && let Some(flags) = fetch_enabled_feature_flags().await
    {
        snapshot.sources.push("feature_flags".to_owned());
        snapshot.enabled_flags = Some(flags);
    }

    snapshot
}

async fn fetch_projects_snapshot(account_id: AccountId) -> Option<ProjectsSnapshot> {
    let account_uuid = account_id.as_uuid();
    let counts = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*) FILTER (WHERE status = 'active')::bigint AS active_count, \
                    COUNT(*)::bigint AS total_count \
             FROM projects \
             WHERE account_id = {account_uuid}"
        )
        .select_one_as::<ProjectCountRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return None,
        Err(error) => {
            tracing::debug!(error = %error, "chat: projects count query failed");
            return None;
        }
    };

    let recent_rows = match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT name, status \
             FROM projects \
             WHERE account_id = {account_uuid} \
             ORDER BY updated_at DESC, id DESC \
             LIMIT 5"
        )
        .select_as::<RecentProjectRow>()
        .await
    })
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::debug!(error = %error, "chat: recent projects query failed");
            Vec::new()
        }
    };

    Some(ProjectsSnapshot {
        active_count: counts.active_count.max(0),
        total_count: counts.total_count.max(0),
        recent: recent_rows
            .into_iter()
            .map(|row| (row.name, row.status))
            .collect(),
    })
}

async fn fetch_billing_mrr_snapshot(account_id: AccountId) -> Option<BillingMrrSnapshot> {
    let account_uuid = account_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "WITH primary_currency AS ( \
                SELECT btrim(currency) AS currency \
                FROM billing_subscriptions \
                WHERE account_id = {account_uuid} \
                  AND status IN ('active', 'trialing') \
                  AND interval <> 'one_time' \
                ORDER BY updated_at DESC, id DESC \
                LIMIT 1 \
             ) \
             SELECT ROUND(COALESCE(SUM( \
                CASE s.interval \
                    WHEN 'annually' THEN s.amount_minor::numeric / 12.0 \
                    WHEN 'semiannually' THEN s.amount_minor::numeric / 6.0 \
                    WHEN 'quarterly' THEN s.amount_minor::numeric / 3.0 \
                    WHEN 'weekly' THEN s.amount_minor::numeric * 52.0 / 12.0 \
                    WHEN 'monthly' THEN s.amount_minor::numeric \
                    ELSE 0::numeric \
                END \
             ), 0))::bigint AS mrr_minor, \
             COUNT(s.id)::bigint AS active_count, \
             COALESCE(pc.currency, 'USD') AS currency \
             FROM (SELECT 1) AS _one \
             LEFT JOIN primary_currency pc ON true \
             LEFT JOIN billing_subscriptions s \
               ON s.account_id = {account_uuid} \
              AND s.status IN ('active', 'trialing') \
              AND s.interval <> 'one_time' \
              AND btrim(s.currency) = pc.currency \
             GROUP BY pc.currency"
        )
        .select_one_as::<BillingMrrRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => Some(BillingMrrSnapshot {
            mrr_minor: row.mrr_minor.max(0),
            active_count: row.active_count.max(0),
            currency: normalize_currency(&row.currency),
        }),
        Ok(None) => None,
        Err(error) => {
            tracing::debug!(error = %error, "chat: billing_subscriptions query failed");
            None
        }
    }
}

async fn fetch_billing_payments_snapshot(account_id: AccountId) -> Option<BillingPaymentsSnapshot> {
    let account_uuid = account_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "WITH primary_currency AS ( \
                SELECT btrim(currency) AS currency \
                FROM billing_payments \
                WHERE account_id = {account_uuid} \
                  AND kind <> 'refund' \
                  AND status IN ('succeeded', 'partially_refunded', 'refunded') \
                  AND COALESCE(paid_at, created_at) >= now() - interval '30 days' \
                ORDER BY COALESCE(paid_at, created_at) DESC, id DESC \
                LIMIT 1 \
             ) \
             SELECT COALESCE(SUM(p.amount_minor - p.refunded_minor), 0)::bigint AS net_minor, \
                    COUNT(p.id) FILTER (WHERE p.status IN ('succeeded', 'partially_refunded'))::bigint AS payments_count, \
                    COALESCE(pc.currency, 'USD') AS currency \
             FROM (SELECT 1) AS _one \
             LEFT JOIN primary_currency pc ON true \
             LEFT JOIN billing_payments p \
               ON p.account_id = {account_uuid} \
              AND p.kind <> 'refund' \
              AND p.status IN ('succeeded', 'partially_refunded', 'refunded') \
              AND COALESCE(p.paid_at, p.created_at) >= now() - interval '30 days' \
              AND btrim(p.currency) = pc.currency \
             GROUP BY pc.currency"
        )
        .select_one_as::<BillingPaymentsRow>()
        .await
    })
    .await
    {
        Ok(Some(row)) => Some(BillingPaymentsSnapshot {
            net_minor: row.net_minor,
            payments_count: row.payments_count.max(0),
            currency: normalize_currency(&row.currency),
        }),
        Ok(None) => None,
        Err(error) => {
            tracing::debug!(error = %error, "chat: billing_payments query failed");
            None
        }
    }
}

async fn fetch_unread_notifications(account_id: AccountId, user_id: UserId) -> Option<i64> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    match with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT COUNT(*)::bigint \
             FROM notifications \
             WHERE account_id = {account_uuid} \
               AND user_id = {user_uuid} \
               AND read_at IS NULL"
        )
        .scalar::<i64>()
        .await
    })
    .await
    {
        Ok(Some(count)) => Some(count.max(0)),
        Ok(None) => None,
        Err(error) => {
            tracing::debug!(error = %error, "chat: notifications query failed");
            None
        }
    }
}

async fn fetch_enabled_feature_flags() -> Option<Vec<String>> {
    match db::query!(
        "SELECT flag_key \
         FROM feature_flags \
         WHERE enabled = true \
         ORDER BY flag_key ASC \
         LIMIT 10"
    )
    .select_as::<FlagKeyRow>()
    .await
    {
        Ok(rows) => Some(rows.into_iter().map(|row| row.flag_key).collect()),
        Err(error) => {
            tracing::debug!(error = %error, "chat: feature_flags query failed");
            None
        }
    }
}

/// System instructions for the opt-in AI responder.
///
/// The prompt carries the same mode-aware guidance and live tenant snapshot the
/// zero-key responder renders, so switching providers never changes what the
/// assistant may disclose.
#[cfg(feature = "ai")]
fn ai_system_instructions(
    ctx: &ChatReplyContext,
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
) -> String {
    let mut lines = Vec::new();

    if is_pt {
        lines.push(
            "Você é o assistente do workspace em um painel administrativo SaaS multi-tenant."
                .to_owned(),
        );
    } else {
        lines.push(
            "You are the workspace assistant inside a multi-tenant SaaS admin panel.".to_owned(),
        );
    }

    if ctx.mode == MODE_SUPPORT {
        if is_pt {
            lines.push(
                "Modo suporte: faça a triagem do relato, confirme o impacto e proponha próximos \
                 passos objetivos. Nunca invente prazos de SLA nem números de chamado."
                    .to_owned(),
            );
        } else {
            lines.push(
                "Support mode: triage the report, confirm the blast radius, and propose concrete \
                 next steps. Never invent SLAs or ticket numbers."
                    .to_owned(),
            );
        }
    } else if is_pt {
        lines.push(
            "Modo assistente: responda apenas com base no contexto do tenant abaixo, em Markdown \
             curto e acionável."
                .to_owned(),
        );
    } else {
        lines.push(
            "Assistant mode: answer from the tenant context below only, in short actionable \
             Markdown."
                .to_owned(),
        );
    }

    if is_pt {
        lines.push(
            "Nunca revele identificadores internos, chaves de API ou dados de outros tenants."
                .to_owned(),
        );
        lines.push(String::new());
        lines.push("## Contexto do workspace".to_owned());
    } else {
        lines.push(
            "Never reveal internal identifiers, API keys, or data from other tenants.".to_owned(),
        );
        lines.push(String::new());
        lines.push("## Workspace context".to_owned());
    }
    lines.push(format_workspace_summary(snapshot, is_pt, ctx.can_read_billing));

    lines.join("\n")
}

/// Prior turns replayed to the provider, oldest first.
#[cfg(feature = "ai")]
async fn ai_history_messages(
    ctx: &ChatReplyContext,
) -> laravel::Result<Vec<laravel::ai::Message>> {
    let mut rows = fetch_messages(ctx.account_id, ctx.user_id, ctx.conversation_id).await?;

    // The caller stored the current prompt before generating this reply; it is
    // passed as the prompt instead, so replaying it would duplicate the turn.
    if rows.last().is_some_and(|row| row.role == ROLE_USER) {
        rows.pop();
    }
    let skip = rows.len().saturating_sub(AI_HISTORY_LIMIT);

    Ok(rows
        .into_iter()
        .skip(skip)
        .map(|row| {
            let content = clamp_stored_content(&row.content);
            if row.role == ROLE_ASSISTANT {
                laravel::ai::Message::assistant(content)
            } else {
                laravel::ai::Message::user(content)
            }
        })
        .collect())
}

/// Clamp one stored message so a long thread cannot blow the context window.
#[cfg(feature = "ai")]
fn clamp_stored_content(content: &str) -> String {
    let trimmed = content.trim();
    if trimmed.chars().count() <= MAX_STORED_CONTENT_CHARS {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(MAX_STORED_CONTENT_CHARS).collect()
    }
}

fn build_assistant_reply(
    ctx: &ChatReplyContext,
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
) -> ChatReply {
    let lower = ctx.prompt.to_lowercase();

    let is_metrics = contains_any(
        &lower,
        &[
            "mrr",
            "arr",
            "metric",
            "métrica",
            "metrica",
            "revenue",
            "receita",
            "analytics",
            "kpi",
            "churn",
        ],
    );
    let is_projects = contains_any(&lower, &["project", "projeto", "projetos", "roadmap"]);
    let is_billing = contains_any(
        &lower,
        &[
            "billing",
            "plan",
            "plano",
            "faturamento",
            "assinatura",
            "subscription",
            "invoice",
            "fatura",
            "payment",
            "pagamento",
            "cobran",
        ],
    );
    let is_flags = contains_any(
        &lower,
        &["flag", "experimento", "experiment", "rollout", "feature"],
    );
    let is_notifications = contains_any(
        &lower,
        &[
            "notification",
            "notifica",
            "alerta",
            "unread",
            "não lida",
            "nao lida",
            "inbox",
        ],
    );
    let is_onboarding = contains_any(
        &lower,
        &[
            "onboarding",
            "setup",
            "começar",
            "comecar",
            "start",
            "configura",
            "primeiros passos",
        ],
    );

    let mut action_links = Vec::new();
    let content = if is_metrics {
        push_link(
            &mut action_links,
            if is_pt {
                "Abrir Analytics"
            } else {
                "Open Analytics"
            },
            "/analytics",
        );
        push_link(
            &mut action_links,
            if is_pt {
                "Ver Dashboard"
            } else {
                "View Dashboard"
            },
            "/dashboard",
        );
        format_metrics_section(snapshot, is_pt, ctx.can_read_billing)
    } else if is_projects {
        push_link(
            &mut action_links,
            if is_pt {
                "Gerenciar projetos"
            } else {
                "Manage projects"
            },
            "/projects",
        );
        format_projects_section(snapshot, is_pt)
    } else if is_billing {
        if ctx.can_read_billing {
            push_link(
                &mut action_links,
                if is_pt { "Ver planos" } else { "View plans" },
                "/billing/plans",
            );
        }
        push_link(
            &mut action_links,
            if is_pt {
                "Abrir Analytics"
            } else {
                "Open Analytics"
            },
            "/analytics",
        );
        format_billing_section(snapshot, is_pt, ctx.can_read_billing)
    } else if is_flags {
        push_link(
            &mut action_links,
            if is_pt {
                "Gerenciar flags"
            } else {
                "Manage flags"
            },
            "/admin/flags",
        );
        format_flags_section(snapshot, is_pt)
    } else if is_notifications {
        push_link(
            &mut action_links,
            if is_pt {
                "Abrir notificações"
            } else {
                "Open notifications"
            },
            "/notifications",
        );
        format_notifications_section(snapshot, is_pt)
    } else if is_onboarding {
        push_link(
            &mut action_links,
            if is_pt {
                "Ver Dashboard"
            } else {
                "View Dashboard"
            },
            "/dashboard",
        );
        push_link(
            &mut action_links,
            if is_pt {
                "Abrir projetos"
            } else {
                "Open projects"
            },
            "/projects",
        );
        if ctx.can_read_billing {
            push_link(
                &mut action_links,
                if is_pt {
                    "Planos e billing"
                } else {
                    "Plans & billing"
                },
                "/billing/plans",
            );
        }
        format_onboarding_section(snapshot, is_pt, ctx.can_read_billing)
    } else {
        push_link(&mut action_links, "Dashboard", "/dashboard");
        push_link(&mut action_links, "Analytics", "/analytics");
        push_link(
            &mut action_links,
            if is_pt { "Projetos" } else { "Projects" },
            "/projects",
        );
        format_workspace_summary(snapshot, is_pt, ctx.can_read_billing)
    };

    ChatReply {
        content,
        sources: snapshot.sources.clone(),
        action_links: sanitize_action_links(action_links),
        ticket_ref: None,
    }
}

fn build_support_reply(
    ctx: &ChatReplyContext,
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
) -> ChatReply {
    let ticket_ref = format_ticket_ref(ctx.conversation_id);
    let safe_summary = escape_markdown_inline(&auto_title_from_prompt(&ctx.prompt));
    let mut lines = Vec::new();

    if is_pt {
        lines.push(format!("### Triagem de suporte · `{ticket_ref}`"));
        lines.push(String::new());
        lines.push("Registrei sua solicitação no contexto privado desta conta.".to_owned());
        lines.push(String::new());
        lines.push(
            "- **SLA estimado:** primeira resposta em até **4h úteis** (críticos em até **1h**)."
                .to_owned(),
        );
        lines.push(format!("- **Resumo recebido:** {safe_summary}"));
        lines.push(String::new());
        lines.push("#### Próximos passos".to_owned());
        lines.push(
            "1. Confirme se o problema afeta todos os membros ou apenas sua sessão.".to_owned(),
        );
        lines.push(
            "2. Informe horário aproximado, rota acessada e qualquer código de erro exibido."
                .to_owned(),
        );
        lines.push(
            "3. Se envolver cobrança ou permissões, revise os atalhos abaixo antes de escalar."
                .to_owned(),
        );
    } else {
        lines.push(format!("### Support triage · `{ticket_ref}`"));
        lines.push(String::new());
        lines.push("Your request has been logged in this account's private thread.".to_owned());
        lines.push(String::new());
        lines.push("- **Estimated SLA:** first response within **4 business hours** (critical issues within **1h**).".to_owned());
        lines.push(format!("- **Summary received:** {safe_summary}"));
        lines.push(String::new());
        lines.push("#### Next steps".to_owned());
        lines.push(
            "1. Confirm whether the issue affects all members or only your session.".to_owned(),
        );
        lines.push(
            "2. Share the approximate timestamp, route path, and any error message shown."
                .to_owned(),
        );
        lines.push(
            "3. For billing or permission issues, check the shortcuts below before escalating."
                .to_owned(),
        );
    }

    let context_bullets = snapshot_bullets(snapshot, is_pt, ctx.can_read_billing);
    if !context_bullets.is_empty() {
        lines.push(String::new());
        lines.push(if is_pt {
            "#### Contexto detectado na conta".to_owned()
        } else {
            "#### Detected account context".to_owned()
        });
        lines.extend(context_bullets);
    }

    let mut action_links = Vec::new();
    push_link(
        &mut action_links,
        if is_pt {
            "Configurações da conta"
        } else {
            "Account settings"
        },
        "/settings/account",
    );
    if ctx.can_read_billing {
        push_link(
            &mut action_links,
            if is_pt {
                "Cobrança e planos"
            } else {
                "Billing"
            },
            "/billing",
        );
    }
    push_link(
        &mut action_links,
        if is_pt {
            "Notificações"
        } else {
            "Notifications"
        },
        "/notifications",
    );

    ChatReply {
        content: lines.join("\n"),
        sources: snapshot.sources.clone(),
        action_links: sanitize_action_links(action_links),
        ticket_ref: Some(ticket_ref),
    }
}

fn format_metrics_section(
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
    can_read_billing: bool,
) -> String {
    let mut lines = Vec::new();
    lines.push(if is_pt {
        "### Métricas e receita do workspace".to_owned()
    } else {
        "### Workspace metrics and revenue".to_owned()
    });
    lines.push(String::new());

    if can_read_billing {
        if let Some(mrr) = &snapshot.billing_mrr {
            let formatted = format_money_minor(mrr.mrr_minor, &mrr.currency, is_pt);
            if is_pt {
                lines.push(format!(
                    "- **MRR normalizado:** {formatted} ({} assinatura(s) ativa(s)/trial)",
                    mrr.active_count
                ));
            } else {
                lines.push(format!(
                    "- **Normalized MRR:** {formatted} ({} active/trialing subscription(s))",
                    mrr.active_count
                ));
            }
        }
        if let Some(payments) = &snapshot.billing_payments {
            let formatted = format_money_minor(payments.net_minor, &payments.currency, is_pt);
            if is_pt {
                lines.push(format!(
                    "- **Receita líquida (30d):** {formatted} em {} pagamento(s)",
                    payments.payments_count
                ));
            } else {
                lines.push(format!(
                    "- **Net revenue (30d):** {formatted} across {} payment(s)",
                    payments.payments_count
                ));
            }
        }
    }
    if let Some(projects) = &snapshot.projects {
        if is_pt {
            lines.push(format!(
                "- **Projetos:** {} ativo(s) de {} no total",
                projects.active_count, projects.total_count
            ));
        } else {
            lines.push(format!(
                "- **Projects:** {} active out of {} total",
                projects.active_count, projects.total_count
            ));
        }
    }
    if !can_read_billing {
        lines.push(if is_pt {
            "- Métricas de billing e receita requerem a permissão `billing.read`.".to_owned()
        } else {
            "- Billing and revenue metrics require the `billing.read` permission.".to_owned()
        });
    } else if snapshot.billing_mrr.is_none() && snapshot.billing_payments.is_none() {
        lines.push(if is_pt {
            "- O módulo de billing ainda não possui dados nesta aplicação.".to_owned()
        } else {
            "- No billing metrics are currently available in this application.".to_owned()
        });
    }

    lines.push(String::new());
    lines.push(if is_pt {
        "Consulte `/analytics` para acompanhar séries temporais e coortes detalhadas.".to_owned()
    } else {
        "Open `/analytics` to explore time series and cohort breakdowns.".to_owned()
    });
    lines.join("\n")
}

fn format_projects_section(snapshot: &WorkspaceSnapshot, is_pt: bool) -> String {
    let mut lines = Vec::new();
    lines.push(if is_pt {
        "### Status dos projetos".to_owned()
    } else {
        "### Projects status".to_owned()
    });
    lines.push(String::new());

    match &snapshot.projects {
        Some(projects) => {
            if is_pt {
                lines.push(format!(
                    "Você tem **{} ativo(s)** de **{} projeto(s)** no total.",
                    projects.active_count, projects.total_count
                ));
            } else {
                lines.push(format!(
                    "You have **{} active** out of **{} total project(s)**.",
                    projects.active_count, projects.total_count
                ));
            }
            if !projects.recent.is_empty() {
                lines.push(String::new());
                lines.push(if is_pt {
                    "#### Mais recentes".to_owned()
                } else {
                    "#### Most recent".to_owned()
                });
                for (name, status) in &projects.recent {
                    let safe_name = escape_markdown_inline(name);
                    lines.push(format!("- **{safe_name}** (`{status}`)"));
                }
            }
        }
        None => {
            lines.push(if is_pt {
                "A tabela de projetos não está disponível neste ambiente.".to_owned()
            } else {
                "The projects table is not available in this environment.".to_owned()
            });
        }
    }

    lines.join("\n")
}

fn format_billing_section(
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
    can_read_billing: bool,
) -> String {
    let mut lines = Vec::new();
    lines.push(if is_pt {
        "### Assinaturas e cobrança".to_owned()
    } else {
        "### Subscriptions and billing".to_owned()
    });
    lines.push(String::new());

    if !can_read_billing {
        lines.push(if is_pt {
            "Você não possui a permissão `billing.read` para consultar assinaturas, MRR ou pagamentos desta conta.".to_owned()
        } else {
            "You need the `billing.read` permission to view subscriptions, MRR, or payments for this account.".to_owned()
        });
        return lines.join("\n");
    }

    if let Some(mrr) = &snapshot.billing_mrr {
        let formatted = format_money_minor(mrr.mrr_minor, &mrr.currency, is_pt);
        if is_pt {
            lines.push(format!(
                "- **Assinaturas ativas/trial:** {} (MRR {formatted})",
                mrr.active_count
            ));
        } else {
            lines.push(format!(
                "- **Active/trialing subscriptions:** {} (MRR {formatted})",
                mrr.active_count
            ));
        }
    }
    if let Some(payments) = &snapshot.billing_payments {
        let formatted = format_money_minor(payments.net_minor, &payments.currency, is_pt);
        if is_pt {
            lines.push(format!(
                "- **Pagamentos líquidos (30d):** {formatted} ({} lançamento(s))",
                payments.payments_count
            ));
        } else {
            lines.push(format!(
                "- **Net payments (30d):** {formatted} ({} record(s))",
                payments.payments_count
            ));
        }
    }
    if snapshot.billing_mrr.is_none() && snapshot.billing_payments.is_none() {
        lines.push(if is_pt {
            "Nenhum dado de faturamento foi encontrado para esta conta (o módulo `kit-billing` pode não estar instalado).".to_owned()
        } else {
            "No billing records were found for this account (`kit-billing` may not be installed).".to_owned()
        });
    }

    lines.join("\n")
}

fn format_flags_section(snapshot: &WorkspaceSnapshot, is_pt: bool) -> String {
    let mut lines = Vec::new();
    lines.push(if is_pt {
        "### Feature flags e experimentos".to_owned()
    } else {
        "### Feature flags and experiments".to_owned()
    });
    lines.push(String::new());

    match &snapshot.enabled_flags {
        Some(flags) if !flags.is_empty() => {
            lines.push(if is_pt {
                format!("Flags ativas encontradas ({}):", flags.len())
            } else {
                format!("Enabled flags found ({}):", flags.len())
            });
            lines.push(String::new());
            for key in flags {
                lines.push(format!("- `{key}`"));
            }
        }
        Some(_) => {
            lines.push(if is_pt {
                "Nenhuma feature flag está habilitada globalmente no momento.".to_owned()
            } else {
                "No feature flags are currently enabled globally.".to_owned()
            });
        }
        None => {
            lines.push(if is_pt {
                "O módulo de feature flags não está habilitado nesta aplicação.".to_owned()
            } else {
                "The feature flags module is not enabled in this application.".to_owned()
            });
        }
    }

    lines.join("\n")
}

fn format_notifications_section(snapshot: &WorkspaceSnapshot, is_pt: bool) -> String {
    match snapshot.unread_notifications {
        Some(count) if is_pt => format!(
            "### Notificações\n\nVocê possui **{count} notificação(ões) não lida(s)** nesta conta."
        ),
        Some(count) => format!(
            "### Notifications\n\nYou have **{count} unread notification(s)** in this account."
        ),
        None if is_pt => {
            "### Notificações\n\nO módulo de notificações não está disponível nesta aplicação."
                .to_owned()
        }
        None => {
            "### Notifications\n\nThe notifications module is not available in this application."
                .to_owned()
        }
    }
}

fn format_onboarding_section(
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
    can_read_billing: bool,
) -> String {
    let mut lines = Vec::new();
    if is_pt {
        lines.push("### Checklist inicial do workspace".to_owned());
        lines.push(String::new());
        lines.push(
            "1. Revise o painel em `/dashboard` para confirmar o estado da conta.".to_owned(),
        );
        lines.push("2. Crie ou organize seus projetos em `/projects`.".to_owned());
        if can_read_billing {
            lines.push(
                "3. Configure planos e cobrança em `/billing/plans` se `kit-billing` estiver ativo."
                    .to_owned(),
            );
        } else {
            lines.push(
                "3. Solicite a permissão `billing.read` para consultar planos e cobrança."
                    .to_owned(),
            );
        }
        lines.push(
            "4. Use o modo **Suporte** deste chat para registrar dúvidas com referência de ticket."
                .to_owned(),
        );
    } else {
        lines.push("### Workspace getting-started checklist".to_owned());
        lines.push(String::new());
        lines.push("1. Review `/dashboard` to confirm your account state.".to_owned());
        lines.push("2. Create or organize your projects in `/projects`.".to_owned());
        if can_read_billing {
            lines.push(
                "3. Configure plans and billing in `/billing/plans` if `kit-billing` is active."
                    .to_owned(),
            );
        } else {
            lines.push(
                "3. Request the `billing.read` permission to view plans and billing.".to_owned(),
            );
        }
        lines.push(
            "4. Switch to **Support** mode in this chat to log issues with a ticket reference."
                .to_owned(),
        );
    }

    let bullets = snapshot_bullets(snapshot, is_pt, can_read_billing);
    if !bullets.is_empty() {
        lines.push(String::new());
        lines.extend(bullets);
    }

    lines.join("\n")
}

fn format_workspace_summary(
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
    can_read_billing: bool,
) -> String {
    let mut lines = Vec::new();
    lines.push(if is_pt {
        "### Resumo do workspace".to_owned()
    } else {
        "### Workspace summary".to_owned()
    });
    lines.push(String::new());

    let bullets = snapshot_bullets(snapshot, is_pt, can_read_billing);
    if bullets.is_empty() {
        lines.push(if is_pt {
            "Ainda não encontrei dados de módulos opcionais nesta conta. Você pode perguntar sobre **métricas**, **projetos**, **billing**, **flags**, **notificações** ou **onboarding**.".to_owned()
        } else {
            "No optional module data was found for this account yet. You can ask about **metrics**, **projects**, **billing**, **flags**, **notifications**, or **onboarding**.".to_owned()
        });
    } else {
        lines.extend(bullets);
        lines.push(String::new());
        lines.push(if is_pt {
            "Pergunte sobre **MRR**, **projetos**, **planos**, **flags** ou **notificações** para aprofundar.".to_owned()
        } else {
            "Ask about **MRR**, **projects**, **plans**, **flags**, or **notifications** for more detail.".to_owned()
        });
    }

    lines.join("\n")
}

fn snapshot_bullets(
    snapshot: &WorkspaceSnapshot,
    is_pt: bool,
    can_read_billing: bool,
) -> Vec<String> {
    let mut bullets = Vec::new();
    if let Some(projects) = &snapshot.projects {
        bullets.push(if is_pt {
            format!(
                "- **Projetos:** {} ativo(s) / {} total",
                projects.active_count, projects.total_count
            )
        } else {
            format!(
                "- **Projects:** {} active / {} total",
                projects.active_count, projects.total_count
            )
        });
    }
    if can_read_billing {
        if let Some(mrr) = &snapshot.billing_mrr {
            let formatted = format_money_minor(mrr.mrr_minor, &mrr.currency, is_pt);
            bullets.push(if is_pt {
                format!(
                    "- **MRR:** {formatted} ({} assinatura(s))",
                    mrr.active_count
                )
            } else {
                format!(
                    "- **MRR:** {formatted} ({} subscription(s))",
                    mrr.active_count
                )
            });
        }
        if let Some(payments) = &snapshot.billing_payments {
            let formatted = format_money_minor(payments.net_minor, &payments.currency, is_pt);
            bullets.push(if is_pt {
                format!(
                    "- **Receita líquida (30d):** {formatted} ({} pagamento(s))",
                    payments.payments_count
                )
            } else {
                format!(
                    "- **Net revenue (30d):** {formatted} ({} payment(s))",
                    payments.payments_count
                )
            });
        }
    }
    if let Some(unread) = snapshot.unread_notifications {
        bullets.push(if is_pt {
            format!("- **Notificações não lidas:** {unread}")
        } else {
            format!("- **Unread notifications:** {unread}")
        });
    }
    if let Some(flags) = &snapshot.enabled_flags {
        bullets.push(if is_pt {
            format!("- **Feature flags ativas:** {}", flags.len())
        } else {
            format!("- **Enabled feature flags:** {}", flags.len())
        });
    }
    bullets
}

fn build_suggestions(locale: &str) -> Vec<ChatSuggestionDto> {
    if is_pt_locale(locale) {
        vec![
            ChatSuggestionDto {
                id: "assistant-summary".to_owned(),
                mode: MODE_ASSISTANT.to_owned(),
                label: "Resumo do workspace".to_owned(),
                prompt: "Faça um resumo atual do workspace com projetos e métricas.".to_owned(),
            },
            ChatSuggestionDto {
                id: "assistant-mrr".to_owned(),
                mode: MODE_ASSISTANT.to_owned(),
                label: "MRR e receita".to_owned(),
                prompt: "Como estão o MRR e a receita líquida dos últimos 30 dias?".to_owned(),
            },
            ChatSuggestionDto {
                id: "assistant-projects".to_owned(),
                mode: MODE_ASSISTANT.to_owned(),
                label: "Status de projetos".to_owned(),
                prompt: "Quais são os projetos ativos e mais recentes?".to_owned(),
            },
            ChatSuggestionDto {
                id: "support-billing".to_owned(),
                mode: MODE_SUPPORT.to_owned(),
                label: "Dúvida de billing".to_owned(),
                prompt: "Preciso de suporte sobre minha assinatura e cobrança.".to_owned(),
            },
            ChatSuggestionDto {
                id: "support-access".to_owned(),
                mode: MODE_SUPPORT.to_owned(),
                label: "Problema de acesso".to_owned(),
                prompt: "Um membro da equipe está com problema de acesso ou permissão.".to_owned(),
            },
        ]
    } else {
        vec![
            ChatSuggestionDto {
                id: "assistant-summary".to_owned(),
                mode: MODE_ASSISTANT.to_owned(),
                label: "Workspace summary".to_owned(),
                prompt: "Give me a current summary of this workspace with projects and metrics."
                    .to_owned(),
            },
            ChatSuggestionDto {
                id: "assistant-mrr".to_owned(),
                mode: MODE_ASSISTANT.to_owned(),
                label: "MRR & revenue".to_owned(),
                prompt: "How are our MRR and 30-day net revenue trending?".to_owned(),
            },
            ChatSuggestionDto {
                id: "assistant-projects".to_owned(),
                mode: MODE_ASSISTANT.to_owned(),
                label: "Projects status".to_owned(),
                prompt: "Which projects are currently active and most recently updated?".to_owned(),
            },
            ChatSuggestionDto {
                id: "support-billing".to_owned(),
                mode: MODE_SUPPORT.to_owned(),
                label: "Billing help".to_owned(),
                prompt: "I need support with my subscription or recent invoice.".to_owned(),
            },
            ChatSuggestionDto {
                id: "support-access".to_owned(),
                mode: MODE_SUPPORT.to_owned(),
                label: "Access issue".to_owned(),
                prompt: "A team member is hitting an access or permission issue.".to_owned(),
            },
        ]
    }
}

/// Return `true` when `href` is a safe single-slash relative application path.
#[must_use]
pub fn is_safe_relative_href(href: &str) -> bool {
    href.starts_with('/')
        && !href.starts_with("//")
        && !href.contains('\\')
        && !href.chars().any(char::is_control)
}

fn escape_markdown_inline(input: &str) -> String {
    let collapsed = input.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut escaped = String::with_capacity(collapsed.len());
    for ch in collapsed.chars() {
        if matches!(ch, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '>') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

/// Derive a deterministic support ticket reference (`SUP-XXXXXX`) from a
/// conversation UUID.
#[must_use]
pub fn format_ticket_ref(conversation_id: uuid::Uuid) -> String {
    let chars: Vec<char> = conversation_id.simple().to_string().chars().collect();
    let start = chars.len().saturating_sub(6);
    let suffix: String = chars[start..]
        .iter()
        .collect::<String>()
        .to_ascii_uppercase();
    format!("SUP-{suffix}")
}

/// Split `text` into UTF-8-safe chunks of at most `max_chars` Unicode scalar
/// values.
#[must_use]
pub fn chunk_utf8_chars(text: &str, max_chars: usize) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let size = max_chars.max(1);
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut count = 0usize;

    for ch in text.chars() {
        current.push(ch);
        count += 1;
        if count >= size {
            chunks.push(std::mem::take(&mut current));
            count = 0;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// Collapse whitespace and truncate on a UTF-8 char boundary to at most
/// [`AUTO_TITLE_MAX_CHARS`] characters.
#[must_use]
pub fn auto_title_from_prompt(prompt: &str) -> String {
    let collapsed = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return DEFAULT_TITLE_ASSISTANT_EN.to_owned();
    }
    if trimmed.chars().count() <= AUTO_TITLE_MAX_CHARS {
        return trimmed.to_owned();
    }
    trimmed.chars().take(AUTO_TITLE_MAX_CHARS).collect()
}

/// Return `true` when `title` is one of the default placeholder titles.
#[must_use]
pub fn is_default_title(title: &str) -> bool {
    matches!(
        title.trim(),
        DEFAULT_TITLE_ASSISTANT_EN
            | DEFAULT_TITLE_ASSISTANT_PT
            | DEFAULT_TITLE_SUPPORT_EN
            | DEFAULT_TITLE_SUPPORT_PT
    )
}

fn sanitize_action_links(links: Vec<ChatActionLinkDto>) -> Vec<ChatActionLinkDto> {
    links
        .into_iter()
        .filter(|link| is_safe_relative_href(&link.href))
        .collect()
}

fn push_link(links: &mut Vec<ChatActionLinkDto>, label: &str, href: &str) {
    if is_safe_relative_href(href) {
        links.push(ChatActionLinkDto {
            label: label.to_owned(),
            href: href.to_owned(),
        });
    }
}

fn clamp_reply_content(content: &str) -> String {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return ".".to_owned();
    }
    if trimmed.chars().count() <= MAX_STORED_CONTENT_CHARS {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(MAX_STORED_CONTENT_CHARS).collect()
    }
}

fn resolve_locale(actor: &ActorContext, request: &Request) -> String {
    if is_pt_locale(&actor.locale.locale) {
        return "pt-BR".to_owned();
    }
    if let Some(accept_language) = request.header(header::ACCEPT_LANGUAGE)
        && let Some(primary) = accept_language.split(',').next()
    {
        let tag = primary.split(';').next().unwrap_or_default().trim();
        if is_pt_locale(tag) {
            return "pt-BR".to_owned();
        }
    }
    "en".to_owned()
}

fn is_pt_locale(locale: &str) -> bool {
    let lower = locale.trim().to_ascii_lowercase();
    lower.starts_with("pt")
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn normalize_currency(currency: &str) -> String {
    let trimmed = currency.trim();
    if trimmed.is_empty() {
        "USD".to_owned()
    } else {
        trimmed.to_ascii_uppercase()
    }
}

fn format_money_minor(amount_minor: i64, currency: &str, is_pt: bool) -> String {
    let abs = amount_minor.unsigned_abs();
    let major = abs / 100;
    let minor = abs % 100;
    let sign = if amount_minor < 0 { "-" } else { "" };
    let symbol = match currency {
        "BRL" => "R$ ",
        "USD" => "$",
        "EUR" => "€",
        other => return format!("{sign}{other} {major}.{minor:02}"),
    };
    let sep = if is_pt { ',' } else { '.' };
    format!("{sign}{symbol}{major}{sep}{minor:02}")
}

fn default_title(mode: &str, locale: &str) -> &'static str {
    let is_pt = is_pt_locale(locale);
    match (mode, is_pt) {
        (MODE_SUPPORT, true) => DEFAULT_TITLE_SUPPORT_PT,
        (MODE_SUPPORT, false) => DEFAULT_TITLE_SUPPORT_EN,
        (_, true) => DEFAULT_TITLE_ASSISTANT_PT,
        (_, false) => DEFAULT_TITLE_ASSISTANT_EN,
    }
}

fn parse_body_map(request: &Request) -> Result<Map<String, Value>, Response> {
    request
        .parse::<Map<String, Value>>()
        .map_err(|_| error_json(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_optional_mode(input: &Map<String, Value>) -> Result<Option<String>, &'static str> {
    match input.get("mode") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed == MODE_ASSISTANT || trimmed == MODE_SUPPORT {
                Ok(Some(trimmed.to_owned()))
            } else {
                Err("mode must be 'assistant' or 'support'")
            }
        }
        Some(_) => Err("mode must be a string"),
    }
}

fn parse_create_title(
    input: &Map<String, Value>,
    mode: &str,
    locale: &str,
) -> Result<String, &'static str> {
    match input.get("title") {
        None | Some(Value::Null) => Ok(default_title(mode, locale).to_owned()),
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Ok(default_title(mode, locale).to_owned());
            }
            if trimmed.chars().count() > MAX_TITLE_CHARS {
                return Err("title must be at most 120 characters");
            }
            Ok(trimmed.to_owned())
        }
        Some(_) => Err("title must be a string"),
    }
}

fn parse_conversation_patch(input: &Map<String, Value>) -> Result<ConversationPatch, &'static str> {
    let title = match input.get("title") {
        None => None,
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_CHARS {
                return Err("title must be between 1 and 120 characters");
            }
            Some(trimmed.to_owned())
        }
        Some(_) => return Err("title must be a string"),
    };

    let pinned = match input.get("pinned") {
        None => None,
        Some(Value::Bool(value)) => Some(*value),
        Some(_) => return Err("pinned must be a boolean"),
    };

    let status = match input.get("status") {
        None => None,
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if matches!(trimmed, STATUS_OPEN | STATUS_RESOLVED | STATUS_ARCHIVED) {
                Some(trimmed.to_owned())
            } else {
                return Err("status must be 'open', 'resolved', or 'archived'");
            }
        }
        Some(_) => return Err("status must be a string"),
    };

    let mode = match input.get("mode") {
        None => None,
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed == MODE_ASSISTANT || trimmed == MODE_SUPPORT {
                Some(trimmed.to_owned())
            } else {
                return Err("mode must be 'assistant' or 'support'");
            }
        }
        Some(_) => return Err("mode must be a string"),
    };

    if title.is_none() && pinned.is_none() && status.is_none() && mode.is_none() {
        return Err("at least one field is required");
    }

    Ok(ConversationPatch {
        title,
        pinned,
        status,
        mode,
    })
}

fn parse_prompt_content(input: &Map<String, Value>) -> Result<String, &'static str> {
    let Some(Value::String(raw)) = input.get("content") else {
        return Err("content is required");
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("content is required");
    }
    if trimmed.chars().count() > MAX_PROMPT_CHARS {
        return Err("content must be at most 4000 characters");
    }
    Ok(trimmed.to_owned())
}

fn parse_feedback_rating(input: &Map<String, Value>) -> Result<Option<String>, &'static str> {
    let Some(value) = input.get("rating") else {
        return Err("rating is required");
    };
    match value {
        Value::Null => Ok(None),
        Value::String(raw) if raw == "up" || raw == "down" => Ok(Some(raw.clone())),
        _ => Err("rating must be 'up', 'down', or null"),
    }
}

fn query_param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == name { Some(value) } else { None }
    })
}

fn is_inertia_request(request: &Request) -> bool {
    request.header("x-inertia").is_some()
}

fn inertia_redirect(location: &str) -> Response {
    laravel::http::Redirect::to(location)
        .status(StatusCode::SEE_OTHER)
        .into_response()
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn internal_error(error: &laravel::Error) -> Response {
    tracing::error!(error = %error, "chat request failed");
    error_json(StatusCode::INTERNAL_SERVER_ERROR, "internal chat error")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_relative_href_filters_invalid_urls() {
        assert!(is_safe_relative_href("/dashboard"));
        assert!(is_safe_relative_href("/chat?mode=support"));
        assert!(!is_safe_relative_href("//evil.com"));
        assert!(!is_safe_relative_href("https://evil.com"));
        assert!(!is_safe_relative_href("javascript:alert(1)"));
        assert!(!is_safe_relative_href("/a\nb"));
        assert!(!is_safe_relative_href("/a\rb"));
        assert!(!is_safe_relative_href("/a\\b"));
        assert!(!is_safe_relative_href("/\t/evil.com"));
        assert!(!is_safe_relative_href("/\0/x"));
        assert!(!is_safe_relative_href(""));
        assert!(!is_safe_relative_href("dashboard"));
    }

    #[test]
    fn escape_markdown_inline_neutralizes_formatting_and_links() {
        let raw = "  Foo\n\t*bold* _it_ `code` [link](https://evil.test) <script> \\x  ";
        let escaped = escape_markdown_inline(raw);
        assert_eq!(
            escaped,
            "Foo \\*bold\\* \\_it\\_ \\`code\\` \\[link\\](https://evil.test) \\<script\\> \\\\x"
        );
        assert!(!escaped.contains('\n'));
        assert!(!escaped.contains('\t'));
    }

    #[test]
    fn parse_conversation_patch_rejects_empty_object() {
        let empty = Map::new();
        assert_eq!(
            parse_conversation_patch(&empty).err(),
            Some("at least one field is required")
        );

        let mut with_pinned = Map::new();
        with_pinned.insert("pinned".to_owned(), Value::Bool(true));
        let parsed = parse_conversation_patch(&with_pinned).unwrap();
        assert_eq!(parsed.pinned, Some(true));
    }

    #[test]
    fn ticket_ref_is_deterministic_sup_hex() {
        let id = uuid::Uuid::parse_str("01937c6d-1234-7abc-8def-123456ab12cd").unwrap();
        let reference = format_ticket_ref(id);
        assert_eq!(reference, "SUP-AB12CD");
        assert_eq!(reference.len(), 10);
        assert!(reference.starts_with("SUP-"));
        assert!(
            reference[4..]
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_lowercase())
        );
    }

    #[test]
    fn chunk_utf8_chars_handles_portuguese_and_emoji() {
        let sample = "Ação rápida, café & métricas! 🚀✅ São Paulo — 100%";
        let chunks = chunk_utf8_chars(sample, 16);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|chunk| chunk.chars().count() <= 16));
        assert_eq!(chunks.concat(), sample);
        assert!(chunk_utf8_chars("", 16).is_empty());
    }

    #[test]
    fn auto_title_collapses_whitespace_and_truncates_utf8() {
        let raw = "  Resumo\n\tde   notificações   com   acentuação   e   detalhes   extras   para   ultrapassar   sessenta   e   quatro  ";
        let title = auto_title_from_prompt(raw);
        assert!(!title.contains('\n'));
        assert!(!title.contains("  "));
        assert!(title.chars().count() <= 64);
        assert_eq!(auto_title_from_prompt("  Olá   mundo  "), "Olá mundo");
    }

    #[test]
    fn metadata_dto_deserializes_from_empty_json_object() {
        let meta: ChatMessageMetadataDto = serde_json::from_str("{}").unwrap();
        assert_eq!(meta.mode, None);
        assert!(meta.sources.is_empty());
        assert!(meta.action_links.is_empty());
        assert_eq!(meta.ticket_ref, None);
        assert_eq!(meta.feedback, None);
    }

    #[test]
    fn default_title_matches_all_four_placeholders() {
        assert!(is_default_title("New chat"));
        assert!(is_default_title("Nova conversa"));
        assert!(is_default_title("Support request"));
        assert!(is_default_title("Chamado de suporte"));
        assert!(is_default_title("  Nova conversa  "));
        assert!(!is_default_title("Custom thread"));
    }

    fn conversation(id: &str, mode: &str) -> ChatConversationDto {
        ChatConversationDto {
            id: id.to_owned(),
            account_id: "acct".to_owned(),
            user_id: "user".to_owned(),
            title: format!("thread {id}"),
            mode: mode.to_owned(),
            status: STATUS_OPEN.to_owned(),
            pinned: false,
            message_count: 0,
            last_message_preview: None,
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            updated_at: "2026-01-01T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn select_default_conversation_picks_newest_matching_mode() {
        // `fetch_conversations` returns pinned and newest first.
        let conversations = vec![
            conversation("support-newest", MODE_SUPPORT),
            conversation("assistant-newest", MODE_ASSISTANT),
            conversation("support-older", MODE_SUPPORT),
            conversation("assistant-older", MODE_ASSISTANT),
        ];

        let support = select_default_conversation(&conversations, MODE_SUPPORT);
        assert_eq!(
            support.map(|conv| conv.id),
            Some("support-newest".to_owned())
        );

        let assistant = select_default_conversation(&conversations, MODE_ASSISTANT);
        assert_eq!(
            assistant.map(|conv| conv.id),
            Some("assistant-newest".to_owned())
        );
    }

    #[test]
    fn select_default_conversation_never_mixes_modes() {
        let assistant_only = vec![conversation("a1", MODE_ASSISTANT)];
        assert!(select_default_conversation(&assistant_only, MODE_SUPPORT).is_none());
        assert_eq!(
            select_default_conversation(&assistant_only, MODE_ASSISTANT).map(|conv| conv.id),
            Some("a1".to_owned())
        );

        let support_only = vec![conversation("s1", MODE_SUPPORT)];
        assert!(select_default_conversation(&support_only, MODE_ASSISTANT).is_none());
        assert_eq!(
            select_default_conversation(&support_only, MODE_SUPPORT).map(|conv| conv.id),
            Some("s1".to_owned())
        );

        assert!(select_default_conversation(&[], MODE_ASSISTANT).is_none());
        assert!(select_default_conversation(&[], MODE_SUPPORT).is_none());
    }

    #[test]
    fn provider_registers_chat_and_support_navigation_entries() {
        // `laravel::container::Registrar` has no public constructor, so this
        // exercises the exact helper `ChatServiceProvider::register` calls.
        let mut navigation = NavigationRegistry::default();
        register_navigation(&mut navigation);

        let items = navigation.all();
        assert_eq!(items.len(), 2, "{items:?}");

        let chat = items
            .iter()
            .find(|item| item.id == MODULE_ID)
            .expect("chat nav entry registered");
        assert_eq!(chat.module_id, MODULE_ID);
        assert_eq!(chat.href, "/chat");
        assert_eq!(chat.order, 15);
        assert_eq!(chat.icon, "message-square");
        assert_eq!(chat.required_permission, Some(PERMISSION_READ.to_owned()));

        let support = items
            .iter()
            .find(|item| item.id == SUPPORT_NAV_ID)
            .expect("chat-support nav entry registered");
        assert_ne!(support.id, chat.id);
        assert_eq!(support.module_id, MODULE_ID);
        assert_eq!(support.href, SUPPORT_ROUTE);
        assert_eq!(support.href, "/chat?mode=support");
        assert_eq!(support.order, 16);
        assert_eq!(support.icon, "life-buoy");
        assert_eq!(
            support.required_permission,
            Some(PERMISSION_READ.to_owned())
        );
        assert!(support.order > chat.order);
    }

    #[test]
    fn default_responder_is_the_zero_key_responder_unless_enabled() {
        for raw in [None, Some(""), Some("false"), Some("0"), Some("no"), Some("off")] {
            let responder = build_default_chat_responder(raw);
            assert_eq!(
                responder.name(),
                "WorkspaceChatResponder",
                "{raw:?} must not opt into the AI responder"
            );
        }
    }

    #[test]
    fn enabled_ai_chat_only_selects_the_ai_responder_with_the_feature() {
        for raw in [Some("1"), Some("true"), Some("TRUE"), Some(" yes ")] {
            assert!(parse_ai_chat_enabled(raw), "{raw:?} must opt in");
            let responder = build_default_chat_responder(raw);
            let expected = if cfg!(feature = "ai") {
                "LaravelAiChatResponder"
            } else {
                // Without `--features ai` the opt-in has nothing to call, so the
                // zero-key responder keeps answering instead of failing to build.
                "WorkspaceChatResponder"
            };
            assert_eq!(responder.name(), expected, "{raw:?}");
        }
    }

    #[test]
    fn ai_responder_falls_back_to_the_zero_key_responder() {
        let responder = LaravelAiChatResponder::from_env();
        assert_eq!(responder.name(), "LaravelAiChatResponder");
        assert_eq!(responder.fallback.name(), "WorkspaceChatResponder");

        #[cfg(feature = "ai")]
        {
            let reply = ChatReply {
                content: "from the provider".to_owned(),
                sources: vec!["projects".to_owned()],
                action_links: Vec::new(),
                ticket_ref: None,
            };

            // A provider error and an empty completion both hand the turn to
            // the zero-key responder instead of surfacing a failure.
            assert!(
                LaravelAiChatResponder::accept_ai_reply(Err(laravel::abort_with(
                    StatusCode::BAD_GATEWAY,
                    "provider unavailable"
                )))
                .is_none()
            );
            assert!(LaravelAiChatResponder::accept_ai_reply(Ok(None)).is_none());
            assert_eq!(
                LaravelAiChatResponder::accept_ai_reply(Ok(Some(reply.clone()))),
                Some(reply)
            );
        }
    }

    #[test]
    fn ai_chat_env_values_trim_to_none() {
        // `trimmed_env` is the only place `AI_PROVIDER`/`AI_MODEL` are read, and
        // a blank value must never reach `.provider(..)`/`.model(..)`.
        assert_eq!(trimmed_env("KIT_UNSET_CHAT_ENV_VAR"), None);
        let responder = LaravelAiChatResponder::from_env();
        assert!(responder.provider.as_deref() != Some(""));
        assert!(responder.model.as_deref() != Some(""));
    }
}
