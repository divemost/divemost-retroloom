/// The installer runs `retroloom --warm-up` once, hidden, during setup, so
/// Windows' first-run check of the new executable happens behind the
/// progress page instead of delaying the first real launch. The warm-up
/// process must exit successfully at once, before eframe starts, so it
/// needs no display and works on headless CI.
#[test]
fn warm_up_exits_successfully_at_once_without_a_window() {
    let started = std::time::Instant::now();
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_retroloom"))
        .arg("--warm-up")
        .status()
        .expect("the built binary starts");
    assert!(status.success(), "warm-up exited with {status}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "warm-up took {:?}",
        started.elapsed()
    );
}
