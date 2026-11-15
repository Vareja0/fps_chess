//! Auth. Skeleton only: every player is a guest. Real accounts will live in
//! PostgreSQL (`accounts` table) with sessions in Redis.

pub struct Identity {
    pub display_name: String,
}

const MAX_NAME_LEN: usize = 24;

/// Guest identity from a client-supplied name, sanitised.
pub fn guest(name: &str) -> Identity {
    let clean: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
        .take(MAX_NAME_LEN)
        .collect();
    let clean = clean.trim();
    Identity {
        display_name: if clean.is_empty() {
            "guest".into()
        } else {
            clean.into()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markup_and_truncates() {
        assert_eq!(guest("<b>neo</b>").display_name, "bneob");
        assert_eq!(guest(&"x".repeat(100)).display_name.len(), MAX_NAME_LEN);
    }

    #[test]
    fn empty_name_becomes_guest() {
        assert_eq!(guest("   ").display_name, "guest");
    }
}
