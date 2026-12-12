//! The t3 server bundled in the .deb (`/usr/lib/eggspire-code`). The app starts it on a free
//! loopback port, pairs with the one-time URL it prints and stops it when the app exits.

use anyhow::{Context, Result, anyhow};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use t3_client::{SavedConnection, pair_with_server};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

pub struct LocalServer {
    node: PathBuf,
    entry: PathBuf,
    data_dir: PathBuf,
}

impl LocalServer {
    /// `EGGSPIRE_SERVER_ROOT` overrides the install location (used for testing a build).
    pub fn find() -> Option<Self> {
        let root = std::env::var_os("EGGSPIRE_SERVER_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/lib/eggspire-code"));
        let node = root.join("node/bin/node");
        let entry = root.join("server/dist/bin.mjs");
        if !node.is_file() || !entry.is_file() {
            return None;
        }
        let data_dir = dirs::data_dir()?.join("eggspire-code/server");
        Some(Self { node, entry, data_dir })
    }

    /// True for a saved connection that points at a server this app started earlier.
    pub fn is_local_url(url: &str) -> bool {
        url.starts_with("http://127.0.0.1:")
    }

    pub async fn start(&self) -> Result<(Child, SavedConnection)> {
        std::fs::create_dir_all(&self.data_dir).context("create server data dir")?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let mut cmd = Command::new(&self.node);
        cmd.arg(&self.entry)
            .args(["serve", "--no-browser", "--host", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .arg("--base-dir")
            .arg(&self.data_dir)
            .arg(dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(target_os = "linux")]
        // SAFETY: only calls prctl, which is async-signal-safe. The server must not outlive the app.
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
        let mut child = cmd.spawn().context("start bundled server")?;
        let mut lines = BufReader::new(child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?).lines();

        let pairing = tokio::time::timeout(Duration::from_secs(90), async {
            while let Some(line) = lines.next_line().await? {
                if let Some(url) = line.trim().strip_prefix("Pairing URL:") {
                    return Ok(url.trim().to_string());
                }
            }
            Err(anyhow!("server exited before it was ready"))
        })
        .await
        .map_err(|_| anyhow!("server did not become ready in time"))??;

        // Keep reading so the server never blocks on a full stdout pipe.
        tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });

        let conn = pair_with_server(&format!("http://127.0.0.1:{port}"), &pairing, "Eggspire Code").await?;
        Ok((child, conn))
    }
}
