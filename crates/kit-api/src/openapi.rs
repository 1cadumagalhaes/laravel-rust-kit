//! Deterministic OpenAPI 3.1 document generation and route registry.

use std::collections::BTreeMap;

use laravel::container::Registrar;
use serde_json::{Map, Value, json};

/// HTTP methods supported by registered API routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HttpMethod {
    /// `GET`
    Get,
    /// `POST`
    Post,
    /// `PUT`
    Put,
    /// `PATCH`
    Patch,
    /// `DELETE`
    Delete,
}

impl HttpMethod {
    /// Lowercase OpenAPI path item method key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Post => "post",
            Self::Put => "put",
            Self::Patch => "patch",
            Self::Delete => "delete",
        }
    }
}

/// Location of an OpenAPI parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpenApiParameterIn {
    /// Path parameter.
    Path,
    /// Query string parameter.
    Query,
    /// Request header parameter.
    Header,
}

impl OpenApiParameterIn {
    /// OpenAPI `in` value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Header => "header",
        }
    }
}

/// Description of one OpenAPI parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApiParameterSpec {
    /// Parameter name.
    pub name: String,
    /// Parameter location.
    pub location: OpenApiParameterIn,
    /// Whether the parameter is required.
    pub required: bool,
    /// Optional description.
    pub description: Option<String>,
    /// JSON Schema for the parameter value.
    pub schema: Value,
}

impl OpenApiParameterSpec {
    /// Build a parameter with a string schema. Path parameters default to
    /// required; query and header parameters default to optional.
    #[must_use]
    pub fn new(name: impl Into<String>, location: OpenApiParameterIn) -> Self {
        Self {
            name: name.into(),
            location,
            required: matches!(location, OpenApiParameterIn::Path),
            description: None,
            schema: json!({ "type": "string" }),
        }
    }

    /// Set whether the parameter is required.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Attach a description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Replace the parameter schema.
    #[must_use]
    pub fn with_schema(mut self, schema: Value) -> Self {
        self.schema = schema;
        self
    }
}

/// Description of an OpenAPI request body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApiBodySpec {
    /// Optional description.
    pub description: Option<String>,
    /// Whether the body is required.
    pub required: bool,
    /// Media type of the body.
    pub content_type: String,
    /// JSON Schema for the body.
    pub schema: Value,
}

impl OpenApiBodySpec {
    /// Build a required `application/json` request body.
    #[must_use]
    pub fn json(schema: Value) -> Self {
        Self {
            description: None,
            required: true,
            content_type: "application/json".to_owned(),
            schema,
        }
    }

    /// Attach a description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set whether the body is required.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Override the media type.
    #[must_use]
    pub fn with_content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = content_type.into();
        self
    }
}

/// Description of one OpenAPI response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApiResponseSpec {
    /// HTTP status code.
    pub status: u16,
    /// Response description.
    pub description: String,
    /// Optional response media type.
    pub content_type: Option<String>,
    /// Optional response JSON Schema.
    pub schema: Option<Value>,
    /// Response headers mapped to OpenAPI header objects.
    pub headers: BTreeMap<String, Value>,
}

impl OpenApiResponseSpec {
    /// Build a JSON response with the given schema.
    #[must_use]
    pub fn json(status: u16, description: impl Into<String>, schema: Value) -> Self {
        Self {
            status,
            description: description.into(),
            content_type: Some("application/json".to_owned()),
            schema: Some(schema),
            headers: BTreeMap::new(),
        }
    }

    /// Build a response without a body.
    #[must_use]
    pub fn empty(status: u16, description: impl Into<String>) -> Self {
        Self {
            status,
            description: description.into(),
            content_type: None,
            schema: None,
            headers: BTreeMap::new(),
        }
    }

    /// Document a response header.
    #[must_use]
    pub fn with_header(mut self, name: impl Into<String>, header: Value) -> Self {
        self.headers.insert(name.into(), header);
        self
    }
}

/// Description of one API route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiRouteSpec {
    /// HTTP method.
    pub method: HttpMethod,
    /// Route path template.
    pub path: String,
    /// Optional operation id.
    pub operation_id: Option<String>,
    /// Optional summary.
    pub summary: Option<String>,
    /// Optional description.
    pub description: Option<String>,
    /// Optional tags.
    pub tags: Vec<String>,
    /// Whether bearer authentication is required.
    pub requires_auth: bool,
    /// Scopes required to call the operation.
    pub required_scopes: Vec<String>,
    /// Parameters.
    pub parameters: Vec<OpenApiParameterSpec>,
    /// Optional request body.
    pub request_body: Option<OpenApiBodySpec>,
    /// Responses.
    pub responses: Vec<OpenApiResponseSpec>,
}

impl ApiRouteSpec {
    /// Build a public route description.
    #[must_use]
    pub fn new(method: HttpMethod, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            operation_id: None,
            summary: None,
            description: None,
            tags: Vec::new(),
            requires_auth: false,
            required_scopes: Vec::new(),
            parameters: Vec::new(),
            request_body: None,
            responses: Vec::new(),
        }
    }

    /// Set the operation id.
    #[must_use]
    pub fn with_operation_id(mut self, operation_id: impl Into<String>) -> Self {
        self.operation_id = Some(operation_id.into());
        self
    }

    /// Set the summary.
    #[must_use]
    pub fn with_summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Set the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add a tag.
    #[must_use]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    /// Mark the route as requiring bearer authentication.
    #[must_use]
    pub fn with_auth(mut self, requires_auth: bool) -> Self {
        self.requires_auth = requires_auth;
        self
    }

    /// Require one permission scope for the route.
    #[must_use]
    pub fn require_scope(mut self, scope: impl Into<String>) -> Self {
        self.required_scopes.push(scope.into());
        self
    }

    /// Replace required scopes.
    #[must_use]
    pub fn with_required_scopes(
        mut self,
        scopes: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.required_scopes = scopes.into_iter().map(Into::into).collect();
        self
    }

    /// Add a parameter.
    #[must_use]
    pub fn with_parameter(mut self, parameter: OpenApiParameterSpec) -> Self {
        self.parameters.push(parameter);
        self
    }

    /// Set the request body.
    #[must_use]
    pub fn with_request_body(mut self, body: OpenApiBodySpec) -> Self {
        self.request_body = Some(body);
        self
    }

    /// Add a response.
    #[must_use]
    pub fn with_response(mut self, response: OpenApiResponseSpec) -> Self {
        self.responses.push(response);
        self
    }

    fn is_protected(&self) -> bool {
        self.requires_auth || !self.required_scopes.is_empty()
    }
}

/// Document metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenApiInfo {
    /// API title.
    pub title: String,
    /// API version.
    pub version: String,
    /// Optional API description.
    pub description: Option<String>,
}

impl OpenApiInfo {
    /// Build info metadata.
    #[must_use]
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            description: None,
        }
    }

    /// Attach a description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

fn error_response_schema() -> Value {
    json!({ "$ref": "#/components/schemas/ErrorResponse" })
}

fn rate_limit_error_response() -> Value {
    json!({ "$ref": "#/components/schemas/RateLimitErrorResponse" })
}

fn default_error_response(description: &str) -> Value {
    json!({
        "description": description,
        "content": {
            "application/json": {
                "schema": error_response_schema()
            }
        }
    })
}

fn default_rate_limit_response() -> Value {
    let mut headers = Map::new();
    for (name, description) in [
        ("X-RateLimit-Limit", "Requests allowed in the current window"),
        ("X-RateLimit-Remaining", "Requests remaining in the current window"),
        ("X-RateLimit-Reset", "Unix epoch second when the window resets"),
        ("Retry-After", "Seconds to wait before retrying"),
    ] {
        headers.insert(
            name.to_owned(),
            json!({
                "description": description,
                "schema": { "type": "integer", "minimum": 0 }
            }),
        );
    }
    json!({
        "description": "Too Many Requests",
        "headers": Value::Object(headers),
        "content": {
            "application/json": {
                "schema": rate_limit_error_response()
            }
        }
    })
}

fn render_parameter(parameter: &OpenApiParameterSpec) -> Value {
    let mut object = Map::new();
    object.insert("name".to_owned(), json!(parameter.name));
    object.insert(
        "in".to_owned(),
        json!(parameter.location.as_str()),
    );
    object.insert(
        "required".to_owned(),
        json!(parameter.required || matches!(parameter.location, OpenApiParameterIn::Path)),
    );
    if let Some(description) = &parameter.description {
        object.insert("description".to_owned(), json!(description));
    }
    object.insert("schema".to_owned(), parameter.schema.clone());
    Value::Object(object)
}

fn render_request_body(body: &OpenApiBodySpec) -> Value {
    let mut object = Map::new();
    if let Some(description) = &body.description {
        object.insert("description".to_owned(), json!(description));
    }
    object.insert("required".to_owned(), json!(body.required));
    let mut content = Map::new();
    content.insert(
        body.content_type.clone(),
        json!({ "schema": body.schema }),
    );
    object.insert("content".to_owned(), Value::Object(content));
    Value::Object(object)
}

fn render_response(response: &OpenApiResponseSpec) -> Value {
    let mut object = Map::new();
    object.insert("description".to_owned(), json!(response.description));
    if let Some(schema) = &response.schema {
        let content_type = response
            .content_type
            .as_deref()
            .unwrap_or("application/json");
        let mut content = Map::new();
        content.insert(
            content_type.to_owned(),
            json!({ "schema": schema }),
        );
        object.insert("content".to_owned(), Value::Object(content));
    }
    if !response.headers.is_empty() {
        let headers: Map<String, Value> = response
            .headers
            .iter()
            .map(|(name, header)| (name.clone(), header.clone()))
            .collect();
        object.insert("headers".to_owned(), Value::Object(headers));
    }
    Value::Object(object)
}

fn render_operation(route: &ApiRouteSpec) -> Value {
    let protected = route.is_protected();
    let mut operation = Map::new();
    if let Some(operation_id) = &route.operation_id {
        operation.insert("operationId".to_owned(), json!(operation_id));
    }
    if let Some(summary) = &route.summary {
        operation.insert("summary".to_owned(), json!(summary));
    }
    if let Some(description) = &route.description {
        operation.insert("description".to_owned(), json!(description));
    }
    if !route.tags.is_empty() {
        operation.insert("tags".to_owned(), json!(route.tags));
    }
    if protected {
        operation.insert(
            "security".to_owned(),
            json!([{ "bearerAuth": [] }]),
        );
        let mut required_scopes = route.required_scopes.clone();
        required_scopes.sort();
        required_scopes.dedup();
        operation.insert(
            "x-required-scopes".to_owned(),
            json!(required_scopes),
        );
    }
    if !route.parameters.is_empty() {
        operation.insert(
            "parameters".to_owned(),
            Value::Array(route.parameters.iter().map(render_parameter).collect()),
        );
    }
    if let Some(body) = &route.request_body {
        operation.insert("requestBody".to_owned(), render_request_body(body));
    }

    let mut responses: BTreeMap<String, Value> = BTreeMap::new();
    for response in &route.responses {
        responses.insert(response.status.to_string(), render_response(response));
    }
    if responses.is_empty() {
        responses.insert("200".to_owned(), json!({ "description": "OK" }));
    }
    if protected {
        responses
            .entry("401".to_owned())
            .or_insert_with(|| default_error_response("Unauthorized"));
        responses
            .entry("403".to_owned())
            .or_insert_with(|| default_error_response("Forbidden"));
        responses
            .entry("429".to_owned())
            .or_insert_with(default_rate_limit_response);
    }
    let responses_object: Map<String, Value> = responses.into_iter().collect();
    operation.insert("responses".to_owned(), Value::Object(responses_object));
    Value::Object(operation)
}

/// Build a deterministic OpenAPI 3.1 document from `info` and `routes`.
///
/// Paths and methods are stored in `BTreeMap`s so route ordering in the input
/// never changes the rendered bytes.
#[must_use]
pub fn build_openapi_document(info: &OpenApiInfo, routes: &[ApiRouteSpec]) -> Value {
    let mut paths: BTreeMap<String, BTreeMap<String, Value>> = BTreeMap::new();
    for route in routes {
        paths
            .entry(route.path.clone())
            .or_default()
            .insert(route.method.as_str().to_owned(), render_operation(route));
    }
    let paths_value: Map<String, Value> = paths
        .into_iter()
        .map(|(path, methods)| {
            let methods_value: Map<String, Value> = methods.into_iter().collect();
            (path, Value::Object(methods_value))
        })
        .collect();

    let mut info_object = Map::new();
    info_object.insert("title".to_owned(), json!(info.title));
    info_object.insert("version".to_owned(), json!(info.version));
    if let Some(description) = &info.description {
        info_object.insert("description".to_owned(), json!(description));
    }

    let components = json!({
        "securitySchemes": {
            "bearerAuth": {
                "type": "http",
                "scheme": "bearer",
                "bearerFormat": "API Key"
            }
        },
        "schemas": {
            "ErrorResponse": {
                "type": "object",
                "required": ["error"],
                "properties": {
                    "error": { "type": "string" }
                }
            },
            "RateLimitErrorResponse": {
                "type": "object",
                "required": ["error", "retryAfter"],
                "properties": {
                    "error": { "type": "string" },
                    "retryAfter": { "type": "integer", "minimum": 1 }
                }
            }
        }
    });

    let mut root = Map::new();
    root.insert("openapi".to_owned(), json!("3.1.0"));
    root.insert("info".to_owned(), Value::Object(info_object));
    root.insert("paths".to_owned(), Value::Object(paths_value));
    root.insert("components".to_owned(), components);
    Value::Object(root)
}

/// Registry of API routes used to render the OpenAPI document.
#[derive(Debug, Clone, Default)]
pub struct OpenApiRegistry {
    info: OpenApiInfo,
    routes: Vec<ApiRouteSpec>,
}

impl OpenApiRegistry {
    /// Create a registry with default info metadata.
    #[must_use]
    pub fn new() -> Self {
        Self {
            info: OpenApiInfo::new("API", "1.0.0"),
            routes: Vec::new(),
        }
    }

    /// Set the document info metadata.
    pub fn set_info(&mut self, info: OpenApiInfo) -> &mut Self {
        self.info = info;
        self
    }

    /// Register a route description.
    pub fn register(&mut self, route: ApiRouteSpec) -> &mut Self {
        self.routes.push(route);
        self
    }

    /// The configured info metadata.
    #[must_use]
    pub const fn info(&self) -> &OpenApiInfo {
        &self.info
    }

    /// The registered routes.
    #[must_use]
    pub fn routes(&self) -> &[ApiRouteSpec] {
        &self.routes
    }

    /// Render the deterministic OpenAPI 3.1 document.
    #[must_use]
    pub fn document(&self) -> Value {
        build_openapi_document(&self.info, &self.routes)
    }
}

impl Default for OpenApiInfo {
    fn default() -> Self {
        Self::new("API", "1.0.0")
    }
}

/// `Registrar` extension exposing the [`OpenApiRegistry`] builder.
pub trait OpenApiRegistryExt {
    /// The OpenAPI registry collected during `register`.
    fn openapi(&mut self) -> &mut OpenApiRegistry;
}

impl OpenApiRegistryExt for Registrar {
    fn openapi(&mut self) -> &mut OpenApiRegistry {
        self.builder::<OpenApiRegistry>()
    }
}

#[cfg(test)]
mod tests {
    use laravel::Application;
    use laravel::config::Env;

    use super::*;

    fn sample_routes() -> Vec<ApiRouteSpec> {
        vec![
            ApiRouteSpec::new(HttpMethod::Post, "/api/items")
                .with_operation_id("createItem")
                .with_summary("Create an item")
                .with_description("Requires notes.write")
                .with_tag("items")
                .require_scope("notes.write")
                .with_parameter(
                    OpenApiParameterSpec::new("x-trace", OpenApiParameterIn::Header)
                        .with_description("Trace id"),
                )
                .with_parameter(OpenApiParameterSpec::new("dry_run", OpenApiParameterIn::Query))
                .with_request_body(OpenApiBodySpec::json(json!({
                    "type": "object",
                    "properties": { "name": { "type": "string" } }
                })))
                .with_response(OpenApiResponseSpec::json(
                    201,
                    "Created",
                    json!({ "type": "object" }),
                )),
            ApiRouteSpec::new(HttpMethod::Get, "/api/items/{id}")
                .with_auth(true)
                .with_parameter(OpenApiParameterSpec::new("id", OpenApiParameterIn::Path))
                .with_response(OpenApiResponseSpec::empty(204, "No Content")),
            ApiRouteSpec::new(HttpMethod::Get, "/api/health")
                .with_operation_id("health")
                .with_response(OpenApiResponseSpec::json(
                    200,
                    "OK",
                    json!({ "type": "object" }),
                )),
        ]
    }

    #[test]
    fn document_is_openapi_31_with_bearer_security_and_error_schemas() {
        let info = OpenApiInfo::new("Kit API", "2.1.0").with_description("Test document");
        let document = build_openapi_document(&info, &sample_routes());

        assert_eq!(document["openapi"], "3.1.0");
        assert_eq!(document["info"]["title"], "Kit API");
        assert_eq!(document["info"]["version"], "2.1.0");
        assert_eq!(document["info"]["description"], "Test document");
        assert_eq!(
            document["components"]["securitySchemes"]["bearerAuth"],
            json!({ "type": "http", "scheme": "bearer", "bearerFormat": "API Key" })
        );
        assert_eq!(
            document["components"]["schemas"]["ErrorResponse"]["required"],
            json!(["error"])
        );
        assert_eq!(
            document["components"]["schemas"]["RateLimitErrorResponse"]["required"],
            json!(["error", "retryAfter"])
        );
        assert_eq!(document["paths"]["/api/health"]["get"]["operationId"], "health");
        assert!(
            document["paths"].get("/api/unknown").is_none(),
            "only registered paths appear"
        );
    }

    #[test]
    fn protected_routes_declare_security_scopes_and_default_error_responses() {
        let info = OpenApiInfo::default();
        let document = build_openapi_document(&info, &sample_routes());

        let protected = &document["paths"]["/api/items"]["post"];
        assert_eq!(protected["security"], json!([{ "bearerAuth": [] }]));
        assert_eq!(protected["x-required-scopes"], json!(["notes.write"]));
        assert_eq!(protected["responses"]["201"]["description"], "Created");
        assert_eq!(protected["responses"]["401"]["description"], "Unauthorized");
        assert_eq!(protected["responses"]["403"]["description"], "Forbidden");
        assert_eq!(
            protected["responses"]["429"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/RateLimitErrorResponse"
        );
        let headers = &protected["responses"]["429"]["headers"];
        for header in [
            "X-RateLimit-Limit",
            "X-RateLimit-Remaining",
            "X-RateLimit-Reset",
            "Retry-After",
        ] {
            assert!(headers.get(header).is_some(), "missing 429 header {header}");
        }
        assert_eq!(
            protected["parameters"][0]["in"],
            "header"
        );
        assert_eq!(protected["parameters"][0]["required"], false);
        assert_eq!(protected["requestBody"]["content"]["application/json"]["schema"]["type"], "object");

        let auth_only = &document["paths"]["/api/items/{id}"]["get"];
        assert_eq!(auth_only["security"], json!([{ "bearerAuth": [] }]));
        assert_eq!(auth_only["x-required-scopes"], json!([]));
        assert_eq!(auth_only["parameters"][0]["required"], true);
        assert_eq!(auth_only["responses"]["204"]["description"], "No Content");
        assert_eq!(auth_only["responses"]["401"]["description"], "Unauthorized");

        let public = &document["paths"]["/api/health"]["get"];
        assert!(public.get("security").is_none());
        assert!(public.get("x-required-scopes").is_none());
        assert!(public["responses"].get("401").is_none());
        assert!(public["responses"].get("403").is_none());
        assert!(public["responses"].get("429").is_none());
    }

    #[test]
    fn document_generation_is_deterministic_regardless_of_route_order() {
        let info = OpenApiInfo::new("Kit API", "1.0.0");
        let forward = build_openapi_document(&info, &sample_routes());
        let mut reversed_routes = sample_routes();
        reversed_routes.reverse();
        let reversed = build_openapi_document(&info, &reversed_routes);
        assert_eq!(forward, reversed);
        assert_eq!(
            serde_json::to_string(&forward).unwrap(),
            serde_json::to_string(&reversed).unwrap()
        );
    }

    #[tokio::test]
    async fn registry_persists_via_registrar_extension() {
        let app = Application::configure()
            .replace_env(Env::default())
            .with_providers(|providers| {
                providers.add(RegistryTestProvider);
            })
            .create();
        app.boot().await.expect("boot");

        let registry = app.resolve::<OpenApiRegistry>().await;
        assert_eq!(registry.info().title, "Registered API");
        assert_eq!(registry.routes().len(), 1);
        let document = registry.document();
        assert_eq!(document["openapi"], "3.1.0");
        assert_eq!(document["paths"]["/ping"]["get"]["operationId"], "ping");
    }

    struct RegistryTestProvider;

    impl laravel::foundation::ServiceProvider for RegistryTestProvider {
        fn register(&self, app: &mut Registrar) {
            let registry = app.openapi();
            registry.set_info(OpenApiInfo::new("Registered API", "1.0.0"));
            registry.register(
                ApiRouteSpec::new(HttpMethod::Get, "/ping")
                    .with_operation_id("ping")
                    .with_response(OpenApiResponseSpec::empty(200, "OK")),
            );
        }
    }
}
