use compuse_switchboard::{REDACTED, redact};

fn fake(prefix: &str, body: &str) -> String {
    format!("{prefix}{body}")
}

#[test]
fn vendor_tokens_are_removed() {
    let body = "Zq3k8Lm2Np7Rt5Vx9Bc4Df6Gh1Jk0Wy";
    for prefix in [
        "ghp_",
        "gho_",
        "github_pat_",
        "sk-ant-",
        "sk-proj-",
        "xoxb-",
        "sk_live_",
        "rk_test_",
        "glpat-",
    ] {
        let secret = fake(prefix, body);
        let text = format!("using {secret} now");
        assert_eq!(redact(&text), format!("using {REDACTED} now"), "{prefix}");
    }
    let aws = fake("AKIA", "QWERTYUIOP123456");
    assert_eq!(redact(&format!("key {aws}.")), format!("key {REDACTED}."));
    let jwt = fake(
        "eyJ",
        "hbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJlLXZhbHVl",
    );
    assert_eq!(
        redact(&format!("Bearer {jwt}")),
        format!("Bearer {REDACTED}")
    );
}

#[test]
fn named_secrets_lose_their_values() {
    assert_eq!(
        redact("password=hunter2 ok"),
        format!("password={REDACTED} ok")
    );
    assert_eq!(
        redact("DB_PASSWORD: hunter2"),
        format!("DB_PASSWORD: {REDACTED}")
    );
    assert_eq!(
        redact(r#""api_key": "abc123""#),
        format!(r#""api_key": "{REDACTED}""#)
    );
    assert_eq!(
        redact("export TOKEN=abc"),
        format!("export TOKEN={REDACTED}")
    );
}

#[test]
fn private_keys_are_removed_whole() {
    let pem = format!(
        "before\n{}\nMIIBOgIBAAJBAK\nabc\n{}\nafter",
        fake("-----BEGIN ", "RSA PRIVATE KEY-----"),
        "-----END RSA PRIVATE KEY-----"
    );
    assert_eq!(redact(&pem), format!("before\n{REDACTED}\nafter"));
    let public = "-----BEGIN PUBLIC KEY-----\nMIIB\n-----END PUBLIC KEY-----";
    assert_eq!(redact(public), public);
}

#[test]
fn card_numbers_pass_luhn_to_be_removed() {
    assert_eq!(
        redact("card 4111 1111 1111 1111 ok"),
        format!("card {REDACTED} ok")
    );
    assert_eq!(
        redact("card 4111-1111-1111-1111"),
        format!("card {REDACTED}")
    );
    assert_eq!(redact("order 4111111111111112"), "order 4111111111111112");
    assert_eq!(redact("pid 12345 port 8080"), "pid 12345 port 8080");
}

#[test]
fn ordinary_developer_text_survives() {
    for text in [
        "commit 9e799e3b6c1f0a2d4e8f7a6b5c4d3e2f1a0b9c8d on main",
        "error[E0618]: expected function, found `Engine`",
        "https://github.com/openai/codex/blob/main/docs/config.md",
        "src/components/NavigationBarContainerWrapper.tsx:42",
        "Running 158 tests in 0.81s, all passed",
        "sk-learn is a library",
    ] {
        assert_eq!(redact(text), text);
    }
}

#[test]
fn random_high_entropy_strings_are_removed() {
    let blob = fake("Qx7", "pL2mZ9vR4tK8wN1bY6cH3jF5gD0sA");
    assert_eq!(
        redact(&format!("value {blob}")),
        format!("value {REDACTED}")
    );
}
