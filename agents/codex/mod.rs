use crate::agents::AgentModule;

pub struct CodexModule;

pub static MODULE: CodexModule = CodexModule;

impl AgentModule for CodexModule {
    fn install_dockerfile(&self) -> &'static str {
        include_str!("install.dockerfile")
    }

    fn deploy_script(&self) -> &'static str {
        include_str!("deploy.sh")
    }
}
