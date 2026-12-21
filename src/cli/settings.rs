//! Read eframe's saved preferences without ever writing app.ron.
use crate::{
    engine::{Options, Policy},
    metadata::{LANGUAGES, MediaKind},
    storage::Keep,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use super::args::{PolicyArg, SettingsArgs};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct SavedSettings {
    pub options: Options,
    pub aliases: String,
    pub log_dir: PathBuf,
    pub keep_logs: Keep,
}

impl Default for SavedSettings {
    fn default() -> Self {
        Self {
            options: Options::default(),
            aliases: String::new(),
            log_dir: PathBuf::new(),
            keep_logs: Keep::default(),
        }
    }
}

#[derive(Debug)]
pub struct SettingsError {
    pub message: String,
}

impl SettingsError {
    fn unreadable(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            message: format!(
                "Cannot read saved settings {}: {error}. Use --defaults to ignore them.",
                path.display()
            ),
        }
    }
}

/// Read `app.ron`, whose eframe representation is a map containing a RON
/// string under `preferences`. Unknown desktop-only fields inside that string
/// are deliberately ignored by `SavedSettings`.
pub fn read(
    settings_dir: Option<&Path>,
    defaults: bool,
) -> Result<(SavedSettings, &'static str), SettingsError> {
    if defaults {
        return Ok((SavedSettings::default(), "defaults"));
    }
    let Some(dir) = settings_dir else {
        return Ok((SavedSettings::default(), "defaults"));
    };
    let path = dir.join("app.ron");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((SavedSettings::default(), "defaults"));
        }
        Err(error) => return Err(SettingsError::unreadable(&path, error)),
    };
    let map: BTreeMap<String, String> =
        ron::from_str(&text).map_err(|error| SettingsError::unreadable(&path, error))?;
    let preferences = map
        .get("preferences")
        .ok_or_else(|| SettingsError::unreadable(&path, "the preferences entry is missing"))?;
    let saved =
        ron::from_str(preferences).map_err(|error| SettingsError::unreadable(&path, error))?;
    Ok((saved, "saved"))
}

pub fn validate_flags(args: &SettingsArgs) -> Result<(), String> {
    if args.refresh_metadata && (args.policy.is_some() || args.media.is_some() || args.media_only) {
        return Err(
            "--refresh-metadata cannot be combined with --policy, --media, or --media-only.".into(),
        );
    }
    if let Some(language) = &args.language
        && !LANGUAGES.iter().any(|(code, _)| *code == language.as_str())
    {
        return Err(format!(
            "Unsupported language '{language}'. Use one of: {}",
            LANGUAGES
                .iter()
                .map(|(code, _)| *code)
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if args.media.is_some() {
        media_kinds(args.media.as_deref().unwrap())?;
    }
    for alias in &args.aliases {
        let valid = alias
            .split_once('=')
            .is_some_and(|(folder, system)| !folder.trim().is_empty() && !system.trim().is_empty());
        if !valid {
            return Err(format!("Invalid alias '{alias}'. Use folder=system."));
        }
    }
    Ok(())
}

/// Saved settings, then explicit command-line overrides.
pub fn apply(mut saved: SavedSettings, args: &SettingsArgs) -> Result<SavedSettings, String> {
    if !args.aliases.is_empty() {
        saved.aliases = args.aliases.join(",");
    }
    if args.refresh_metadata {
        saved.options = saved.options.metadata_refresh();
    }
    if let Some(policy) = args.policy {
        saved.options.policy = match policy {
            PolicyArg::Fill => Policy::Fill,
            PolicyArg::Skip => Policy::Skip,
            PolicyArg::Replace => Policy::Replace,
        };
    }
    if let Some(media) = &args.media {
        saved.options.kinds = media_kinds(media)?;
    }
    if args.media_only {
        saved.options.media_only = true;
    }
    if args.filename_fallback {
        saved.options.filename_fallback = true;
    }
    if args.no_filename_fallback {
        saved.options.filename_fallback = false;
    }
    if let Some(language) = &args.language {
        saved.options.language = language.clone();
    }
    if let Some(regions) = &args.regions {
        saved.options.regions = regions.clone();
    }
    if let Some(width) = args.width {
        saved.options.width = width;
    }
    Ok(saved)
}

pub fn media_name(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Box2d => "box2d",
        MediaKind::Box3d => "box3d",
        MediaKind::Screenshot => "screenshot",
        MediaKind::Wheel => "logo",
        MediaKind::Fanart => "fanart",
        MediaKind::Video => "video",
    }
}

fn media_kinds(list: &str) -> Result<Vec<MediaKind>, String> {
    if list.trim().eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }
    let mut kinds = Vec::new();
    for value in list.split(',').map(str::trim) {
        let kind = match value.to_ascii_lowercase().as_str() {
            "box2d" | "cover" => MediaKind::Box2d,
            "box3d" => MediaKind::Box3d,
            "screenshot" => MediaKind::Screenshot,
            "logo" | "wheel" => MediaKind::Wheel,
            "fanart" => MediaKind::Fanart,
            "video" => MediaKind::Video,
            _ => {
                return Err(format!(
                    "Unknown media type '{value}'. Use box2d, box3d, screenshot, logo, fanart, video, or none."
                ));
            }
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if kinds.is_empty() {
        return Err("--media needs a comma-separated media type or 'none'.".into());
    }
    Ok(kinds)
}

#[derive(Serialize)]
pub struct SettingsOutput {
    pub source: &'static str,
    pub policy: &'static str,
    pub media: Vec<&'static str>,
    pub media_only: bool,
    pub refresh_metadata: bool,
}

pub fn output(saved: &SavedSettings, source: &'static str, args: &SettingsArgs) -> SettingsOutput {
    SettingsOutput {
        source,
        policy: match saved.options.policy {
            Policy::Fill => "fill",
            Policy::Skip => "skip",
            Policy::Replace => "replace",
        },
        media: saved
            .options
            .kinds
            .iter()
            .copied()
            .map(media_name)
            .collect(),
        media_only: saved.options.media_only,
        refresh_metadata: args.refresh_metadata,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_saved_settings_can_be_bypassed() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("app.ron"), "not ron").unwrap();
        assert!(read(Some(temp.path()), false).is_err());
        let (_, source) = read(Some(temp.path()), true).unwrap();
        assert_eq!(source, "defaults");
    }

    #[test]
    fn media_aliases_and_none_are_understood() {
        assert_eq!(media_kinds("cover,wheel,box2d").unwrap().len(), 2);
        assert!(media_kinds("none").unwrap().is_empty());
        assert!(media_kinds("").is_err());
        assert!(media_kinds("poster").is_err());
    }
}
