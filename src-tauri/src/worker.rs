use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

/// How long the app waits for the worker to answer `shutdown` before it kills the process.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// Owns the Python runtime process and speaks the JSON-lines protocol over its stdin/stdout.
pub struct PythonWorker {
    child: Child,
    requests: SyncSender<String>,
    lines: Receiver<String>,
    next_id: u64,
}

impl PythonWorker {
    /// `on_log` receives every stderr line of the worker (tracebacks, diagnostics).
    pub fn spawn(
        python: &str,
        script: &Path,
        on_log: impl Fn(String) + Send + 'static,
    ) -> Result<Self, String> {
        let mut command = Command::new(python);
        command
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("Failed to start Python worker '{python}': {e}"))?;

        let mut stdin = child.stdin.take().ok_or("Worker stdin unavailable")?;
        let stdout = child.stdout.take().ok_or("Worker stdout unavailable")?;
        let stderr = child.stderr.take().ok_or("Worker stderr unavailable")?;

        let (requests, queue) = mpsc::sync_channel::<String>(1);
        thread::spawn(move || {
            for request in queue {
                if writeln!(stdin, "{request}")
                    .and_then(|_| stdin.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        let (tx, lines) = mpsc::sync_channel(32);
        thread::spawn(move || {
            let mut stream = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                if stream
                    .by_ref()
                    .take(1024 * 1024 + 1)
                    .read_line(&mut line)
                    .is_err()
                    || line.len() > 1024 * 1024
                    || !line.ends_with('\n')
                    || tx.send(line).is_err()
                {
                    break;
                }
            }
        });
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                on_log(line);
            }
        });

        Ok(Self {
            child,
            requests,
            lines,
            next_id: 0,
        })
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Sends a request and waits for its response. `on_event` receives progress notifications.
    pub fn request(
        &mut self,
        method: &str,
        params: Value,
        on_event: impl FnMut(&Value),
    ) -> Result<Value, String> {
        // Piper may spend 30 seconds probing flags, then 120 seconds in inference.
        let timeout = Duration::from_secs(if method == "synthesize" { 165 } else { 45 });
        self.request_with_timeout(method, params, on_event, timeout)
    }

    fn request_with_timeout(
        &mut self,
        method: &str,
        params: Value,
        mut on_event: impl FnMut(&Value),
        timeout: Duration,
    ) -> Result<Value, String> {
        let deadline = Instant::now() + timeout;
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({ "id": id, "method": method, "params": params });
        self.requests
            .try_send(message.to_string())
            .map_err(|e| format!("Python worker input unavailable: {e}"))?;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let reply = if remaining.is_zero() {
                Err(RecvTimeoutError::Timeout)
            } else {
                self.lines.recv_timeout(remaining)
            };
            let line = match reply {
                Ok(line) => line,
                Err(error) => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(match error {
                        RecvTimeoutError::Timeout => {
                            format!("WORKER_TIMEOUT: {method} exceeded {timeout:?}")
                        }
                        RecvTimeoutError::Disconnected => {
                            "Python worker closed its response stream".into()
                        }
                    });
                }
            };
            let value: Value = serde_json::from_str(&line)
                .map_err(|e| format!("Invalid message from Python worker: {e}"))?;
            if value.get("event").is_some() {
                on_event(&value);
                continue;
            }
            if value["id"] != json!(id) {
                continue;
            }
            if let Some(error) = value.get("error") {
                return Err(error["message"]
                    .as_str()
                    .unwrap_or("Unknown worker error")
                    .to_string());
            }
            return Ok(value.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    /// Asks the worker to stop and waits at most `SHUTDOWN_GRACE`; a worker that hangs is killed.
    /// This must never block forever, otherwise the app cannot exit.
    pub fn shutdown(&mut self) {
        let message = json!({ "id": 0, "method": "shutdown", "params": {} });
        let _ = self.requests.try_send(message.to_string());
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for PythonWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn python() -> Option<&'static str> {
        ["python3", "python"].into_iter().find(|name| {
            Command::new(name)
                .arg("--version")
                .output()
                .is_ok_and(|out| out.status.success())
        })
    }

    fn script(name: &str, body: &str) -> std::path::PathBuf {
        let path =
            std::env::temp_dir().join(format!("eve-worker-{}-{name}.py", std::process::id()));
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn busy_worker_cannot_extend_request_deadline_with_progress() {
        let Some(python) = python() else { return };
        let path = script(
            "busy",
            r#"import sys, time
sys.stdin.readline()
while True:
    print('{"event":"progress"}', flush=True)
    time.sleep(.01)
"#,
        );
        let mut worker = PythonWorker::spawn(python, &path, |_| {}).unwrap();
        let result = worker.request_with_timeout(
            "synthesize",
            Value::Null,
            |_| {},
            Duration::from_millis(250),
        );
        assert!(result.unwrap_err().starts_with("WORKER_TIMEOUT"));
        assert!(!worker.is_running());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn shutdown_kills_a_hung_worker() {
        let Some(python) = python() else { return };
        let path = script("hung", "import time\ntime.sleep(60)\n");
        let mut worker = PythonWorker::spawn(python, &path, |_| {}).unwrap();
        let started = Instant::now();
        worker.shutdown();
        assert!(
            started.elapsed() < Duration::from_secs(6),
            "shutdown took {:?}",
            started.elapsed()
        );
        assert!(
            matches!(worker.child.try_wait(), Ok(Some(_))),
            "worker process is still running"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn shutdown_is_quick_for_a_well_behaved_worker() {
        let Some(python) = python() else { return };
        let path = script(
            "polite",
            "import sys, json\nfor line in sys.stdin:\n    req = json.loads(line)\n    print(json.dumps({'id': req['id'], 'result': {}}), flush=True)\n    break\n",
        );
        let mut worker = PythonWorker::spawn(python, &path, |_| {}).unwrap();
        let started = Instant::now();
        worker.shutdown();
        assert!(started.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_file(path);
    }
}
