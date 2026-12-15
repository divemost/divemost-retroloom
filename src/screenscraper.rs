use std::time::Duration;

pub struct Credentials {
    pub developer_id: String,
    pub developer_password: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ApiError {
    MissingCredentials,
    Transport,
    Authentication,
    RateLimited,
    Http(u16),
    InvalidResponse,
    NotFound,
    UnsupportedSystem,
}

pub struct Client {
    http: reqwest::Client,
}

impl Client {
    pub fn new() -> Result<Self, ApiError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ApiError::Transport)?;
        Ok(Self { http })
    }

    pub async fn authenticate(&self, c: &Credentials) -> Result<(), ApiError> {
        if [
            &c.developer_id,
            &c.developer_password,
            &c.username,
            &c.password,
        ]
        .iter()
        .any(|s| s.is_empty())
        {
            return Err(ApiError::MissingCredentials);
        }
        let response = self
            .http
            .get("https://api.screenscraper.fr/api2/ssuserInfos.php")
            .query(&[
                ("devid", c.developer_id.as_str()),
                ("devpassword", c.developer_password.as_str()),
                ("ssid", c.username.as_str()),
                ("sspassword", c.password.as_str()),
                ("softname", "Retroloom"),
                ("output", "json"),
            ])
            .send()
            .await
            .map_err(|_| ApiError::Transport)?;
        classify_status(response.status().as_u16())?;
        let data: serde_json::Value = response
            .json()
            .await
            .map_err(|_| ApiError::InvalidResponse)?;
        let id = data.pointer("/response/ssuser/id").and_then(|v| v.as_str());
        if id.is_some_and(|id| id.eq_ignore_ascii_case(&c.username)) {
            Ok(())
        } else {
            Err(ApiError::InvalidResponse)
        }
    }
}

fn classify_status(status: u16) -> Result<(), ApiError> {
    match status {
        200 => Ok(()),
        401 | 403 => Err(ApiError::Authentication),
        429 => Err(ApiError::RateLimited),
        other => Err(ApiError::Http(other)),
    }
}

pub fn system_id(system: &str) -> Option<u32> {
    match system {
        "megadrive" => Some(1),
        "nes" => Some(3),
        "snes" => Some(4),
        "gb" => Some(9),
        "gbc" => Some(10),
        "n64" => Some(14),
        "nds" => Some(15),
        "gamegear" => Some(21),
        "mastersystem" => Some(2),
        "atari2600" => Some(26),
        "gba" => Some(12),
        "psx" => Some(57),
        _ => None,
    }
}

impl Client {
    /// Returns provider game data for later normalization. Never log the raw response.
    pub async fn lookup(
        &self,
        c: &Credentials,
        system: &str,
        filename: &str,
        hash: &crate::roms::Fingerprint,
    ) -> Result<serde_json::Value, ApiError> {
        if [
            &c.developer_id,
            &c.developer_password,
            &c.username,
            &c.password,
        ]
        .iter()
        .any(|s| s.is_empty())
        {
            return Err(ApiError::MissingCredentials);
        }
        let system = system_id(system)
            .ok_or(ApiError::UnsupportedSystem)?
            .to_string();
        let size = hash.size.to_string();
        let response = self
            .http
            .get("https://api.screenscraper.fr/api2/jeuInfos.php")
            .query(&[
                ("devid", c.developer_id.as_str()),
                ("devpassword", c.developer_password.as_str()),
                ("ssid", c.username.as_str()),
                ("sspassword", c.password.as_str()),
                ("softname", "Retroloom"),
                ("output", "json"),
                ("systemeid", system.as_str()),
                ("romtype", "rom"),
                ("romnom", filename),
                ("romtaille", size.as_str()),
                ("crc", hash.crc32.as_str()),
                ("md5", hash.md5.as_str()),
                ("sha1", hash.sha1.as_str()),
            ])
            .send()
            .await
            .map_err(|_| ApiError::Transport)?;
        if response.status().as_u16() == 404 {
            return Err(ApiError::NotFound);
        }
        classify_status(response.status().as_u16())?;
        let data: serde_json::Value = response
            .json()
            .await
            .map_err(|_| ApiError::InvalidResponse)?;
        data.pointer("/response/jeu")
            .filter(|v| v.is_object())
            .cloned()
            .ok_or(ApiError::InvalidResponse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_http_errors() {
        assert_eq!(classify_status(403), Err(ApiError::Authentication));
        assert_eq!(classify_status(429), Err(ApiError::RateLimited));
        assert_eq!(classify_status(503), Err(ApiError::Http(503)));
        assert_eq!(classify_status(200), Ok(()));
    }
}
