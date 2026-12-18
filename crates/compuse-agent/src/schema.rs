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
    let coord = json!({"type": "integer"});
    let click_point = action(
        json!({"const": "click_point"}),
        &[("x", coord.clone()), ("y", coord.clone())],
    );
    let drag = action(
        json!({"const": "drag"}),
        &[
            ("from_x", coord.clone()),
            ("from_y", coord.clone()),
            ("to_x", coord.clone()),
            ("to_y", coord),
        ],
    );
    let switch_app = action(
        json!({"const": "switch_app"}),
        &[("app", json!({"type": "string"}))],
    );
    let type_text = action(
        json!({"const": "type_text"}),
        &[("text", json!({"type": "string"}))],
    );
    json!({
        "type": "object",
        "properties": {
            "snapshot": {"type": "string"},
            "status": {"type": "string", "enum": ["continue", "done", "give_up"]},
            "actions": {"type": "array", "items": {"anyOf": [targeted, set_value, scroll, key, navigate, tool, click_point, drag, switch_app, type_text]}},
        },
        "required": ["snapshot", "status", "actions"],
        "additionalProperties": false,
    })
}
