use crate::{
    metadata::{self, GameMetadata, MediaKind},
    roms::{self, Rom},
    screenscraper::{ApiError, Client, Credentials},
};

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
pub async fn prepare(
    client: &Client,
    credentials: &Credentials,
    rom: &Rom,
    language: &str,
    regions: &[&str],
    kinds: &[MediaKind],
) -> Result<PreparedGame, WorkflowError> {
    let owned = Rom {
        system: rom.system.clone(),
        path: rom.path.clone(),
    };
    let candidates = tokio::task::spawn_blocking(move || roms::identify(&owned))
        .await
        .map_err(|_| WorkflowError::Rom(std::io::Error::other("Identification worker failed")))?
        .map_err(WorkflowError::Rom)?;
    if candidates.len() != 1 {
        return Err(WorkflowError::AmbiguousArchive);
    }
    let candidate = &candidates[0];
    let filename = candidate
        .member
        .as_deref()
        .or_else(|| rom.path.file_name().and_then(|n| n.to_str()))
        .ok_or(WorkflowError::InvalidFilename)?;
    let game = client
        .lookup(credentials, &rom.system, filename, &candidate.fingerprint)
        .await
        .map_err(WorkflowError::Provider)?;
    let metadata = metadata::normalize(&game, language, regions);
    let media = kinds
        .iter()
        .filter_map(|kind| metadata::select_media(&game, *kind, regions).map(|url| (*kind, url)))
        .collect();
    Ok(PreparedGame { metadata, media })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchStop {
    Complete,
    Cancelled,
    Authentication,
    RateLimited,
}

/// Process sequentially to respect provider quotas. Cancellation is cooperative
/// between games; an active request or hashing operation may finish first.
/// The callback must not log raw provider media URLs.
pub async fn prepare_batch(
    client: &Client,
    credentials: &Credentials,
    roms: &[Rom],
    preferences: (&str, &[&str], &[MediaKind]),
    cancelled: &std::sync::atomic::AtomicBool,
    mut on_result: impl FnMut(usize, &Rom, Result<PreparedGame, WorkflowError>),
) -> BatchStop {
    let (language, regions, kinds) = preferences;
    use std::sync::atomic::Ordering;
    if cancelled.load(Ordering::Relaxed) {
        return BatchStop::Cancelled;
    }
    for (index, rom) in roms.iter().enumerate() {
        if cancelled.load(Ordering::Relaxed) {
            return BatchStop::Cancelled;
        }
        let result = prepare(client, credentials, rom, language, regions, kinds).await;
        let stop = match &result {
            Err(WorkflowError::Provider(
                ApiError::Authentication | ApiError::MissingCredentials,
            )) => Some(BatchStop::Authentication),
            Err(WorkflowError::Provider(ApiError::RateLimited)) => Some(BatchStop::RateLimited),
            _ => None,
        };
        on_result(index, rom, result);
        if let Some(reason) = stop {
            return reason;
        }
    }
    if cancelled.load(Ordering::Relaxed) {
        BatchStop::Cancelled
    } else {
        BatchStop::Complete
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    #[tokio::test]
    async fn cancelled_batch_does_not_call_provider() {
        let client = Client::new().unwrap();
        let credentials = Credentials {
            developer_id: String::new(),
            developer_password: String::new(),
            username: String::new(),
            password: String::new(),
        };
        let rom = Rom {
            system: "gba".into(),
            path: "nonexistent.gba".into(),
        };
        let stop = prepare_batch(
            &client,
            &credentials,
            &[rom],
            ("en", &["eu"], &[]),
            &AtomicBool::new(true),
            |_, _, _| panic!("Unexpected callback"),
        )
        .await;
        assert_eq!(stop, BatchStop::Cancelled);
    }
}
