pub const REDACTED: &str = "[redacted]";

const PREFIXES: [&str; 20] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "sk-ant-",
    "sk-proj-",
    "sk-svcacct-",
    "sk-admin-",
    "xoxa-",
    "xoxb-",
    "xoxp-",
    "xoxr-",
    "xoxs-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "rk_test_",
];

const SECRET_NAMES: [&str; 12] = [
    "password",
    "passwd",
    "secret",
    "token",
    "credential",
    "creds",
    "apikey",
    "api_key",
    "api-key",
    "auth",
    "private_key",
    "access_key",
];

pub fn redact(text: &str) -> String {
    let text = redact_pem_blocks(text);
    let text = redact_tokens(&text);
    redact_card_numbers(&text)
}

fn redact_pem_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN ") {
        let header_end = rest[start..]
            .find('\n')
            .map_or(rest.len(), |end| start + end);
        if !rest[start..header_end].contains("PRIVATE KEY") {
            out.push_str(&rest[..header_end]);
            rest = &rest[header_end..];
            continue;
        }
        out.push_str(&rest[..start]);
        out.push_str(REDACTED);
        rest = match rest[header_end..].find("-----END ") {
            Some(end) => {
                let after = header_end + end + "-----END ".len();
                let close = rest[after..]
                    .find("-----")
                    .map_or(rest.len(), |close| after + close + 5);
                &rest[close..]
            }
            None => "",
        };
    }
    out.push_str(rest);
    out
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '=' | '.')
}

fn redact_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut secret_value_next = false;
    let mut index = 0;
    while index < text.len() {
        let c = text[index..].chars().next().unwrap_or(' ');
        if !is_token_char(c) {
            out.push(c);
            if !c.is_whitespace() && !matches!(c, ':' | '"' | '\'') {
                secret_value_next = false;
            }
            index += c.len_utf8();
            continue;
        }
        let end = text[index..]
            .find(|c: char| !is_token_char(c))
            .map_or(text.len(), |end| index + end);
        let whole = &text[index..end];
        let token = whole.trim_end_matches('.');
        let trailing = &whole[token.len()..];
        if token.is_empty() {
            out.push_str(whole);
            index = end;
            continue;
        }
        if secret_value_next {
            out.push_str(REDACTED);
            secret_value_next = false;
        } else if let Some((name, value)) = token.split_once('=')
            && names_secret(name)
            && !value.is_empty()
        {
            out.push_str(name);
            out.push('=');
            out.push_str(REDACTED);
        } else if looks_secret(token) {
            out.push_str(REDACTED);
        } else {
            out.push_str(token);
            let following = text[end..].trim_start_matches([' ', '"', '\'']);
            secret_value_next =
                (following.starts_with(':') || following.starts_with('=')) && names_secret(token);
            if token.ends_with('=') && names_secret(token.trim_end_matches('=')) {
                secret_value_next = true;
            }
        }
        out.push_str(trailing);
        index = end;
    }
    out
}

fn names_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SECRET_NAMES.iter().any(|secret| name.contains(secret))
}

fn looks_secret(token: &str) -> bool {
    if PREFIXES
        .iter()
        .any(|prefix| token.starts_with(prefix) && token.len() >= prefix.len() + 8)
    {
        return true;
    }
    if (token.starts_with("AKIA") || token.starts_with("ASIA"))
        && token.len() >= 16
        && token
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return true;
    }
    if token.starts_with("AIza") && token.len() >= 30 {
        return true;
    }
    if token.starts_with("sk-") && token.len() >= 24 {
        return true;
    }
    if token.starts_with("eyJ") && token.matches('.').count() >= 2 && token.len() >= 30 {
        return true;
    }
    high_entropy(token)
}

fn high_entropy(token: &str) -> bool {
    if token.len() < 32 || token.contains("://") {
        return false;
    }
    let has = |test: fn(&char) -> bool| token.chars().any(|c| test(&c));
    if !(has(char::is_ascii_uppercase)
        && has(char::is_ascii_lowercase)
        && has(char::is_ascii_digit))
    {
        return false;
    }
    let mut counts = [0u32; 128];
    for byte in token.bytes() {
        counts[usize::from(byte & 0x7f)] += 1;
    }
    let length = token.len() as f64;
    let entropy: f64 = counts
        .iter()
        .filter(|count| **count > 0)
        .map(|count| {
            let p = f64::from(*count) / length;
            -p * p.log2()
        })
        .sum();
    entropy >= 4.2
}

fn redact_card_numbers(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() || (index > 0 && bytes[index - 1].is_ascii_alphanumeric())
        {
            let c = text[index..].chars().next().unwrap_or(' ');
            out.push(c);
            index += c.len_utf8();
            continue;
        }
        let mut end = index;
        let mut digits = Vec::new();
        let mut last_digit_end = index;
        while end < bytes.len() {
            if bytes[end].is_ascii_digit() {
                digits.push(bytes[end] - b'0');
                end += 1;
                last_digit_end = end;
            } else if matches!(bytes[end], b' ' | b'-')
                && end + 1 < bytes.len()
                && bytes[end + 1].is_ascii_digit()
                && end > index
                && bytes[end - 1].is_ascii_digit()
            {
                end += 1;
            } else {
                break;
            }
        }
        let bounded =
            last_digit_end >= bytes.len() || !bytes[last_digit_end].is_ascii_alphanumeric();
        if bounded && (13..=19).contains(&digits.len()) && luhn(&digits) {
            out.push_str(REDACTED);
        } else {
            out.push_str(&text[index..last_digit_end]);
        }
        index = last_digit_end;
    }
    out
}

fn luhn(digits: &[u8]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(position, digit)| {
            let digit = u32::from(*digit);
            if position % 2 == 1 {
                let doubled = digit * 2;
                if doubled > 9 { doubled - 9 } else { doubled }
            } else {
                digit
            }
        })
        .sum();
    sum.is_multiple_of(10)
}
