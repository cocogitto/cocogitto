use cocogitto_settings::Settings;
use log::warn;
use once_cell::sync::Lazy;

/// Settings of the repository in the current directory, loaded on first access.
///
/// Falls back to [`Settings::default`] when the current directory is not in a
/// git repository, when the repository is bare, or when the config file cannot
/// be read.
pub static SETTINGS: Lazy<Settings> = Lazy::new(|| {
    if let Ok(repo) = git2::Repository::discover(".") {
        let settings = match repo.workdir() {
            Some(repo_path) => Settings::try_from(repo_path),
            None => Ok(Settings::default()),
        };
        if let Err(err) = settings.as_ref() {
            warn!("Failed to get config, falling back to default: {err}");
        }

        return settings.unwrap_or_default();
    }

    Settings::default()
});
