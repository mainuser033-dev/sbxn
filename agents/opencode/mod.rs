use crate::agents::AgentModule;

pub struct OpenCodeModule;

pub static MODULE: OpenCodeModule = OpenCodeModule;

impl AgentModule for OpenCodeModule {
    fn install_dockerfile(&self) -> &'static str {
        include_str!("install.dockerfile")
    }

    fn deploy_script(&self) -> &'static str {
        include_str!("deploy.sh")
    }
}
