use crate::engine::Control;
use std::sync::{Arc, atomic::Ordering};

use super::output::Output;

/// The first Ctrl+C asks the engine to stop cooperatively. A second exits at once.
pub fn watch(control: &Arc<Control>, output: &Output) -> tokio::task::JoinHandle<()> {
    let control = control.clone();
    let output = output.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_err() {
            return;
        }
        control.stop.store(true, Ordering::Relaxed);
        output.diagnostic("Stopping…");
        let _ = tokio::signal::ctrl_c().await;
        std::process::exit(130);
    })
}
