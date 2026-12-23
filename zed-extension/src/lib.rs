use std::{fs, time::SystemTime};

use zed::settings::LspSettings;
use zed_extension_api as zed;

const SERVER_ID: &str = "devicetree-mapper";
const EXECUTABLE: &str = "devicetree-mapper-lsp";

const GITHUB_REPOSITORY: &str = "exelsior87/devicetree-mapper";

struct DeviceTreeMapper {
    cached_binary_path: Option<String>,
}

impl DeviceTreeMapper {
    fn release_binary_path(
        &mut self,
        language_server_id: &zed::LanguageServerId,
    ) -> zed::Result<String> {
        if let Some(path) = &self.cached_binary_path
            && fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
        {
            return Ok(path.clone());
        }

        let (platform, binary_name) = match zed::current_platform() {
            (zed::Os::Windows, zed::Architecture::X8664) => {
                ("windows-x86_64.exe", "devicetree-mapper-lsp.exe")
            }
            (zed::Os::Linux, zed::Architecture::X8664) => ("linux-x86_64", EXECUTABLE),
            (zed::Os::Mac, zed::Architecture::X8664) => ("macos-x86_64", EXECUTABLE),
            (zed::Os::Mac, zed::Architecture::Aarch64) => ("macos-aarch64", EXECUTABLE),
            (os, architecture) => {
                return Err(format!(
                    "{EXECUTABLE} has no release for {os:?}/{architecture:?}. Set lsp.{SERVER_ID}.binary.path to use a locally built server."
                ));
            }
        };
        let asset_name = format!("{EXECUTABLE}-{platform}");
        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let binary_path = match Self::download_latest(language_server_id, &asset_name, binary_name)
        {
            Ok(path) => path,
            Err(error) => Self::cached_binary_on_disk(binary_name).ok_or(error)?,
        };
        self.cached_binary_path = Some(binary_path.clone());
        Ok(binary_path)
    }

    fn download_latest(
        language_server_id: &zed::LanguageServerId,
        asset_name: &str,
        binary_name: &str,
    ) -> zed::Result<String> {
        let release = zed::latest_github_release(
            GITHUB_REPOSITORY,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )
        .map_err(|error| format!("Failed to check releases for {GITHUB_REPOSITORY}: {error}"))?;
        let asset = release
            .assets
            .iter()
            .find(|asset| asset.name == asset_name)
            .ok_or_else(|| {
                format!(
                    "Release {} has no asset named {asset_name}",
                    release.version
                )
            })?;

        let version_dir = format!("{EXECUTABLE}-{}", release.version);
        let binary_path = format!("{version_dir}/{binary_name}");
        if fs::metadata(&binary_path).is_ok_and(|metadata| metadata.is_file()) {
            return Ok(binary_path);
        }

        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::Downloading,
        );
        fs::create_dir_all(&version_dir)
            .map_err(|error| format!("Failed to create {version_dir}: {error}"))?;

        // Only expose the final path after the download is complete and executable.
        let download_path = format!("{binary_path}.download");
        zed::download_file(
            &asset.download_url,
            &download_path,
            zed::DownloadedFileType::Uncompressed,
        )
        .map_err(|error| format!("Failed to download {asset_name}: {error}"))?;
        zed::make_file_executable(&download_path)
            .map_err(|error| format!("Failed to make {asset_name} executable: {error}"))?;
        fs::rename(&download_path, &binary_path)
            .map_err(|error| format!("Failed to install {asset_name}: {error}"))?;
        Ok(binary_path)
    }

    fn cached_binary_on_disk(binary_name: &str) -> Option<String> {
        let prefix = format!("{EXECUTABLE}-");
        fs::read_dir(".")
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let version_dir = name.to_str()?;
                if !version_dir.starts_with(&prefix) {
                    return None;
                }
                let binary_path = format!("{version_dir}/{binary_name}");
                let metadata = fs::metadata(&binary_path).ok()?;
                if !metadata.is_file() {
                    return None;
                }
                let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                Some((modified, binary_path))
            })
            .max()
            .map(|(_, path)| path)
    }
}

impl zed::Extension for DeviceTreeMapper {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        let settings = LspSettings::for_worktree(SERVER_ID, worktree)?
            .binary
            .unwrap_or(zed::settings::CommandSettings {
                path: None,
                arguments: None,
                env: None,
            });
        let command = match settings.path.or_else(|| worktree.which(EXECUTABLE)) {
            Some(path) => path,
            None => self
                .release_binary_path(language_server_id)
                .inspect_err(|error| {
                    zed::set_language_server_installation_status(
                        language_server_id,
                        &zed::LanguageServerInstallationStatus::Failed(error.clone()),
                    );
                })?,
        };
        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::None,
        );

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
