pub mod registry;

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum AgentStatus {
    Implemented,
    Partial,
    Planned,
}

impl AgentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            AgentStatus::Implemented => "implemented",
            AgentStatus::Partial => "partial",
            AgentStatus::Planned => "planned",
        }
    }
}

impl fmt::Display for AgentStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AgentInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub status: AgentStatus,
    pub summary: &'static str,
}

pub trait AgentModule: Sync {
    fn install_dockerfile(&self) -> &'static str;
    fn deploy_script(&self) -> &'static str;
}

pub struct AgentRegistration {
    pub info: AgentInfo,
    pub module: &'static dyn AgentModule,
}

pub fn all() -> &'static [AgentRegistration] {
    registry::ALL
}

pub fn find(id: &str) -> Option<&'static AgentRegistration> {
    all().iter().find(|agent| agent.info.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_registry_contains_known_modules() {
        let expected = [
            ("opencode", "OpenCode"),
            ("claude", "Claude Code"),
            ("codex", "Codex"),
            ("antigravity", "Antigravity"),
        ];
        for (id, name) in expected {
            let agent = find(id).unwrap_or_else(|| panic!("{id} module is generated"));
            assert_eq!(agent.info.name, name);
            assert_ne!(agent.info.status, AgentStatus::Planned);
            assert!(!agent.module.install_dockerfile().is_empty());
            assert!(!agent.module.deploy_script().is_empty());
            assert!(all().iter().any(|a| a.info.id == id));
        }
    }
}
