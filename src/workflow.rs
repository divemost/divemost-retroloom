use crate::{roms::{self, Rom}, screenscraper::{Client, Credentials, ApiError}, metadata::{self, GameMetadata, MediaKind}};

#[derive(Debug)]
pub enum WorkflowError {
    Rom(std::io::Error),
    AmbiguousArchive,
    InvalidFilename,
    Provider(ApiError),
}

pub struct PreparedGame {
    pub metadata: GameMetadata,
    pub media: Vec<(MediaKind, String)>,
}

/// Prepare a single game without writing to disk. Ambiguous archives require user selection.
/// Provider media URLs may contain credentials; do not log or persist them.
pub async fn prepare(client: &Client, credentials: &Credentials, rom: &Rom,
    language: &str, regions: &[&str], kinds: &[MediaKind]) -> Result<PreparedGame, WorkflowError> {
    let owned = Rom { system: rom.system.clone(), path: rom.path.clone() };
    let candidates = tokio::task::spawn_blocking(move || roms::identify(&owned))
        .await.map_err(|_| WorkflowError::Rom(std::io::Error::other("Identification worker failed")))?
        .map_err(WorkflowError::Rom)?;
    if candidates.len() != 1 { return Err(WorkflowError::AmbiguousArchive); }
    let candidate = &candidates[0];
    let filename = candidate.member.as_deref().or_else(|| rom.path.file_name().and_then(|n| n.to_str()))
        .ok_or(WorkflowError::InvalidFilename)?;
    let game = client.lookup(credentials, &rom.system, filename, &candidate.fingerprint)
        .await.map_err(WorkflowError::Provider)?;
    let metadata = metadata::normalize(&game, language, regions);
    let media = kinds.iter().filter_map(|kind| metadata::select_media(&game, *kind, regions)
        .map(|url| (*kind, url))).collect();
    Ok(PreparedGame { metadata, media })
}
