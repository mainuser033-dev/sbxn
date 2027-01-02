use crate::agents::AgentModule;

pub struct AntigravityModule;

pub static MODULE: AntigravityModule = AntigravityModule;

impl AgentModule for AntigravityModule {
    fn install_dockerfile(&self) -> &'static str {
        include_str!("install.dockerfile")
    }

    fn deploy_script(&self) -> &'static str {
        include_str!("deploy.sh")
    }
}
