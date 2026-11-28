use crate::Result;

/// Validate a named session before using it as a filesystem component.
pub fn validate(name: &str) -> Result<()> {
    let bytes = name.as_bytes();
    if bytes.is_empty()
        || bytes.len() > 48
        || !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
        || name == "default"
    {
        return Err("invalid session name: use 1–48 lowercase ASCII letters, digits, hyphens or underscores, starting with a letter or digit; 'default' is reserved".into());
    }
    let device = matches!(name, "con" | "prn" | "aux" | "nul")
        || (name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && matches!(bytes[3], b'1'..=b'9'));
    if device {
        return Err("invalid session name: Windows device names are reserved".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;
    #[test]
    fn accepts_valid_names() {
        for name in ["homepage", "contact_1", "1-task", &"a".repeat(48)] {
            assert!(validate(name).is_ok(), "{name}");
        }
    }
    #[test]
    fn rejects_unsafe_and_reserved_names() {
        for name in [
            "",
            "default",
            "CON",
            "con",
            "aux",
            "nul",
            "prn",
            "com1",
            "lpt9",
            "../x",
            "a/b",
            "a\\b",
            "a.b",
            "a b",
            "_start",
            "é",
            &"a".repeat(49),
        ] {
            assert!(validate(name).is_err(), "{name}");
        }
    }
}
