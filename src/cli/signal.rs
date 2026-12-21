use crate::engine::Control;
use std::sync::{Arc, atomic::Ordering, mpsc};

use super::output::{Failure, Output};

/// A Ctrl+C listener driven independently of the command's current-thread
/// runtime. Dropping it shuts the listener down and joins its thread.
pub struct Watcher {
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The first Ctrl+C asks the engine to stop cooperatively. A second exits at once.
/// Registration completes before this returns, so synchronous engine work cannot
/// delay either signal delivery or cancellation.
pub fn watch(control: &Arc<Control>, output: &Output) -> Result<Watcher, Failure> {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let control = control.clone();
    let output = output.clone();
    let thread = std::thread::Builder::new()
        .name("retroloom-ctrl-c".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ =
                        ready_tx.send(Err(format!("Cannot start the Ctrl+C listener: {error}")));
                    return;
                }
            };
            runtime.block_on(listen(control, output, ready_tx, shutdown_rx));
        })
        .map_err(|error| Failure::internal(format!("Cannot start the Ctrl+C listener: {error}")))?;
    let watcher = Watcher {
        shutdown: Some(shutdown_tx),
        thread: Some(thread),
    };
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(watcher),
        Ok(Err(error)) => Err(Failure::internal(error)),
        Err(_) => Err(Failure::internal(
            "The Ctrl+C listener stopped unexpectedly.",
        )),
    }
}

async fn listen(
    control: Arc<Control>,
    output: Output,
    ready: mpsc::SyncSender<Result<(), String>>,
    mut shutdown: tokio::sync::oneshot::Receiver<()>,
) {
    let mut first = Box::pin(tokio::signal::ctrl_c());
    // Poll once before reporting readiness. `ctrl_c()` registers when first
    // polled, not when the future is constructed.
    let early = tokio::select! {
        biased;
        result = &mut first => Some(result),
        _ = std::future::ready(()) => None,
    };
    if let Some(Err(error)) = &early {
        let _ = ready.send(Err(format!("Cannot listen for Ctrl+C: {error}")));
        return;
    }
    let _ = ready.send(Ok(()));
    let received = match early {
        Some(result) => result.is_ok(),
        None => tokio::select! {
            result = &mut first => result.is_ok(),
            _ = &mut shutdown => false,
        },
    };
    if !received {
        return;
    }
    control.stop.store(true, Ordering::Relaxed);
    output.diagnostic("Stopping…");

    let mut second = Box::pin(tokio::signal::ctrl_c());
    tokio::select! {
        result = &mut second => {
            if result.is_ok() {
                std::process::exit(130);
            }
        }
        _ = &mut shutdown => {}
    }
}
