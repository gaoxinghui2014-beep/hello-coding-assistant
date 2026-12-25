use std::sync::LazyLock;

use regex::Regex;

static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----")
        .expect("private key pattern")
});
static BEARER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{16,}").expect("bearer pattern")
});
static SECRET_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(password|passwd|pwd|secret|token|api[_-]?key|access[_-]?token|refresh[_-]?token)\s*[:=]\s*("[^"\n]{4,}"|'[^'\n]{4,}'|[^\s,;"'`\]\[)}]{6,})"#,
    )
    .expect("secret assignment pattern")
});
static NAMED_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(sk|sk-ant|sk-kimi|sk-z[0-9]+|ghp|gho|xox[abp]|AKIA|ASIA|AIza)[-_][A-Za-z0-9_-]{20,}\b",
    )
    .expect("named key pattern")
});
static JWT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{5,}\b")
        .expect("jwt pattern")
});
const REDACTED: &str = "[REDACTED]";
static URL_CREDENTIALS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b([a-z][a-z0-9+.-]*://)[^/\s:@]+:[^/\s@]+@").expect("url credential pattern")
});

/// Replace credentials in `text` before it is written to disk or repeated to a
/// model. Code and prose are left alone: only private key blocks, bearer
/// tokens, named provider keys, JSON web tokens, user names and passwords
/// inside URLs, and `secret = value` assignments are touched.
#[must_use]
pub fn redact_sensitive_text(text: &str) -> String {
    let text = PRIVATE_KEY
        .replace_all(text, "[REDACTED PRIVATE KEY]")
        .into_owned();
    let text = URL_CREDENTIALS
        .replace_all(&text, "$1[REDACTED]@")
        .into_owned();
    let text = JWT.replace_all(&text, REDACTED).into_owned();
    let text = NAMED_KEY.replace_all(&text, REDACTED).into_owned();
    let text = BEARER.replace_all(&text, "Bearer [REDACTED]").into_owned();
    SECRET_ASSIGNMENT
        .replace_all(&text, "$1=[REDACTED]")
        .into_owned()
}

/// Whether [`redact_sensitive_text`] would change `text`.
#[must_use]
pub fn holds_secret(text: &str) -> bool {
    PRIVATE_KEY.is_match(text)
        || URL_CREDENTIALS.is_match(text)
        || JWT.is_match(text)
        || NAMED_KEY.is_match(text)
        || BEARER.is_match(text)
        || SECRET_ASSIGNMENT.is_match(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_are_replaced_and_ordinary_code_is_kept() {
        let text = "Authorization: Bearer sk-abcdefghijklmnopqrstuvwxyz0123456789\n\
                    api_key = \"sk-abcdefghijklmnopqrstuvwxyz0123456789\"\n\
                    password: correct-horse-battery\n\
                    const max_tokens = 4096;\nlet token_count = 12;\n\
                    fetch('https://api.example.com', { headers: { 'x-api-key': key } })";
        let redacted = redact_sensitive_text(text);
        assert!(!redacted.contains("sk-abcdef"), "{redacted}");
        assert!(!redacted.contains("correct-horse"), "{redacted}");
        assert!(redacted.contains("api_key=[REDACTED]"), "{redacted}");
        assert!(redacted.contains("const max_tokens = 4096;"), "{redacted}");
        assert!(redacted.contains("let token_count = 12;"), "{redacted}");
        assert!(redacted.contains("'x-api-key': key }"), "{redacted}");
        assert!(holds_secret(text));
    }

    #[test]
    fn private_keys_and_tokens_are_recognised() {
        let pem = "-----BEGIN RSA PRIVATE KEY-----\nMIIabc\n-----END RSA PRIVATE KEY-----";
        assert_eq!(redact_sensitive_text(pem), "[REDACTED PRIVATE KEY]");
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
        assert_eq!(redact_sensitive_text(jwt), REDACTED);
        assert!(!holds_secret(
            "fn render(rows: Vec<Row>) -> String { rows.len().to_string() }"
        ));
        assert!(!holds_secret("token_count = tokens + 1"));
    }

    #[test]
    fn url_credentials_are_removed_but_plain_addresses_stay() {
        let text =
            "error sending request for url (https://alice:secret@api.example.com/v1): refused";
        assert_eq!(
            redact_sensitive_text(text),
            "error sending request for url (https://[REDACTED]@api.example.com/v1): refused"
        );
        assert!(holds_secret("postgres://user:pw@db.internal:5432/app"));
        assert!(
            !redact_sensitive_text(
                "see https://api.example.com/v1?x=1 and http://127.0.0.1:8001/v1"
            )
            .contains("REDACTED")
        );
    }
}
