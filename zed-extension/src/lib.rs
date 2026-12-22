use zed::settings::LspSettings;
use zed_extension_api as zed;

const SERVER_ID: &str = "devicetree-mapper";
const EXECUTABLE: &str = "devicetree-mapper-lsp";

struct DeviceTreeMapper;

impl zed::Extension for DeviceTreeMapper {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        _: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        let settings = LspSettings::for_worktree(SERVER_ID, worktree)?
            .binary
            .unwrap_or(zed::settings::CommandSettings {
                path: None,
                arguments: None,
                env: None,
            });
        let command = settings
            .path
            .or_else(|| worktree.which(EXECUTABLE))
            .ok_or_else(|| {
                format!("Install {EXECUTABLE} or configure lsp.{SERVER_ID}.binary.path")
            })?;

        let mut env = worktree.shell_env();
        env.extend(settings.env.into_iter().flatten());
        env.push((
            "DEVICETREE_MAPPER_WORKTREE_ROOT".into(),
            worktree.root_path(),
        ));

        Ok(zed::Command {
            command,
            args: settings.arguments.unwrap_or_default(),
            env,
        })
    }

    fn language_server_initialization_options(
        &mut self,
        _: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<Option<zed::serde_json::Value>> {
        Ok(LspSettings::for_worktree(SERVER_ID, worktree)?.initialization_options)
    }
}

zed::register_extension!(DeviceTreeMapper);
