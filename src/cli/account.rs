use crate::{
    api_log::ApiLog,
    engine::Control,
    screenscraper::{AccountInfo, ApiError},
};
use serde::Serialize;
use std::sync::Arc;

use super::{
    Env, OnlineClient, api_failure, developer_kind, online_lock,
    output::{Exit, Failure, Output},
    runtime, session_log,
    settings::SavedSettings,
    signal,
};

#[derive(Serialize)]
struct AccountOutput {
    account: &'static str,
    developer: &'static str,
    quota: QuotaOutput,
}

#[derive(Serialize)]
struct QuotaOutput {
    requests_today: Option<u64>,
    requests_per_day: Option<u64>,
    unrecognised_today: Option<u64>,
    unrecognised_per_day: Option<u64>,
    requests_per_minute: Option<u64>,
}

impl From<AccountInfo> for QuotaOutput {
    fn from(info: AccountInfo) -> Self {
        Self {
            requests_today: info.requests_today,
            requests_per_day: info.requests_per_day,
            unrecognised_today: info.unrecognised_today,
            unrecognised_per_day: info.unrecognised_per_day,
            requests_per_minute: info.requests_per_minute,
        }
    }
}

pub fn run<P, F>(
    env: &Env,
    saved: &SavedSettings,
    verbose: bool,
    output: &Output,
    factory: F,
) -> i32
where
    P: OnlineClient,
    F: FnOnce(ApiLog) -> Result<P, ApiError>,
{
    let _online = match online_lock(env) {
        Ok(lock) => lock,
        Err(failure) => return output.failure(&failure),
    };
    let credentials = match (env.credentials)() {
        Ok(credentials) => credentials,
        Err(error) => return output.failure(&api_failure(error)),
    };
    let log = session_log(saved, output);
    let client = match factory(log.clone()) {
        Ok(client) => client,
        Err(error) => return output.failure(&api_failure(error)),
    };
    let runtime = match runtime() {
        Ok(runtime) => runtime,
        Err(failure) => return output.failure(&failure),
    };
    let control = Arc::new(Control {
        log: log.clone(),
        ..Control::default()
    });
    // Held until the command returns, after its last output, so a second
    // Ctrl+C still ends the process if writing that output blocks.
    let _watcher = match signal::watch(&control, output) {
        Ok(watcher) => watcher,
        Err(failure) => return output.failure(&failure),
    };
    let result = runtime.block_on(control.interruptible(client.account(&credentials)));
    runtime.block_on(client.wait_idle());
    let stopped = control.stopped();

    match result {
        _ if stopped => finish_error(output, &log, verbose, cancelled()),
        None => finish_error(output, &log, verbose, cancelled()),
        Some(Err(error)) => finish_error(output, &log, verbose, api_failure(error)),
        Some(Ok(info)) => {
            if verbose {
                output.verbose(&log);
            }
            let quota = QuotaOutput::from(info);
            if !output.json {
                output.line("Account verified");
                output.line(&format!("Developer: {}", developer_kind()));
                for (label, value) in [
                    ("Requests today", quota.requests_today),
                    ("Requests per day", quota.requests_per_day),
                    ("Unrecognised today", quota.unrecognised_today),
                    ("Unrecognised per day", quota.unrecognised_per_day),
                    ("Requests per minute", quota.requests_per_minute),
                ] {
                    output.line(&format!(
                        "{label}: {}",
                        value.map_or_else(|| "unknown".into(), |value| value.to_string())
                    ));
                }
            }
            output.success(AccountOutput {
                account: "verified",
                developer: developer_kind(),
                quota,
            })
        }
    }
}

fn cancelled() -> Failure {
    Failure::new(Exit::Cancelled, "cancelled", "Cancelled")
}

fn finish_error(output: &Output, log: &ApiLog, verbose: bool, failure: Failure) -> i32 {
    if verbose {
        output.verbose(log);
    }
    output.failure(&failure)
}
