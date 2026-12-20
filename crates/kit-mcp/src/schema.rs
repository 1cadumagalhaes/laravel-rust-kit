//! Bounded, dependency-free JSON Schema validation for tool arguments.
//!
//! MCP servers must reject a tool call whose arguments do not match the
//! declared `inputSchema` before the handler runs. This validator covers the
//! subset of JSON Schema that tool schemas use in practice: `type`, `required`,
//! `properties`, `additionalProperties`, `enum`, nested objects, and array
//! `items`. Recursion is bounded so a hostile schema cannot exhaust the stack.

use serde_json::{Map, Value};

/// Maximum nesting depth the validator walks into a schema.
const MAX_DEPTH: usize = 16;

/// Validate `arguments` against a tool's JSON Schema `inputSchema`.
///
/// # Errors
///
/// Returns a human-readable, argument-free message when the schema is not an
/// object schema, when a required property is missing, when a value does not
/// match its declared type or `enum`, when an undeclared property is present
/// under `additionalProperties: false`, or when nesting exceeds the depth
/// limit. The message names the failing location but never echoes a value, so
/// secrets in arguments are not reflected back to the caller.
pub fn validate_arguments(schema: &Value, arguments: &Value) -> Result<(), String> {
    let Some(schema) = schema.as_object() else {
        return Err("input schema must be a JSON object".to_owned());
    };
    if !declares_type(schema.get("type"), "object") {
        return Err("input schema must declare type \"object\"".to_owned());
    }
    validate_object(schema, arguments, 0, "$")
}

fn validate_object(
    schema: &Map<String, Value>,
    value: &Value,
    depth: usize,
    path: &str,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("{path}: schema nesting exceeds {MAX_DEPTH} levels"));
    }
    let Some(object) = value.as_object() else {
        return Err(format!("{path}: expected an object"));
    };

    if let Some(required) = schema.get("required") {
        let Some(names) = required.as_array() else {
            return Err(format!("{path}: schema `required` must be an array"));
        };
        for name in names {
            let Some(name) = name.as_str() else {
                return Err(format!("{path}: schema `required` must contain strings"));
            };
            if !object.contains_key(name) {
                return Err(format!("{path}.{name}: required property is missing"));
            }
        }
    }

    let properties = schema.get("properties").and_then(Value::as_object);

    if matches!(schema.get("additionalProperties"), Some(Value::Bool(false))) {
        for key in object.keys() {
            let declared = properties.is_some_and(|properties| properties.contains_key(key));
            if !declared {
                return Err(format!(
                    "{path}.{key}: additional properties are not allowed"
                ));
            }
        }
    }

    if let Some(properties) = properties {
        for (name, property_schema) in properties {
            if let Some(property_value) = object.get(name) {
                validate_value(property_schema, property_value, depth + 1, &format!("{path}.{name}"))?;
            }
        }
    }

    Ok(())
}

fn validate_value(
    schema: &Value,
    value: &Value,
    depth: usize,
    path: &str,
) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("{path}: schema nesting exceeds {MAX_DEPTH} levels"));
    }
    let Some(schema) = schema.as_object() else {
        return Err(format!("{path}: property schema must be a JSON object"));
    };

    if let Some(type_declaration) = schema.get("type")
        && !value_matches_type(type_declaration, value)
    {
        return Err(format!(
            "{path}: expected type {}",
            render_type(type_declaration)
        ));
    }

    if let Some(enum_values) = schema.get("enum") {
        let Some(enum_values) = enum_values.as_array() else {
            return Err(format!("{path}: schema `enum` must be an array"));
        };
        if !enum_values.contains(value) {
            return Err(format!(
                "{path}: value is not one of the allowed enum values"
            ));
        }
    }

    if value.is_object()
        && (schema.contains_key("properties")
            || schema.contains_key("required")
            || schema.contains_key("additionalProperties"))
    {
        validate_object(schema, value, depth, path)?;
    }

    if let Some(items) = schema.get("items")
        && let Some(array) = value.as_array()
    {
        if !items.is_object() {
            return Err(format!(
                "{path}: tuple-form `items` schemas are not supported"
            ));
        }
        for (index, item) in array.iter().enumerate() {
            validate_value(items, item, depth + 1, &format!("{path}[{index}]"))?;
        }
    }

    Ok(())
}

fn declares_type(declaration: Option<&Value>, expected: &str) -> bool {
    match declaration {
        Some(Value::String(name)) => name == expected,
        Some(Value::Array(names)) => names
            .iter()
            .any(|name| name.as_str().is_some_and(|name| name == expected)),
        _ => false,
    }
}

fn value_matches_type(declaration: &Value, value: &Value) -> bool {
    match declaration {
        Value::String(name) => matches_type_name(name, value),
        Value::Array(names) => names.iter().any(|name| {
            name.as_str()
                .is_some_and(|name| matches_type_name(name, value))
        }),
        _ => false,
    }
}

fn matches_type_name(name: &str, value: &Value) -> bool {
    match name {
        "string" => value.is_string(),
        "integer" => is_integer(value),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "null" => value.is_null(),
        // Unknown type keywords fail closed.
        _ => false,
    }
}

fn is_integer(value: &Value) -> bool {
    let Some(number) = value.as_number() else {
        return false;
    };
    if number.is_i64() || number.is_u64() {
        return true;
    }
    number
        .as_f64()
        .is_some_and(|float| float.is_finite() && float.fract() == 0.0)
}

fn render_type(declaration: &Value) -> String {
    match declaration {
        Value::String(name) => format!("\"{name}\""),
        Value::Array(names) => {
            let rendered: Vec<String> = names
                .iter()
                .map(|name| match name.as_str() {
                    Some(name) => format!("\"{name}\""),
                    None => "invalid".to_owned(),
                })
                .collect();
            rendered.join(" or ")
        }
        _ => "invalid".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn object_schema(properties: Value, required: Value) -> Value {
        let mut schema = Map::new();
        schema.insert("type".to_owned(), Value::String("object".to_owned()));
        schema.insert("properties".to_owned(), properties);
        schema.insert("required".to_owned(), required);
        Value::Object(schema)
    }

    #[test]
    fn accepts_a_valid_object() {
        let schema = object_schema(json!({
                "name": { "type": "string" },
                "count": { "type": "integer" },
            }),
            json!(["name"]),
        );
        assert!(validate_arguments(&schema, &json!({ "name": "Ada", "count": 3 })).is_ok());
    }

    #[test]
    fn rejects_a_missing_required_property() {
        let schema = object_schema(json!({ "name": { "type": "string" } }), json!(["name"]));
        let error = validate_arguments(&schema, &json!({})).expect_err("missing required");
        assert!(error.contains("$.name"), "{error}");
        assert!(error.contains("required"), "{error}");
    }

    #[test]
    fn rejects_a_wrong_primitive_type() {
        let schema = object_schema(json!({ "name": { "type": "string" } }), json!([]));
        let error = validate_arguments(&schema, &json!({ "name": 5 })).expect_err("wrong type");
        assert!(error.contains("expected type \"string\""), "{error}");

        let boolean_schema = object_schema(json!({ "flag": { "type": "boolean" } }), json!([]));
        assert!(validate_arguments(&boolean_schema, &json!({ "flag": "yes" })).is_err());
        assert!(validate_arguments(&boolean_schema, &json!({ "flag": true })).is_ok());
    }

    #[test]
    fn distinguishes_integers_from_floats() {
        let schema = object_schema(json!({ "count": { "type": "integer" } }), json!([]));
        assert!(validate_arguments(&schema, &json!({ "count": 2 })).is_ok());
        assert!(validate_arguments(&schema, &json!({ "count": 2.0 })).is_ok());
        assert!(validate_arguments(&schema, &json!({ "count": 2.5 })).is_err());

        let number_schema = object_schema(json!({ "ratio": { "type": "number" } }), json!([]));
        assert!(validate_arguments(&number_schema, &json!({ "ratio": 1.25 })).is_ok());
        assert!(validate_arguments(&number_schema, &json!({ "ratio": "1.25" })).is_err());
    }

    #[test]
    fn accepts_nullable_type_unions() {
        let schema = object_schema(json!({ "note": { "type": ["string", "null"] } }),
            json!(["note"]),
        );
        assert!(validate_arguments(&schema, &json!({ "note": null })).is_ok());
        assert!(validate_arguments(&schema, &json!({ "note": "hi" })).is_ok());
        assert!(validate_arguments(&schema, &json!({ "note": 1 })).is_err());
    }

    #[test]
    fn rejects_an_enum_mismatch() {
        let schema = object_schema(json!({ "mode": { "type": "string", "enum": ["safe", "fast"] } }),
            json!([]),
        );
        assert!(validate_arguments(&schema, &json!({ "mode": "safe" })).is_ok());
        let error = validate_arguments(&schema, &json!({ "mode": "reckless" })).expect_err("enum");
        assert!(error.contains("enum"), "{error}");
    }

    #[test]
    fn enforces_additional_properties_false() {
        let schema = json!({
            "type": "object",
            "properties": { "name": { "type": "string" } },
            "additionalProperties": false,
        });
        assert!(validate_arguments(&schema, &json!({ "name": "Ada" })).is_ok());
        let error = validate_arguments(&schema, &json!({ "name": "Ada", "extra": 1 }))
            .expect_err("additional properties");
        assert!(error.contains("$.extra"), "{error}");
    }

    #[test]
    fn validates_nested_objects_and_array_items() {
        let schema = json!({
            "type": "object",
            "properties": {
                "filter": {
                    "type": "object",
                    "properties": { "q": { "type": "string" } },
                    "required": ["q"],
                    "additionalProperties": false,
                },
                "ids": {
                    "type": "array",
                    "items": { "type": "string" },
                },
            },
            "required": ["ids"],
        });
        assert!(
            validate_arguments(&schema, &json!({ "ids": ["a", "b"], "filter": { "q": "x" } }))
                .is_ok()
        );
        let nested = validate_arguments(&schema, &json!({ "ids": [], "filter": { "q": 1 } }))
            .expect_err("nested type");
        assert!(nested.contains("$.filter.q"), "{nested}");
        let items = validate_arguments(&schema, &json!({ "ids": ["a", 2] }))
            .expect_err("array item");
        assert!(items.contains("$.ids[1]"), "{items}");
    }

    #[test]
    fn rejects_non_object_schemas_and_non_object_arguments() {
        assert!(validate_arguments(&json!("nope"), &json!({})).is_err());
        assert!(validate_arguments(&json!({ "type": "string" }), &json!({})).is_err());
        let schema = object_schema(json!({}), json!([]));
        let error = validate_arguments(&schema, &json!([])).expect_err("non-object arguments");
        assert!(error.contains("expected an object"), "{error}");
    }

    #[test]
    fn bounds_recursion() {
        let mut schema = json!({ "type": "object", "properties": {} });
        let mut value = json!({});
        for _ in 0..(MAX_DEPTH + 4) {
            schema = json!({ "type": "object", "properties": { "next": schema } });
            value = json!({ "next": value });
        }
        let error = validate_arguments(&schema, &value).expect_err("too deep");
        assert!(error.contains("nesting exceeds"), "{error}");
    }
}
