use serde_json::{Value, json};

fn action(kind: Value, extra: &[(&str, Value)]) -> Value {
    let mut properties = serde_json::Map::new();
    properties.insert("do".to_owned(), kind);
    let mut required = vec![json!("do")];
    for (name, schema) in extra {
        properties.insert((*name).to_owned(), schema.clone());
        required.push(json!(name));
    }
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

pub fn plan_schema() -> Value {
    let reference = json!({"type": "string"});
    let targeted = action(
        json!({"type": "string", "enum": ["invoke", "focus", "toggle", "expand", "collapse", "select", "scroll_into_view"]}),
        &[("ref", reference.clone())],
    );
    let set_value = action(
        json!({"const": "set_value"}),
        &[
            ("ref", reference.clone()),
            ("text", json!({"type": "string"})),
        ],
    );
    let scroll = action(
        json!({"const": "scroll"}),
        &[
            ("ref", reference),
            (
                "direction",
                json!({"type": "string", "enum": ["up", "down", "left", "right"]}),
            ),
        ],
    );
    let key = action(
        json!({"const": "key"}),
        &[("keys", json!({"type": "string"}))],
    );
    let navigate = action(
        json!({"const": "navigate"}),
        &[
            ("ref", json!({"type": "string"})),
            ("url", json!({"type": "string"})),
        ],
    );
    let tool = action(
        json!({"const": "tool"}),
        &[
            ("name", json!({"type": "string"})),
            ("args", json!({"type": "string"})),
        ],
    );
    json!({
        "type": "object",
        "properties": {
            "snapshot": {"type": "string"},
            "status": {"type": "string", "enum": ["continue", "done", "give_up", "more"]},
            "actions": {"type": "array", "items": {"anyOf": [targeted, set_value, scroll, key, navigate, tool]}},
        },
        "required": ["snapshot", "status", "actions"],
        "additionalProperties": false,
    })
}
