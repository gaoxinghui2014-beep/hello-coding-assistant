use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use coding_assistant_config::HermesToml;
use coding_assistant_runtime::process_tree::ProcessTree;

const MAX_BACKOFF: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct GatewayServerOptions {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub restart_backoff: Duration,
    pub stable_after: Duration,
}

impl GatewayServerOptions {
    #[must_use]
    pub fn from_table(table: &HermesToml) -> Option<Self> {
        Some(Self {
            program: table.bin.clone()?,
            args: table.args.clone(),
            env: table.env.clone(),
            restart_backoff: Duration::from_secs(1),
            stable_after: Duration::from_secs(30),
        })
    }
}

type FirstStart = Arc<(Mutex<Option<Result<(), String>>>, Condvar)>;

pub struct GatewayServer {
    shutdown: Arc<AtomicBool>,
    starts: Arc<AtomicUsize>,
    first_start: FirstStart,
    thread: Option<JoinHandle<()>>,
}

impl GatewayServer {
    pub fn spawn(options: GatewayServerOptions) -> Self {
        let shutdown = Arc::new(AtomicBool::new(false));
        let starts = Arc::new(AtomicUsize::new(0));
        let first_start: FirstStart = Arc::new((Mutex::new(None), Condvar::new()));
        let worker = {
            let shutdown = Arc::clone(&shutdown);
            let starts = Arc::clone(&starts);
            let first_start = Arc::clone(&first_start);
            thread::Builder::new()
                .name("hermes-gateway-server".to_string())
                .spawn(move || supervise(options, shutdown, starts, first_start))
                .expect("spawn the Hermes gateway server supervisor thread")
        };
        Self {
            shutdown,
            starts,
            first_start,
            thread: Some(worker),
        }
    }

    #[must_use]
    pub fn starts(&self) -> usize {
        self.starts.load(Ordering::Acquire)
    }

    /// Block until the first start attempt is known or `budget` runs out.
    pub fn first_start_outcome(&self, budget: Duration) -> Option<Result<(), String>> {
        let (lock, changed) = &*self.first_start;
        let deadline = Instant::now() + budget;
        let mut recorded = lock.lock().expect("Hermes gateway server start lock");
        while recorded.is_none() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            let (guard, _) = changed
                .wait_timeout(recorded, remaining)
                .expect("Hermes gateway server start lock");
            recorded = guard;
        }
        recorded.clone()
    }

    pub fn stop(mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

impl Drop for GatewayServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn server_command(options: &GatewayServerOptions) -> Command {
    let mut command = Command::new(&options.program);
    command
        .args(&options.args)
        .envs(&options.env)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}

fn record_first_start(first_start: &FirstStart, outcome: Result<(), String>) {
    let (lock, changed) = &**first_start;
    let mut recorded = lock.lock().expect("Hermes gateway server start lock");
    let was_first = recorded.is_none();
    *recorded = Some(outcome);
    drop(recorded);
    if was_first {
        changed.notify_all();
    }
}

fn outcome(child: &mut Child, shutdown: &AtomicBool) -> String {
    loop {
        if shutdown.load(Ordering::Acquire) {
            return "stopped".to_string();
        }
        match child.try_wait() {
            Ok(Some(status)) => return format!("exited with {status}"),
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(error) => return format!("could not be waited on: {error}"),
        }
    }
}

fn supervise(
    options: GatewayServerOptions,
    shutdown: Arc<AtomicBool>,
    starts: Arc<AtomicUsize>,
    first_start: FirstStart,
) {
    let mut backoff = options.restart_backoff;
    while !shutdown.load(Ordering::Acquire) {
        let started = Instant::now();
        let attempt = starts.fetch_add(1, Ordering::AcqRel) + 1;
        let started_child = server_command(&options).spawn();
        if attempt == 1 {
            record_first_start(
                &first_start,
                started_child
                    .as_ref()
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
            );
        }
        match started_child {
            Ok(mut child) => {
                let tree = ProcessTree::attach(&child);
                let result = outcome(&mut child, &shutdown);
                drop(tree);
                if shutdown.load(Ordering::Acquire) {
                    return;
                }
                tracing::warn!(
                    "Hermes gateway server {:?} {result}; restarting in {backoff:?}",
                    options.program
                );
            }
            Err(error) => tracing::debug!(
                "Hermes gateway server {:?} could not be started: {error}; retrying in {backoff:?}",
                options.program
            ),
        }
        if started.elapsed() >= options.stable_after {
            backoff = options.restart_backoff;
        }
        let deadline = Instant::now() + backoff;
        while Instant::now() < deadline && !shutdown.load(Ordering::Acquire) {
            thread::sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())));
        }
        backoff = backoff.saturating_mul(2).min(MAX_BACKOFF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_exits_is_restarted_until_the_supervisor_stops_it() {
        let options = GatewayServerOptions {
            program: std::env::current_exe().expect("test binary"),
            args: vec!["--list".to_string()],
            env: BTreeMap::new(),
            restart_backoff: Duration::from_millis(10),
            stable_after: Duration::from_secs(3600),
        };
        let server = GatewayServer::spawn(options);
        let deadline = Instant::now() + Duration::from_secs(60);
        while server.starts() < 3 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        let starts = Arc::clone(&server.starts);
        let seen = server.starts();
        assert!(
            seen >= 3,
            "a server that exits is restarted (starts: {seen})"
        );
        assert_eq!(
            server.first_start_outcome(Duration::from_secs(5)),
            Some(Ok(())),
            "the first start succeeded"
        );
        server.stop();
        thread::sleep(Duration::from_millis(250));
        assert_eq!(starts.load(Ordering::Acquire), seen, "no start after stop");
    }

    #[test]
    fn a_program_that_cannot_start_reports_why() {
        let options = GatewayServerOptions {
            program: PathBuf::from("coding-assistant-no-such-gateway-server"),
            args: Vec::new(),
            env: BTreeMap::new(),
            restart_backoff: Duration::from_secs(3600),
            stable_after: Duration::from_secs(3600),
        };
        let server = GatewayServer::spawn(options);
        let outcome = server
            .first_start_outcome(Duration::from_secs(10))
            .expect("the first attempt is reported");
        assert!(outcome.is_err(), "a missing program fails to start");
        assert_eq!(server.starts(), 1);
        server.stop();
    }

    #[test]
    fn server_options_need_a_program_and_default_to_a_one_second_backoff() {
        let mut table = HermesToml::default();
        assert!(GatewayServerOptions::from_table(&table).is_none());
        table.bin = Some(PathBuf::from("hermes-agent-server"));
        table.args = vec!["serve".to_string()];
        let options = GatewayServerOptions::from_table(&table).expect("options");
        assert_eq!(options.program, PathBuf::from("hermes-agent-server"));
        assert_eq!(options.args, vec!["serve".to_string()]);
        assert_eq!(options.restart_backoff, Duration::from_secs(1));
        assert_eq!(options.stable_after, Duration::from_secs(30));
    }
}
