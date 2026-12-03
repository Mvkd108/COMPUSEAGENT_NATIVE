use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Validation {
    Valid,
    Invalid(String),
    Unsupported(String),
}

const ANNOTATION_KEYWORDS: [&str; 10] = [
    "$schema",
    "$id",
    "$comment",
    "title",
    "description",
    "default",
    "examples",
    "format",
    "deprecated",
    "readOnly",
];

const SUPPORTED_DIALECTS: [&str; 3] = [
    "https://json-schema.org/draft/2020-12/schema",
    "http://json-schema.org/draft-07/schema#",
    "http://json-schema.org/draft-07/schema",
];

type Rule = fn(&Map<String, Value>, &Value, &str) -> Validation;

pub fn validate(schema: &Value, arguments: &Value) -> Validation {
    let Some(root) = schema.as_object() else {
        return Validation::Invalid("the input schema is not an object".to_owned());
    };
    if root.get("type").and_then(Value::as_str) != Some("object") {
        return Validation::Invalid("the input schema root is not type object".to_owned());
    }
    if let Some(dialect) = root.get("$schema").and_then(Value::as_str)
        && !SUPPORTED_DIALECTS.contains(&dialect)
    {
        return Validation::Unsupported(format!("schema dialect {dialect}"));
    }
    check(root, arguments, "arguments")
}

fn check(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    for keyword in schema.keys() {
        if !is_supported(keyword) {
            return Validation::Unsupported(format!("keyword {keyword} at {path}"));
        }
    }
    let rules: [Rule; 6] = [
        check_type,
        check_enum,
        check_string,
        check_number,
        check_object,
        check_array,
    ];
    rules
        .iter()
        .map(|rule| rule(schema, value, path))
        .find(|outcome| *outcome != Validation::Valid)
        .unwrap_or(Validation::Valid)
}

fn is_supported(keyword: &str) -> bool {
    ANNOTATION_KEYWORDS.contains(&keyword)
        || matches!(
            keyword,
            "type"
                | "enum"
                | "const"
                | "properties"
                | "required"
                | "additionalProperties"
                | "items"
                | "minItems"
                | "maxItems"
                | "minLength"
                | "maxLength"
                | "minimum"
                | "maximum"
        )
}

fn type_matches(name: &str, value: &Value) -> Option<bool> {
    Some(match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => {
            value.is_i64()
                || value.is_u64()
                || value
                    .as_f64()
                    .is_some_and(|n| n.fract() == 0.0 && n.is_finite())
        }
        _ => return None,
    })
}

fn check_type(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    let names: Vec<&str> = match schema.get("type") {
        None => return Validation::Valid,
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        Some(_) => return Validation::Unsupported(format!("type form at {path}")),
    };
    let mut matched = false;
    for name in &names {
        match type_matches(name, value) {
            None => return Validation::Unsupported(format!("type {name} at {path}")),
            Some(true) => matched = true,
            Some(false) => {}
        }
    }
    if matched {
        Validation::Valid
    } else {
        Validation::Invalid(format!("{path} must be {}", names.join(" or ")))
    }
}

fn check_enum(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    if let Some(constant) = schema.get("const")
        && constant != value
    {
        return Validation::Invalid(format!("{path} must equal {constant}"));
    }
    match schema.get("enum").and_then(Value::as_array) {
        Some(options) if !options.contains(value) => {
            Validation::Invalid(format!("{path} is not one of the allowed values"))
        }
        _ => Validation::Valid,
    }
}

fn bound(schema: &Map<String, Value>, key: &str) -> Option<f64> {
    schema.get(key).and_then(Value::as_f64)
}

fn check_string(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    let Some(text) = value.as_str() else {
        return Validation::Valid;
    };
    let length = f64::from(u32::try_from(text.chars().count()).unwrap_or(u32::MAX));
    if bound(schema, "minLength").is_some_and(|min| length < min) {
        return Validation::Invalid(format!("{path} is too short"));
    }
    if bound(schema, "maxLength").is_some_and(|max| length > max) {
        return Validation::Invalid(format!("{path} is too long"));
    }
    Validation::Valid
}

fn check_number(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    let Some(number) = value.as_f64() else {
        return Validation::Valid;
    };
    if bound(schema, "minimum").is_some_and(|min| number < min) {
        return Validation::Invalid(format!("{path} is below the minimum"));
    }
    if bound(schema, "maximum").is_some_and(|max| number > max) {
        return Validation::Invalid(format!("{path} is above the maximum"));
    }
    Validation::Valid
}

fn check_object(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    let Some(object) = value.as_object() else {
        return Validation::Valid;
    };
    let properties = schema.get("properties").and_then(Value::as_object);
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required.iter().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                return Validation::Invalid(format!("{path}.{key} is required"));
            }
        }
    }
    for (key, item) in object {
        let child = format!("{path}.{key}");
        let outcome = match properties.and_then(|known| known.get(key)) {
            Some(Value::Object(sub)) => check(sub, item, &child),
            Some(Value::Bool(true)) => Validation::Valid,
            Some(Value::Bool(false)) => Validation::Invalid(format!("{child} is not allowed")),
            Some(_) => Validation::Unsupported(format!("property schema at {child}")),
            None => match schema.get("additionalProperties") {
                None | Some(Value::Bool(true)) => Validation::Valid,
                Some(Value::Bool(false)) => {
                    Validation::Invalid(format!("{child} is not an allowed property"))
                }
                Some(Value::Object(sub)) => check(sub, item, &child),
                Some(_) => Validation::Unsupported(format!("additionalProperties at {path}")),
            },
        };
        if outcome != Validation::Valid {
            return outcome;
        }
    }
    Validation::Valid
}

fn check_array(schema: &Map<String, Value>, value: &Value, path: &str) -> Validation {
    let Some(items) = value.as_array() else {
        return Validation::Valid;
    };
    let count = f64::from(u32::try_from(items.len()).unwrap_or(u32::MAX));
    if bound(schema, "minItems").is_some_and(|min| count < min) {
        return Validation::Invalid(format!("{path} has too few items"));
    }
    if bound(schema, "maxItems").is_some_and(|max| count > max) {
        return Validation::Invalid(format!("{path} has too many items"));
    }
    match schema.get("items") {
        None | Some(Value::Bool(true)) => Validation::Valid,
        Some(Value::Bool(false)) if items.is_empty() => Validation::Valid,
        Some(Value::Bool(false)) => Validation::Invalid(format!("{path} must be empty")),
        Some(Value::Object(sub)) => items
            .iter()
            .enumerate()
            .map(|(index, item)| check(sub, item, &format!("{path}[{index}]")))
            .find(|outcome| *outcome != Validation::Valid)
            .unwrap_or(Validation::Valid),
        Some(_) => Validation::Unsupported(format!("items form at {path}")),
    }
}
