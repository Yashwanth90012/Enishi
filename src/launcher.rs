use crate::{Invalid, Result};
use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub const ROLES: [&str; 10] = [
    "coach",
    "analyst",
    "specialist",
    "fin",
    "supply",
    "dock",
    "rogue",
    "fan1",
    "fan2",
    "abacus",
];
pub struct Worker {
    child: Child,
    _slot: OwnedSemaphorePermit,
    started: Instant,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Worker {
    pub fn failed(&mut self, waiting: bool) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
            || (waiting && self.started.elapsed() > Duration::from_secs(12))
    }
    pub fn launch(
        pool: Arc<Semaphore>,
        port: u16,
        sid: &str,
        role: &str,
        ticket: &str,
    ) -> Result<Self> {
        if port == 0 || !ROLES.contains(&role) {
            return Err(Invalid("launcher unavailable"));
        }
        let slot = pool
            .try_acquire_owned()
            .map_err(|_| Invalid("Worker capacity reached. Close another sandbox and retry."))?;
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.env_clear()
            .args([
                "worker",
                "--port",
                &port.to_string(),
                "--session",
                sid,
                "--role",
                role,
                "--delay-ms",
                "610",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
            if let Some(root) = std::env::var_os("SystemRoot") {
                cmd.env("SystemRoot", root);
            }
        }
        let mut w = Self {
            child: cmd.spawn()?,
            _slot: slot,
            started: Instant::now(),
        };
        writeln!(
            w.child
                .stdin
                .take()
                .ok_or(Invalid("worker input unavailable"))?,
            "{ticket}"
        )?;
        Ok(w)
    }
}

pub struct Rate {
    start: Instant,
    count: u32,
}
impl Default for Rate {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            count: 0,
        }
    }
}
impl Rate {
    pub fn allow(&mut self, max: u32, seconds: u64) -> bool {
        if self.start.elapsed() >= Duration::from_secs(seconds) {
            *self = Self::default()
        }
        if self.count >= max {
            return false;
        }
        self.count += 1;
        true
    }
}
