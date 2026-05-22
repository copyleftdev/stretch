use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("policy violation: {0}")]
    PolicyViolation(String),

    #[error("no route for intent: {kind}")]
    NoRoute { kind: String },

    #[error("tool not found: {name}")]
    ToolNotFound { name: String },

    #[error("registry conflict: tool '{name}' already registered by '{existing_owner}'")]
    RegistryConflict { name: String, existing_owner: String },

    #[error("intent parse error: {0}")]
    ParseError(String),

    #[error(transparent)]
    Json(#[from] serde_json::Error),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_violation_contains_reason() {
        let e = Error::PolicyViolation("too many requests".into());
        let msg = e.to_string();
        assert!(msg.contains("policy violation"), "got: {msg}");
        assert!(msg.contains("too many requests"), "got: {msg}");
    }

    #[test]
    fn no_route_contains_kind() {
        let e = Error::NoRoute { kind: "agent_delegate".into() };
        let msg = e.to_string();
        assert!(msg.contains("no route"), "got: {msg}");
        assert!(msg.contains("agent_delegate"), "got: {msg}");
    }

    #[test]
    fn tool_not_found_contains_name() {
        let e = Error::ToolNotFound { name: "my_tool".into() };
        let msg = e.to_string();
        assert!(msg.contains("my_tool"), "got: {msg}");
    }

    #[test]
    fn registry_conflict_contains_name_and_owner() {
        let e = Error::RegistryConflict {
            name: "the_tool".into(),
            existing_owner: "srv-1".into(),
        };
        let msg = e.to_string();
        assert!(msg.contains("the_tool"), "got: {msg}");
        assert!(msg.contains("srv-1"), "got: {msg}");
    }

    #[test]
    fn parse_error_contains_message() {
        let e = Error::ParseError("missing field 'x'".into());
        let msg = e.to_string();
        assert!(msg.contains("missing field 'x'"), "got: {msg}");
    }
}
