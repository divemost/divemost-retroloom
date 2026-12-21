use crate::systems::{ARCHIVES, Identity, KNULLI};
use serde::Serialize;

use super::output::Output;

#[derive(Serialize)]
struct SystemsOutput {
    profile: &'static str,
    systems: Vec<SystemOutput>,
}

#[derive(Serialize)]
struct SystemOutput {
    folder: &'static str,
    screenscraper_id: u32,
    identity: &'static str,
    extensions: Vec<&'static str>,
}

pub fn run(output: &Output) -> i32 {
    let systems: Vec<_> = KNULLI
        .iter()
        .map(|system| {
            let mut extensions = system.extensions.to_vec();
            if system.identity == Identity::Cartridge {
                extensions.extend(ARCHIVES.iter().copied());
            }
            SystemOutput {
                folder: system.folder,
                screenscraper_id: system.screenscraper,
                identity: match system.identity {
                    Identity::Cartridge => "cartridge",
                    Identity::Arcade => "arcade",
                    Identity::Disc => "disc",
                },
                extensions,
            }
        })
        .collect();
    if !output.json {
        output.line(&format!(
            "{:<16} {:>4}  {:<10} EXTENSIONS",
            "FOLDER", "ID", "IDENTITY"
        ));
        for system in &systems {
            output.line(&format!(
                "{:<16} {:>4}  {:<10} {}",
                system.folder,
                system.screenscraper_id,
                system.identity,
                system.extensions.join(",")
            ));
        }
    }
    output.success(SystemsOutput {
        profile: "knulli",
        systems,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_extension_is_accepted() {
        let output = SystemsOutput {
            profile: "knulli",
            systems: Vec::new(),
        };
        assert_eq!(output.profile, "knulli");
        for system in KNULLI {
            let mut extensions = system.extensions.to_vec();
            if system.identity == Identity::Cartridge {
                extensions.extend(ARCHIVES.iter().copied());
            }
            assert!(extensions.iter().all(|extension| system.accepts(extension)));
        }
    }
}
