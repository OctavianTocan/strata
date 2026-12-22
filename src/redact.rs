//! Removes secrets from text before it is sent to ChatGPT and before it is saved.
use regex::Regex;
use std::sync::LazyLock;

static SECRETS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?s)-----BEGIN [^-]+-----.*?-----END [^-]+-----",
        r"\b(?:sk|pk|rk|ghp|gho|ghs|xox[abps]|glpat|github_pat|ntn|secret)[-_][A-Za-z0-9_\-]{12,}",
        r"\beyJ[\w-]{10,}\.[\w-]{10,}\.[\w-]*",
        r"\bAKIA[A-Z0-9]{16}\b",
        r#"(?i)\b(?:password|passwd|token|secret|api[_ ]?key|authorization)\b["']?\s*[:=]\s*\S+"#,
        r"(?i)bearer\s+\S{12,}",
        r"\b[A-Fa-f0-9]{40,}\b",
        r"://[^/\s:@]+:[^/\s@]+@",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

pub fn redact(text: &str) -> String {
    SECRETS.iter().fold(text.to_string(), |t, p| p.replace_all(&t, "[hidden]").into_owned())
}
