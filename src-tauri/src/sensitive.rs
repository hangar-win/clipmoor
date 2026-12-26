use serde::{Deserialize, Serialize};

use crate::classify::is_link;

/// `Known` has an unmistakable shape and also expires; `Guess` only looks random, so it is locked but never deleted early.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Sensitive {
    Guess,
    Known,
}

const LINE_MAX: usize = 8 * 1024;
const DOTS: &str = "••••";
const MASK_TAIL: usize = 4;

// ponytail: apart from key blocks only single-line clips are scanned, so a copied .env file or source file stays a normal item
pub fn detect(text: &str) -> Option<Sensitive> {
    let s = text.trim();
    if has_private_key(s) {
        return Some(Sensitive::Known);
    }
    if s.len() > LINE_MAX || s.contains(['\n', '\r']) || is_link(s) {
        return None;
    }
    if password_at(s).is_some() || pieces(s).any(|p| token_prefix(p).is_some()) {
        return Some(Sensitive::Known);
    }
    looks_random(s).then_some(Sensitive::Guess)
}

pub fn mask(preview: &str, whole: bool) -> String {
    let line = preview.trim().lines().next().unwrap_or("");
    if let Some((header, _)) = line.strip_prefix("-----BEGIN ").and_then(|r| r.split_once("-----")) {
        return format!("-----BEGIN {header}----- {DOTS}");
    }
    if let Some(at) = password_at(line) {
        return format!("{}{DOTS}", &line[..at]);
    }
    if let Some((prefix, token)) = pieces(line).find_map(|p| Some((token_prefix(p)?, p))) {
        let tail = if whole { &token[token.len() - MASK_TAIL..] } else { "" };
        return format!("{prefix}{DOTS}{tail}");
    }
    DOTS.repeat(2)
}

fn has_private_key(s: &str) -> bool {
    s.split("-----BEGIN ").skip(1).any(|block| {
        let Some((header, rest)) = block.split_once("-----") else { return false };
        let Some((body, _)) = rest.split_once("-----END") else { return false };
        header.contains("PRIVATE KEY") && body.len() >= 40 && body.chars().all(|c| c.is_ascii_alphanumeric() || c.is_whitespace() || "+/=\\:,-".contains(c))
    })
}

fn password_at(line: &str) -> Option<usize> {
    let lower = line.to_ascii_lowercase();
    if !["host=", "server=", "data source="].iter().any(|k| lower.contains(k)) {
        return None;
    }
    ["password=", "pwd="].iter().find_map(|key| {
        lower.match_indices(key).map(|(i, _)| (i, i + key.len())).find(|&(start, at)| {
            let value = line[at..].split([';', '"', '\'']).next().unwrap_or("").trim();
            !lower[..start].ends_with(|c: char| c.is_alphanumeric()) && !value.is_empty() && !value.starts_with(['*', '{', '<', '$', '%'])
        })
    }).map(|(_, at)| at)
}

fn pieces(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !(c.is_ascii_alphanumeric() || "_-.".contains(c))).map(|p| p.trim_matches('.'))
}

fn token_prefix(t: &str) -> Option<&str> {
    let digit = t.bytes().any(|b| b.is_ascii_digit());
    if let Some(rest) = t.strip_prefix("sk-") {
        return (digit && rest.len() >= 20 && rest.split(['-', '_']).any(|p| p.len() >= 16)).then_some("sk-");
    }
    if let Some(p) = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"].into_iter().find(|p| t.starts_with(p)) {
        return (t.len() >= p.len() + 36).then_some(p);
    }
    if let Some(p) = ["AKIA", "ASIA"].into_iter().find(|p| t.starts_with(p)) {
        return (t.len() == 20 && t.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())).then_some(p);
    }
    if t.starts_with("xox") {
        return (digit && t.len() >= 15 && t.as_bytes()[4] == b'-').then(|| &t[..5]);
    }
    let jwt = t.starts_with("eyJ") && matches!(t.split('.').collect::<Vec<_>>()[..], [head, claims, sig] if head.len() >= 10 && claims.starts_with("eyJ") && sig.len() >= 10);
    jwt.then_some("eyJ")
}

fn mixed(s: &str) -> bool {
    s.bytes().any(|b| b.is_ascii_uppercase()) && s.bytes().any(|b| b.is_ascii_lowercase()) && s.bytes().any(|b| b.is_ascii_digit())
}

// ponytail: a shape heuristic; passwords with brackets, quotes or slashes are missed on purpose, because those mostly mean code and paths
fn looks_random(s: &str) -> bool {
    let body = s.trim_end_matches('=');
    if !(12..=64).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_graphic()) || !mixed(s) || !s.bytes().any(|b| b.is_ascii_punctuation()) {
        return false;
    }
    if body.contains(['/', '\\', '(', ')', '[', ']', '{', '}', '<', '>', ';', '"', '\'', '`', '=']) || ["&&", "++", "?.", "??", "::"].iter().any(|op| body.contains(op)) {
        return false;
    }
    if is_email(s) || ["sha256-", "sha384-", "sha512-"].iter().any(|p| s.starts_with(p)) {
        return false;
    }
    // names join their parts with . _ -, so those alone prove nothing; a leading sigil is a variable (@TenantId1)
    body[1..].contains(['!', '@', '#', '$', '^', '&', '*', '?']) || body.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| p.len() >= 16 && mixed(p) && p.split(|c: char| !c.is_ascii_digit()).filter(|d| !d.is_empty()).count() >= 2)
}

fn is_email(s: &str) -> bool {
    let Some((local, host)) = s.split_once('@') else { return false };
    let Some((name, tld)) = host.rsplit_once('.') else { return false };
    !local.is_empty() && local.bytes().all(|b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b)) && !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)) && tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GHP: &str = "ghp_16C7e42F292c6912E7710c838347Ae173f2a";
    const JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9P";
    const PEM: &str = "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA1c7+9z5Pad7OejecsQ0buZm3\nqZ3sNnGm0c5bXb1P\n-----END RSA PRIVATE KEY-----";
    const CONN: &str = "Host=db.local;Database=app;Username=sa;Password=kedi1234;Pooling=true";

    #[test]
    fn known_secrets() {
        for s in ["sk-proj-4fT9aQzX71LmN0pRsTuVwXyZ", "sk-0123456789abcdef0123456789abcdef", "AKIAIOSFODNN7EXAMPLE", "xoxb-2048-4096-abcDEF123", GHP, JWT, PEM, CONN, "  Authorization: Bearer ghp_16C7e42F292c6912E7710c838347Ae173f2a\n", "OPENAI_API_KEY=sk-0123456789abcdef0123456789abcdef", "Server=.;User Id=sa;pwd=x;"] {
            assert_eq!(detect(s), Some(Sensitive::Known), "{s}");
        }
    }

    #[test]
    fn password_like_text_is_only_a_guess() {
        for s in ["Kedi!2024Mavi", "x7#Kp9$mQ2vL", "kd_live_4eC39HqLyjWDarjtT1zdp7dc", "aGVsbG8gd29ybGQx+MjM0NTY3ODkwQWJj1Zz2Yy3Xx4=="] {
            assert_eq!(detect(s), Some(Sensitive::Guess), "{s}");
        }
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        for s in [
            "kedi1234", "Merhaba, yarın görüşürüz.", "3F2504E0-4F89-11D3-9A0C-0305E82C3301", "3f2504e0-4f89-11d3-9a0c-0305e82c3301", "43937cb0a1b2c3d4e5f60718293a4b5c6d7e8f90", "sha256-Kq5sNclPz7QV2lvZQIsfxc6rwH3xXr2mQy1pT0aBcDe=",
            "https://Example.com/a?Token=Ab12!x", "Fatih.S2024@Example.com", "C:\\Users\\Fatih\\Repo2\\a-b.txt", "src/App2/Main-View.tsx", "getUserById2(ctx.Id)", "user.Name2.ToLower", "@CampaignId2", "MaxItems2=Foo_Bar", "Foo2!=Bar.Baz", "Clipmoor_0.1.0_x64-setup.exe", "Microsoft.NET.Sdk8.Web", "2026-12-26T10:00:00Z",
            "sk-loading-spinner-container-wide-2", "AKIA", "Password=kedi1234", "Host=db;Password=${DB_PASSWORD};", "Host=db;Password=***", "-----BEGIN CERTIFICATE-----\nMIIEpAIBAAKCAQEA1c7+9z5Pad7OejecsQ0buZm3qZ3sNnGm\n-----END CERTIFICATE-----", "strip(\"-----BEGIN PRIVATE KEY-----\", \"some longer argument in the middle\", \"-----END PRIVATE KEY-----\")",
        ] {
            assert_eq!(detect(s), None, "{s}");
        }
    }

    #[test]
    fn masks_keep_only_what_identifies_the_secret() {
        assert_eq!(mask(GHP, true), "ghp_••••3f2a");
        assert_eq!(mask(GHP, false), "ghp_••••");
        assert_eq!(mask("Bearer xoxb-2048-4096-abcDEF123", true), "xoxb-••••F123");
        assert_eq!(mask(CONN, true), "Host=db.local;Database=app;Username=sa;Password=••••");
        assert_eq!(mask(PEM, true), "-----BEGIN RSA PRIVATE KEY----- ••••");
        assert_eq!(mask("Kedi!2024Mavi", true), "••••••••");
    }
}
