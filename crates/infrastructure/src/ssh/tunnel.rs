use std::net::TcpListener;
use std::time::Duration;

use db_pro_core::domain::error::DbError;
use tokio::net::TcpStream;
use tokio::process::{Child, Command};

const TUNNEL_READY_TIMEOUT: Duration = Duration::from_secs(10);
const TUNNEL_READY_RETRY: Duration = Duration::from_millis(50);
const SSH_TEST_TIMEOUT: Duration = Duration::from_secs(10);

// `Debug` deliberately omitted: `password` would print in plaintext.
#[derive(Clone)]
pub struct SshTunnelConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub private_key_path: String,
    pub password: Option<String>,
}

pub struct SshTunnelHandle {
    local_port: u16,
    child: Child,
}

impl SshTunnelHandle {
    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    #[cfg(test)]
    pub(crate) async fn from_test_process(local_port: u16, child: Child) -> Result<Self, DbError> {
        SshTunnel::wait_until_ready(local_port, child).await
    }
}

impl Drop for SshTunnelHandle {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

pub struct SshTunnel;

impl SshTunnel {
    pub async fn start(
        config: &SshTunnelConfig,
        remote_host: &str,
        remote_port: u16,
    ) -> Result<SshTunnelHandle, DbError> {
        let local_port = find_available_port()?;

        let mut command = Self::build_start_command(config, remote_host, remote_port, local_port);
        let child = command
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| DbError::ConnectionFailed(format!("failed to start SSH tunnel process: {error}")))?;
        Self::wait_until_ready(local_port, child).await
    }

    fn build_start_command(config: &SshTunnelConfig, remote_host: &str, remote_port: u16, local_port: u16) -> Command {
        let mut command = if let Some(password) = config.password.as_deref() {
            let mut command = Command::new("sshpass");
            command.args(["-e", "ssh"]).env("SSHPASS", password);
            command
        } else {
            Command::new("ssh")
        };
        command.args([
            "-N",
            "-o",
            "ExitOnForwardFailure=yes",
            "-o",
            "ServerAliveInterval=30",
            "-o",
            "ServerAliveCountMax=3",
        ]);
        if config.password.is_none() {
            // Key auth: the spawned process has no way to answer an interactive
            // prompt (key passphrase, unknown host key). Fail fast instead of
            // blocking on stdin until the ready-timeout kills it — same rule
            // `build_test_command` already applies.
            command.args(["-o", "BatchMode=yes"]);
        }
        if !config.private_key_path.is_empty() {
            command.args(["-i", &config.private_key_path]);
        }
        command.args([
            "-L",
            &format!("{local_port}:{remote_host}:{remote_port}"),
            "-p",
            &config.port.to_string(),
            // `--` ends option parsing: user/host come from user-authored
            // connection config, and without it a value like
            // `-oProxyCommand=...` would be parsed by ssh as an option.
            "--",
            &format!("{}@{}", config.user, config.host),
        ]);
        command
    }

    pub async fn test(config: &SshTunnelConfig) -> Result<(), DbError> {
        let mut cmd = Self::build_test_command(config);
        let output = Self::run_test_command(&mut cmd, SSH_TEST_TIMEOUT).await?;

        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(DbError::ConnectionFailed(format!("SSH tunnel test failed: {stderr}")))
        }
    }

    async fn run_test_command(command: &mut Command, timeout: Duration) -> Result<std::process::Output, DbError> {
        command.kill_on_drop(true);
        tokio::time::timeout(timeout, command.output())
            .await
            .map_err(|_| {
                DbError::ConnectionTimeout(format!("SSH tunnel test timed out after {}ms", timeout.as_millis()))
            })?
            .map_err(|error| DbError::ConnectionFailed(format!("failed to run ssh: {error}")))
    }

    fn build_test_command(config: &SshTunnelConfig) -> Command {
        let ssh_target = format!("{}@{}", config.user, config.host);
        let mut cmd = if let Some(password) = config.password.as_deref() {
            let mut command = Command::new("sshpass");
            command.args(["-e", "ssh"]).env("SSHPASS", password);
            command
        } else {
            Command::new("ssh")
        };
        cmd.args(["-o", "ConnectTimeout=10"]);
        if config.password.is_none() {
            cmd.args(["-o", "BatchMode=yes"]);
        }
        if !config.private_key_path.is_empty() {
            cmd.args(["-i", &config.private_key_path]);
        }
        cmd.args(["-p", &config.port.to_string(), "--", &ssh_target, "echo", "ok"]);
        cmd
    }

    async fn wait_until_ready(local_port: u16, mut child: Child) -> Result<SshTunnelHandle, DbError> {
        let deadline = tokio::time::Instant::now() + TUNNEL_READY_TIMEOUT;

        loop {
            if let Some(status) = child
                .try_wait()
                .map_err(|error| DbError::ConnectionFailed(format!("failed to inspect SSH process: {error}")))?
            {
                return Err(DbError::ConnectionFailed(format!(
                    "SSH tunnel exited before becoming ready with status {status}"
                )));
            }

            if TcpStream::connect(("127.0.0.1", local_port)).await.is_ok() {
                return Ok(SshTunnelHandle { local_port, child });
            }

            if tokio::time::Instant::now() >= deadline {
                return Err(DbError::ConnectionTimeout(format!(
                    "SSH tunnel did not open local port {local_port} within {}ms",
                    TUNNEL_READY_TIMEOUT.as_millis()
                )));
            }

            tokio::time::sleep(TUNNEL_READY_RETRY).await;
        }
    }
}

fn find_available_port() -> Result<u16, DbError> {
    TcpListener::bind("127.0.0.1:0")
        .map_err(|e| DbError::ConnectionFailed(format!("failed to find available port: {e}")))
        .and_then(|listener| {
            listener
                .local_addr()
                .map(|addr| addr.port())
                .map_err(|e| DbError::ConnectionFailed(format!("failed to read local addr: {e}")))
        })
}

#[cfg(test)]
#[path = "tests/tunnel_tests.rs"]
mod tests;
