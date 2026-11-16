//! Interactive helpers of the command line (prompts, config editing, console output).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use inquire::validator::{StringValidator, Validation};
use inquire::{Confirm, CustomUserError, Text};
use log::{Level, LevelFilter};
use mcwpack::Config;

pub fn init_logger(verbosity: LevelFilter) {
    env_logger::builder().format(|buf, record| {
        writeln!(buf, "{} {}", match record.level() {
            Level::Trace => console::style("(-)").black().bold(),
            Level::Debug => console::style("(>)").magenta().bold(),
            Level::Info => console::style("(i)").cyan().bold(),
            Level::Warn => console::style("(!)").yellow().bold(),
            Level::Error => console::style("(x)").red().bold(),
        }, match record.level() {
            Level::Warn => console::style(record.args()).yellow(),
            Level::Error => console::style(record.args()).red(),
            _ => console::style(record.args()),
        })
    }).filter(Some("mcwpack"), verbosity).init();
}

pub fn print_start(path: &Path) {
    println!(
        "  {} {} ({})",
        console::style("Packaging").green().bold(),
        path.file_name().unwrap_or_default().to_string_lossy(),
        path.display(),
    );
}

pub fn print_finish(path: &Path, duration: &Duration) {
    println!(
        "   {} {} ({}) in {:.2}s",
        console::style("Finished").green().bold(),
        path.file_name().unwrap_or_default().to_string_lossy(),
        path.display(),
        duration.as_secs_f32(),
    );
}

pub fn confirm(message: &str, default: bool) -> bool {
    Confirm::new(message).with_default(default).prompt().unwrap_or(default)
}

#[derive(Clone)]
struct PathValidator {
    exists: bool,
}

impl StringValidator for PathValidator {
    fn validate(&self, input: &str) -> Result<Validation, CustomUserError> {
        let path = clean_path(input);
        Ok(if path.as_os_str().is_empty() {
            Validation::Invalid("A non empty path is required".into())
        } else if self.exists && !path.exists() {
            Validation::Invalid(format!("An existing path is required ({} not found)", path.display()).into())
        } else {
            Validation::Valid
        })
    }
}

/// Clean a typed or pasted path: trims whitespace and surrounding quotes
/// (e.g. from Windows "Copy as path" or drag and drop into the terminal).
fn clean_path(input: &str) -> PathBuf {
    let input = input.trim();
    let unquoted = ['"', '\''].iter().find_map(|&q| {
        input.strip_prefix(q).and_then(|s| s.strip_suffix(q))
    });
    PathBuf::from(unquoted.unwrap_or(input).trim())
}

pub fn enter_path(message: &str, exists: bool) -> PathBuf {
    loop {
        if let Ok(value) = Text::new(message).with_validator(PathValidator { exists }).prompt() {
            return clean_path(&value);
        }
    }
}

/// Like [`Path::canonicalize`] but without the `\\?\` verbatim prefix on Windows
/// (only stripped for regular drive paths).
pub fn canonicalize(path: &Path) -> std::io::Result<PathBuf> {
    let path = path.canonicalize()?;
    #[cfg(windows)]
    if let Some(rest) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\"))
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return Ok(PathBuf::from(rest));
    }
    Ok(path)
}

/// Load the config file, offering to edit it when it is missing or invalid
/// (unless `noprompt` is set).
pub fn load_config(path: &Path, noprompt: bool) -> Option<Config> {
    let path = std::path::absolute(path).ok()?;
    let base = path.parent()?.to_owned();

    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => match Config::parse(&contents, &base) {
            Ok(config) => return Some(config),
            Err(err) => {
                log::error!("could not parse the config file ({err})");
                contents
            },
        },
        Err(err) => {
            log::error!("could not read the config file ({err})");
            Config::DEFAULT.to_owned()
        },
    };

    match noprompt {
        true => None,
        false => edit_config(&path, &base, &contents),
    }
}

fn edit_config(path: &Path, base: &Path, contents: &str) -> Option<Config> {
    let mut contents = contents.to_owned();
    loop {
        if !confirm("Do you want to edit the config file?", true) {
            return None;
        }

        contents = edit::edit(&contents).map_err(|err| {
            log::error!("could not edit the config file ({err})");
        }).ok()?;

        match Config::parse(&contents, base) {
            Err(err) => log::error!("could not parse the config file ({err})"),
            Ok(config) => {
                if confirm("Do you want to save the config file?", true) {
                    std::fs::write(path, &contents).unwrap_or_else(|err| {
                        log::error!("could not save the config file ({err})");
                    });
                }
                return Some(config);
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn clean_path_strips_whitespace_and_quotes() {
        let expected = Path::new(r"C:\saves\Makers Wars II");
        for input in [
            r"C:\saves\Makers Wars II",
            r#""C:\saves\Makers Wars II""#,
            r"'C:\saves\Makers Wars II'",
            "  \"C:\\saves\\Makers Wars II\"  \n",
        ] {
            assert_eq!(clean_path(input), expected, "{input:?}");
        }
        // unbalanced or inner quotes are kept
        assert_eq!(clean_path(r#""a"#), Path::new(r#""a"#));
        assert_eq!(clean_path(r#"it's"#), Path::new("it's"));
        assert_eq!(clean_path(r#""""#), Path::new(""));
    }

    #[test]
    fn validator_accepts_quoted_existing_path() {
        let tmp = tempdir().unwrap();
        let quoted = format!("\"{}\"", tmp.path().display());
        let validator = PathValidator { exists: true };
        assert!(matches!(validator.validate(&quoted).unwrap(), Validation::Valid));
        assert!(matches!(validator.validate("\"\"").unwrap(), Validation::Invalid(_)));
        assert!(matches!(validator.validate(&format!("{quoted}x")).unwrap(), Validation::Invalid(_)));
    }

    #[test]
    fn canonicalize_returns_plain_absolute_path() {
        let tmp = tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("a")).unwrap();

        let path = canonicalize(&tmp.path().join("a").join("..").join("a")).unwrap();
        assert!(path.is_absolute());
        assert!(path.ends_with("a"));
        assert!(!path.to_string_lossy().starts_with(r"\\?\"));
        assert!(canonicalize(&tmp.path().join("missing")).is_err());
    }

    #[test]
    fn noprompt_rejects_missing_and_invalid_config() {
        let tmp = tempdir().unwrap();
        let file = |name: &str| tmp.path().join(name);

        assert!(load_config(&file("missing.yaml"), true).is_none());
        std::fs::write(file("bad.yaml"), "name: [").unwrap();
        assert!(load_config(&file("bad.yaml"), true).is_none());
        std::fs::write(file("ok.yaml"), Config::DEFAULT).unwrap();
        assert!(load_config(&file("ok.yaml"), true).is_some());
    }
}
