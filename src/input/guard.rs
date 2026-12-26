//! Shared checks for untrusted text. Apply again to decoded strings at format boundaries.
use super::{Error, Result};
use unicode_normalization::UnicodeNormalization;

pub fn check_text(text: &str) -> Result<()> {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(Error::InvalidText);
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("private key-----")
        || lower.contains("bearer ")
        || [
            "sk-",
            "ghp_",
            "github_pat_",
            "xoxb-",
            "xoxp-",
            "akia",
            "asia",
            "glpat-",
        ]
        .iter()
        .any(|prefix| {
            lower.match_indices(*prefix).any(|(i, _)| {
                if i != 0 && lower.as_bytes()[i - 1].is_ascii_alphanumeric() {
                    return false;
                }
                lower[i + prefix.len()..]
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_'))
                    .take(12)
                    .count()
                    == 12
            })
        })
    {
        return Err(Error::Sensitive);
    }
    let line = lower.as_str();
    for (index, _) in line.match_indices(['=', ':']) {
        let key = line[..index]
            .trim_end_matches([' ', '\t', '\n', '\r', '"', '\''])
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-'))
            .next()
            .unwrap_or("");
        let value = line[index + 1..].trim_start_matches([' ', '\t', '\n', '\r', '"', '\'']);
        if !value.is_empty()
            && [
                "password",
                "passwd",
                "secret",
                "token",
                "api_key",
                "api-key",
                "apikey",
                "authorization",
                "access_key_id",
                "access_key",
                "private_key",
            ]
            .iter()
            .any(|suffix| key.ends_with(suffix))
        {
            return Err(Error::Sensitive);
        }
    }
    Ok(())
}

/// No normalized name is ever used to open a different file.
pub fn check_path(path: &str) -> Result<()> {
    if path.is_empty()
        || path.len() > 4096
        || path.contains(['\\', ':'])
        || path.chars().any(char::is_control)
    {
        return Err(Error::Path);
    }
    check_text(path)?;
    for name in path.split('/') {
        if matches!(name, "" | "." | "..") || name.ends_with([' ', '.']) {
            return Err(Error::Path);
        }
        let name = name.to_lowercase();
        if matches!(
            name.as_str(),
            ".ssh"
                | ".git"
                | ".aws"
                | ".gnupg"
                | ".config"
                | ".kube"
                | ".netrc"
                | ".npmrc"
                | ".docker"
                | "id_rsa"
                | "id_ed25519"
                | "credentials"
                | "credentials.json"
                | "auth.json"
        ) || name.starts_with(".env")
            || [".key", ".p12", ".pem", ".pfx"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        {
            return Err(Error::Sensitive);
        }
    }
    Ok(())
}

pub fn check_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    for name in names {
        check_path(name)?;
        let normalized = name.nfc().collect::<String>().to_uppercase().to_lowercase();
        if !seen.insert(normalized) {
            return Err(Error::Conflict);
        }
    }
    for name in &seen {
        if name
            .match_indices('/')
            .any(|(i, _)| seen.contains(&name[..i]))
        {
            return Err(Error::Conflict);
        }
    }
    Ok(())
}
