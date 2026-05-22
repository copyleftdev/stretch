use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Permission(pub String);

impl Permission {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
}

impl std::fmt::Display for Permission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Role {
    pub name: String,
    pub permissions: HashSet<Permission>,
}

impl Role {
    pub fn new(name: impl Into<String>, permissions: impl IntoIterator<Item = Permission>) -> Self {
        Self {
            name: name.into(),
            permissions: permissions.into_iter().collect(),
        }
    }

    pub fn has(&self, perm: &Permission) -> bool {
        self.permissions.contains(perm)
    }
}

/// Assigns roles to subjects (tenants or user IDs).
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct RoleBinding {
    /// subject → set of role names
    assignments: HashMap<String, HashSet<String>>,
    roles: HashMap<String, Role>,
}

impl RoleBinding {
    pub fn define_role(&mut self, role: Role) {
        self.roles.insert(role.name.clone(), role);
    }

    pub fn assign(&mut self, subject: impl Into<String>, role_name: impl Into<String>) {
        self.assignments
            .entry(subject.into())
            .or_default()
            .insert(role_name.into());
    }

    pub fn can(&self, subject: &str, perm: &Permission) -> bool {
        let Some(role_names) = self.assignments.get(subject) else {
            return false;
        };
        role_names.iter().any(|rn| {
            self.roles
                .get(rn)
                .map(|r| r.has(perm))
                .unwrap_or(false)
        })
    }
}

/// Built-in roles
impl RoleBinding {
    pub fn with_defaults() -> Self {
        let mut rb = Self::default();
        rb.define_role(Role::new("admin", [
            Permission::new("tools:*"),
            Permission::new("agents:*"),
            Permission::new("resources:*"),
            Permission::new("policy:read"),
            Permission::new("policy:write"),
        ]));
        rb.define_role(Role::new("operator", [
            Permission::new("tools:call"),
            Permission::new("agents:delegate"),
            Permission::new("resources:read"),
            Permission::new("policy:read"),
        ]));
        rb.define_role(Role::new("viewer", [
            Permission::new("resources:read"),
            Permission::new("policy:read"),
        ]));
        rb
    }
}
