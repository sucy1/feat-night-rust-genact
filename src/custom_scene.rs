use std::path::PathBuf;

use anyhow::Context;
use async_trait::async_trait;
use rand::{RngExt, rng};
use rand::seq::IndexedRandom;
use regex::Regex;
use serde::Deserialize;

use crate::args::AppConfig;
use crate::io::{csleep, newline, print};
use crate::modules::Module;

#[derive(Deserialize)]
pub struct CustomSceneConfig {
    pub lines: Vec<String>,
    pub words: Vec<String>,
}

impl CustomSceneConfig {
    pub fn from_file(path: &PathBuf) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path).with_context(|| {
            format!(
                "Failed to read custom scene config file '{}'",
                path.display()
            )
        })?;
        let config: CustomSceneConfig = serde_json::from_str(&content).with_context(|| {
            format!(
                "Failed to parse custom scene config file '{}'",
                path.display()
            )
        })?;
        if config.lines.is_empty() {
            anyhow::bail!(
                "'lines' array must not be empty in custom scene config file '{}'",
                path.display()
            );
        }
        if config.words.is_empty() {
            anyhow::bail!(
                "'words' array must not be empty in custom scene config file '{}'",
                path.display()
            );
        }
        Ok(config)
    }
}

pub struct CustomScene {
    config: CustomSceneConfig,
    path: PathBuf,
}

impl CustomScene {
    pub fn new(path: PathBuf) -> anyhow::Result<Self> {
        let config = CustomSceneConfig::from_file(&path)?;
        Ok(Self { config, path })
    }

    pub fn generate_line(&self) -> String {
        let mut rng = rng();
        let default_line = "...".to_string();
        let line_template = self
            .config
            .lines
            .choose(&mut rng)
            .unwrap_or(&default_line);
        let re = Regex::new(r"\{[^}]*\}").unwrap();
        let default_word = "???".to_string();
        let mut result = line_template.clone();
        loop {
            if !re.is_match(&result) {
                break;
            }
            let word = self
                .config
                .words
                .choose(&mut rng)
                .unwrap_or(&default_word);
            result = re.replace(&result, word.as_str()).to_string();
        }
        result
    }
}

#[async_trait(?Send)]
impl Module for CustomScene {
    fn name(&self) -> &'static str {
        "custom_scene"
    }

    fn signature(&self) -> String {
        format!("genact --custom-scene {}", self.path.display())
    }

    async fn run(&self, appconfig: &AppConfig) {
        let mut rng = rng();
        let num_lines = rng.random_range(10..50);
        for _ in 0..num_lines {
            let line = self.generate_line();
            print(line).await;
            newline().await;
            let sleep_length = rng.random_range(30..200);
            csleep(sleep_length).await;
            if appconfig.should_exit() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn write_json_file(content: &str) -> NamedTempFile {
        let mut file = NamedTempFile::new().unwrap();
        write!(file, "{content}").unwrap();
        file
    }

    #[test]
    fn test_load_valid_config() {
        let file = write_json_file(
            r#"{"lines": ["downloading {}...", "compiling {}..."], "words": ["kernel", "module", "driver"]}"#,
        );
        let config = CustomSceneConfig::from_file(&file.path().to_path_buf()).unwrap();
        assert_eq!(config.lines.len(), 2);
        assert_eq!(config.words.len(), 3);
        assert_eq!(config.lines[0], "downloading {}...");
        assert_eq!(config.words[0], "kernel");
    }

    #[test]
    fn test_load_missing_file() {
        let result = CustomSceneConfig::from_file(&PathBuf::from("/nonexistent/scene.json"));
        assert!(result.is_err());
        let msg = format!("{:#}", result.err().unwrap());
        assert!(
            msg.contains("Failed to read custom scene config file"),
            "unexpected msg: {msg}"
        );
        assert!(msg.contains("/nonexistent/scene.json"), "unexpected msg: {msg}");
    }

    #[test]
    fn test_load_invalid_json() {
        let file = write_json_file("not json at all");
        let result = CustomSceneConfig::from_file(&file.path().to_path_buf());
        assert!(result.is_err());
        let msg = format!("{:#}", result.err().unwrap());
        assert!(
            msg.contains("Failed to parse custom scene config file"),
            "unexpected msg: {msg}"
        );
    }

    #[test]
    fn test_load_empty_lines() {
        let file = write_json_file(r#"{"lines": [], "words": ["kernel"]}"#);
        let result = CustomSceneConfig::from_file(&file.path().to_path_buf());
        assert!(result.is_err());
        let msg = format!("{}", result.err().unwrap());
        assert!(
            msg.contains("'lines' array must not be empty"),
            "unexpected msg: {msg}"
        );
    }

    #[test]
    fn test_load_empty_words() {
        let file = write_json_file(r#"{"lines": ["downloading {}..."], "words": []}"#);
        let result = CustomSceneConfig::from_file(&file.path().to_path_buf());
        assert!(result.is_err());
        let msg = format!("{}", result.err().unwrap());
        assert!(
            msg.contains("'words' array must not be empty"),
            "unexpected msg: {msg}"
        );
    }

    #[test]
    fn test_placeholder_replacement_single() {
        let config = CustomSceneConfig {
            lines: vec!["downloading {}...".to_string()],
            words: vec!["kernel".to_string()],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        let line = scene.generate_line();
        assert_eq!(line, "downloading kernel...");
    }

    #[test]
    fn test_named_placeholder_single() {
        let config = CustomSceneConfig {
            lines: vec!["downloading {file}...".to_string()],
            words: vec!["kernel.tar.gz".to_string()],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        let line = scene.generate_line();
        assert_eq!(line, "downloading kernel.tar.gz...");
    }

    #[test]
    fn test_named_placeholder_multiple() {
        let config = CustomSceneConfig {
            lines: vec!["compiling {module} ({file})".to_string()],
            words: vec!["kernel".to_string(), "main.c".to_string()],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        let line = scene.generate_line();
        assert!(!line.contains('{'), "unexpected placeholder in: {line}");
        assert!(line.starts_with("compiling "), "unexpected: {line}");
    }

    #[test]
    fn test_mixed_placeholders() {
        let config = CustomSceneConfig {
            lines: vec!["{}: installing {pkg} to {} version {ver}".to_string()],
            words: vec![
                "info".to_string(),
                "libssl".to_string(),
                "/usr/local".to_string(),
                "1.0".to_string(),
            ],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        let line = scene.generate_line();
        assert!(!line.contains('{'), "unexpected placeholder in: {line}");
    }

    #[test]
    fn test_placeholder_replacement_multiple() {
        let config = CustomSceneConfig {
            lines: vec!["linking {} with {}...".to_string()],
            words: vec!["kernel".to_string(), "module".to_string()],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        let line = scene.generate_line();
        assert!(line.starts_with("linking "));
        assert!(line.contains(" with "));
        assert!(line.ends_with("..."));
        assert!(!line.contains("{}"));
    }

    #[test]
    fn test_placeholder_no_placeholder() {
        let config = CustomSceneConfig {
            lines: vec!["build complete".to_string()],
            words: vec!["kernel".to_string()],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        let line = scene.generate_line();
        assert_eq!(line, "build complete");
    }

    #[test]
    fn test_custom_scene_new_valid() {
        let file = write_json_file(
            r#"{"lines": ["downloading {}..."], "words": ["kernel", "module"]}"#,
        );
        let result = CustomScene::new(file.path().to_path_buf());
        assert!(result.is_ok());
        let scene = result.unwrap();
        assert_eq!(scene.name(), "custom_scene");
        assert!(scene.signature().starts_with("genact --custom-scene"));
    }

    #[test]
    fn test_custom_scene_new_invalid() {
        let file = write_json_file(r#"{"lines": [], "words": []}"#);
        let result = CustomScene::new(file.path().to_path_buf());
        assert!(result.is_err());
    }

    #[test]
    fn test_generate_line_uses_words() {
        let config = CustomSceneConfig {
            lines: vec!["processing {}...".to_string()],
            words: vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()],
        };
        let scene = CustomScene {
            config,
            path: PathBuf::from("test.json"),
        };
        for _ in 0..20 {
            let line = scene.generate_line();
            assert!(
                line == "processing alpha..."
                    || line == "processing beta..."
                    || line == "processing gamma...",
                "unexpected line: {line}"
            );
        }
    }
}
