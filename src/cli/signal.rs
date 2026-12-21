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
    // A persistent stream is registered synchronously, before readiness. Keep
    // using the same stream for the second signal so it stays queued even if
    // the diagnostic writer is slow or blocked.
    #[cfg(unix)]
    let mut interrupts =
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
            Ok(interrupts) => interrupts,
            Err(error) => {
                let _ = ready.send(Err(format!("Cannot listen for Ctrl+C: {error}")));
                return;
            }
        };
    #[cfg(windows)]
    let mut interrupts = match tokio::signal::windows::ctrl_c() {
        Ok(interrupts) => interrupts,
        Err(error) => {
            let _ = ready.send(Err(format!("Cannot listen for Ctrl+C: {error}")));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let received = tokio::select! {
        received = interrupts.recv() => received.is_some(),
        _ = &mut shutdown => false,
    };
    if !received {
        return;
    }
    control.stop.store(true, Ordering::Relaxed);
    // Write the notice from its own thread: if stderr is a full pipe and the
    // write blocks, this listener must still reach the second Ctrl+C below.
    let notice = output.clone();
    let _ = std::thread::Builder::new()
        .name("retroloom-stopping".into())
        .spawn(move || notice.diagnostic("Stopping…"));

    tokio::select! {
        received = interrupts.recv() => {
            if received.is_some() {
                std::process::exit(130);
            }
        }
        _ = &mut shutdown => {}
    }
}
