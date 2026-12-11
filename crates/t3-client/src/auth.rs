use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use t3_proto::{AccessTokenResult, EnvironmentDescriptor, WebSocketTicketResult};
use url::Url;

const KEYRING_SERVICE: &str = "eggspire-code";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedConnection {
    pub id: String,
    pub label: String,
    pub server_url: String,
    pub bearer_token: String,
    #[serde(default)]
    pub environment_id: Option<String>,
    #[serde(default)]
    pub is_tailscale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CredentialsFile {
    pub active_id: Option<String>,
    pub connections: Vec<SavedConnection>,
}

/// Persistent credential store backed by OS keyring with automatic fallback
/// to `~/.config/eggspire-code/credentials.json` (useful on headless Linux / CI).
pub struct CredentialStore {
    config_path: PathBuf,
}

impl CredentialStore {
    pub fn default_location() -> Self {
        let base = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("eggspire-code");
        Self {
            config_path: base.join("credentials.json"),
        }
    }

    pub fn with_path(config_path: PathBuf) -> Self {
        Self { config_path }
    }

    pub fn load_all(&self) -> Result<Vec<SavedConnection>> {
        if !self.config_path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.config_path)?;
        let mut parsed: CredentialsFile = serde_json::from_str(&raw)?;
        for conn in &mut parsed.connections {
            if conn.bearer_token.is_empty() {
                if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &conn.id) {
                    if let Ok(secret) = entry.get_password() {
                        conn.bearer_token = secret;
                    }
                }
            }
        }
        Ok(parsed.connections)
    }

    pub fn load_active(&self) -> Result<Option<SavedConnection>> {
        if !self.config_path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&self.config_path)?;
        let parsed: CredentialsFile = serde_json::from_str(&raw)?;
        let active_id = parsed.active_id;
        let all = self.load_all()?;
        if let Some(id) = active_id {
            if let Some(found) = all.iter().find(|c| c.id == id) {
                return Ok(Some(found.clone()));
            }
        }
        Ok(all.into_iter().next())
    }

    pub fn save_connection(&self, conn: SavedConnection) -> Result<()> {
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = if self.config_path.exists() {
            let raw = fs::read_to_string(&self.config_path)?;
            serde_json::from_str::<CredentialsFile>(&raw).unwrap_or_default()
        } else {
            CredentialsFile::default()
        };

        // Best-effort OS keyring storage; verify readback via a fresh Entry before omitting from 0600 file.
        let stored_in_keyring = keyring::Entry::new(KEYRING_SERVICE, &conn.id)
            .and_then(|entry| entry.set_password(&conn.bearer_token))
            .and_then(|()| keyring::Entry::new(KEYRING_SERVICE, &conn.id))
            .and_then(|fresh| fresh.get_password())
            .map(|readback| readback == conn.bearer_token)
            .unwrap_or(false);

        let mut persisted = conn.clone();
        if stored_in_keyring {
            persisted.bearer_token.clear();
        }

        file.connections.retain(|c| c.id != conn.id);
        file.connections.push(persisted);
        file.active_id = Some(conn.id);

        let serialized = serde_json::to_string_pretty(&file)?;
        fs::write(&self.config_path, serialized)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.config_path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

pub fn normalize_http_base(server_url: &str) -> Result<Url> {
    let trimmed = server_url.trim().trim_end_matches('/');
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("ws://") {
        trimmed.replacen("ws://", "http://", 1)
    } else if trimmed.starts_with("wss://") {
        trimmed.replacen("wss://", "https://", 1)
    } else {
        format!("http://{trimmed}")
    };
    Url::parse(&with_scheme).context("invalid server URL")
}

/// Fetch `GET /.well-known/t3/environment` to check server version & protocol compatibility.
pub async fn fetch_environment_descriptor(
    http: &reqwest::Client,
    server_url: &str,
) -> Result<EnvironmentDescriptor> {
    let base = normalize_http_base(server_url)?;
    let url = base.join("/.well-known/t3/environment")?;
    let resp = http
        .get(url)
        .send()
        .await
        .context("failed to reach T3 server")?;
    if !resp.status().is_success() {
        return Err(anyhow!(
            "environment descriptor failed with HTTP {}",
            resp.status()
        ));
    }
    resp.json::<EnvironmentDescriptor>()
        .await
        .context("invalid environment descriptor JSON")
}

/// What the user pasted to pair: a pairing URL (`http://host:3773/pair#token=...`) or a bare token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingInput {
    /// Server origin, when the input was a URL.
    pub server_url: Option<String>,
    pub token: String,
}

/// Parse the pairing URL or token that `t3 serve` / `t3 pair` prints.
pub fn parse_pairing_input(input: &str) -> Result<PairingInput> {
    let input = input.trim();
    if input.is_empty() {
        return Err(anyhow!("pairing token is empty"));
    }
    if input.contains("://") {
        let url = Url::parse(input).context("invalid pairing URL")?;
        let from_fragment = url.fragment().and_then(|f| {
            f.split('&')
                .find_map(|kv| kv.strip_prefix("token=").map(str::to_string))
        });
        let from_query = url
            .query_pairs()
            .find(|(k, _)| k == "token")
            .map(|(_, v)| v.into_owned());
        let token = from_fragment
            .or(from_query)
            .ok_or_else(|| anyhow!("pairing URL has no token"))?;
        let origin = url.origin().ascii_serialization();
        return Ok(PairingInput { server_url: Some(origin), token });
    }
    Ok(PairingInput { server_url: None, token: input.to_string() })
}

/// Exchange a one-time pairing credential (from `t3 serve`, `t3 pair` or a pairing URL)
/// for a bearer access token. The endpoint takes a form-encoded OAuth token exchange.
pub async fn exchange_pairing_credential(
    http: &reqwest::Client,
    server_url: &str,
    credential: &str,
    client_label: &str,
) -> Result<AccessTokenResult> {
    let base = normalize_http_base(server_url)?;
    let url = base.join("/oauth/token")?;
    let form = [
        ("grant_type", "urn:ietf:params:oauth:grant-type:token-exchange"),
        ("subject_token", credential),
        (
            "subject_token_type",
            "urn:t3:params:oauth:token-type:environment-bootstrap",
        ),
        (
            "requested_token_type",
            "urn:ietf:params:oauth:token-type:access_token",
        ),
        ("client_label", client_label),
        ("client_device_type", "desktop"),
        ("client_os", std::env::consts::OS),
    ];
    let resp = http
        .post(url)
        .form(&form)
        .send()
        .await
        .context("pairing token exchange failed")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("pairing exchange failed ({status}): {text}"));
    }
    resp.json::<AccessTokenResult>()
        .await
        .context("invalid token response JSON")
}

/// Pair with a server and return a connection ready to save.
/// `server_url` may be empty when `pairing` is a full pairing URL.
pub async fn pair_with_server(server_url: &str, pairing: &str, client_label: &str) -> Result<SavedConnection> {
    let parsed = parse_pairing_input(pairing)?;
    let server = match (&parsed.server_url, server_url.trim()) {
        (_, s) if !s.is_empty() => normalize_http_base(s)?.origin().ascii_serialization(),
        (Some(s), _) => s.clone(),
        (None, _) => return Err(anyhow!("server address is missing")),
    };
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    let desc = fetch_environment_descriptor(&http, &server).await?;
    let token = exchange_pairing_credential(&http, &server, &parsed.token, client_label).await?;
    let host = Url::parse(&server).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    Ok(SavedConnection {
        id: desc.environment_id.clone(),
        label: if desc.label.trim().is_empty() { host.clone() } else { desc.label.clone() },
        server_url: server,
        bearer_token: token.access_token,
        environment_id: Some(desc.environment_id),
        is_tailscale: host.ends_with(".ts.net") || host.starts_with("100."),
    })
}

/// Mint a short-lived WebSocket RPC ticket using a bearer access token.
/// Long-lived bearer tokens are NEVER placed in the WebSocket URL.
pub async fn mint_websocket_ticket(
    http: &reqwest::Client,
    server_url: &str,
    bearer_token: &str,
) -> Result<WebSocketTicketResult> {
    let base = normalize_http_base(server_url)?;
    let url = base.join("/api/auth/websocket-ticket/rpc")?;
    let resp = http
        .post(url)
        .bearer_auth(bearer_token)
        .send()
        .await
        .context("failed to request websocket ticket")?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("websocket ticket rejected ({status}): {text}"));
    }
    resp.json::<WebSocketTicketResult>()
        .await
        .context("invalid websocket ticket JSON")
}

/// Construct `/ws?wsTicket=<ticket>&orchestrationProtocol=2` from HTTP base URL.
pub fn build_websocket_url(server_url: &str, ws_ticket: &str) -> Result<String> {
    let mut url = normalize_http_base(server_url)?;
    let ws_scheme = match url.scheme() {
        "https" => "wss",
        _ => "ws",
    };
    url.set_scheme(ws_scheme)
        .map_err(|_| anyhow!("failed to set ws scheme"))?;
    url.set_path("/ws");
    url.query_pairs_mut()
        .clear()
        .append_pair("wsTicket", ws_ticket)
        .append_pair("orchestrationProtocol", "2");
    Ok(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pairing_url_and_bare_token() {
        let p = parse_pairing_input("http://127.0.0.1:17777/pair#token=ABC123").unwrap();
        assert_eq!(p.server_url.as_deref(), Some("http://127.0.0.1:17777"));
        assert_eq!(p.token, "ABC123");
        let p = parse_pairing_input("  XYZ  ").unwrap();
        assert_eq!(p.server_url, None);
        assert_eq!(p.token, "XYZ");
        assert!(parse_pairing_input("https://box.ts.net/pair").is_err());
    }

    #[test]
    fn builds_ws_url_with_ticket_and_protocol_v2() {
        let ws = build_websocket_url("http://127.0.0.1:3773", "tok_123").unwrap();
        assert_eq!(
            ws,
            "ws://127.0.0.1:3773/ws?wsTicket=tok_123&orchestrationProtocol=2"
        );

        let wss = build_websocket_url("https://box.tailnet.ts.net", "tok_456").unwrap();
        assert_eq!(
            wss,
            "wss://box.tailnet.ts.net/ws?wsTicket=tok_456&orchestrationProtocol=2"
        );
    }
}
