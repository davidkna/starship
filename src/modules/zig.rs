use super::definition::{MappedValue, ModuleDefinition};
use super::{Context, Module, ModuleConfig};
use std::collections::BTreeSet;

use crate::configs::zig::ZigConfig;
use crate::formatter::VersionFormatter;

/// Creates a module with the current Zig version
pub fn module<'a>(context: &'a Context) -> Option<Module<'a>> {
    let config = ZigConfig::try_load(context.config.get_module_config(Zig::NAME));
    Zig::module(context, config)
}

struct Zig<'a> {
    context: &'a Context<'a>,
    config: ZigConfig<'a>,
}

impl<'a> ModuleDefinition<'a> for Zig<'a> {
    const NAME: &'static str = "zig";

    type Config = ZigConfig<'a>;
    fn new(context: &'a Context<'a>, config: Self::Config) -> Self {
        Self { context, config }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn format(&self) -> &'a str {
        self.config.format
    }

    fn is_active(&self) -> bool {
        self.context.try_begin_scan().is_some_and(|scan| {
            scan.set_files(&self.config.detect_files)
                .set_extensions(&self.config.detect_extensions)
                .set_folders(&self.config.detect_folders)
                .is_match()
        })
    }

    fn map_meta(&self, variable: &str, _variables: &BTreeSet<String>) -> Option<&'a str> {
        match variable {
            "symbol" => Some(self.config.symbol),
            _ => None,
        }
    }

    fn map_style(&self, variable: &str) -> MappedValue<'_> {
        match variable {
            "style" => Some(Ok(self.config.style.into())),
            _ => None,
        }
    }

    fn map(&self, variable: &str) -> MappedValue<'_> {
        match variable {
            "version" => {
                let zig_version = self.context.exec_cmd("zig", &["version"])?.stdout;
                VersionFormatter::format_module_version(
                    Self::NAME,
                    zig_version.trim(),
                    self.config.version_format,
                )
                .map(|version| Ok(version.into()))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::ModuleRenderer;
    use nu_ansi_term::Color;
    use std::fs::File;
    use std::io;

    #[test]
    fn renders_with_supplied_config() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        File::create(dir.path().join("main.zig"))?.sync_all()?;
        let context = ModuleRenderer::new("zig")
            .path(dir.path())
            .cmd("zig version", None)
            .into();
        let module = Zig::module(
            &context,
            ZigConfig {
                format: "$symbol",
                symbol: "Zig!",
                ..ZigConfig::default()
            },
        )
        .expect("Zig project should render");
        assert_eq!(module.to_string(), "Zig!");
        dir.close()
    }

    #[test]
    fn configured_detection_and_formatting() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        File::create(dir.path().join("build.zig.zon"))?.sync_all()?;
        let actual = ModuleRenderer::new("zig")
            .path(dir.path())
            .config(toml::toml! {
                [zig]
                detect_extensions = []
                detect_files = ["build.zig.zon"]
                format = "[$symbol]($style)"
                symbol = "Zig $version"
                style = "bold red"
                version_format = "${raw}"
            })
            .collect();

        assert_eq!(
            actual,
            Some(Color::Red.bold().paint("Zig 0.6.0").to_string())
        );
        dir.close()
    }

    #[test]
    fn invalid_format_does_not_render() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        File::create(dir.path().join("main.zig"))?.sync_all()?;
        let actual = ModuleRenderer::new("zig")
            .path(dir.path())
            .config(toml::toml! {
                [zig]
                format = "["
            })
            .collect();

        assert_eq!(actual, None);
        dir.close()
    }

    #[test]
    fn folder_without_zig() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        File::create(dir.path().join("zig.txt"))?.sync_all()?;
        let actual = ModuleRenderer::new("zig").path(dir.path()).collect();
        let expected = None;
        assert_eq!(expected, actual);
        dir.close()
    }

    #[test]
    fn folder_with_zig_file() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        File::create(dir.path().join("main.zig"))?.sync_all()?;
        let actual = ModuleRenderer::new("zig").path(dir.path()).collect();
        let expected = Some(format!("via {}", Color::Yellow.bold().paint("↯ v0.6.0 ")));
        assert_eq!(expected, actual);
        dir.close()
    }
}
