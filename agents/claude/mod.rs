use crate::agents::AgentModule;

pub struct ClaudeModule;

pub static MODULE: ClaudeModule = ClaudeModule;

impl AgentModule for ClaudeModule {
    fn install_dockerfile(&self) -> &'static str {
        include_str!("install.dockerfile")
    }

    fn deploy_script(&self) -> &'static str {
        include_str!("deploy.sh")
    }
}
