use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use serde_json::json;
use t3_client::{ClientStateStore, CredentialStore, T3RpcClient};
use t3_proto::ModelSelection;

#[derive(Parser, Debug)]
#[command(name = "eggspire-code-cli", about = "CLI client for Eggspire Code / T3 Code server")]
struct Cli {
    /// Server HTTP URL (e.g. http://127.0.0.1:3773). Falls back to EGGSPIRE_SERVER_URL.
    #[arg(long)]
    url: Option<String>,

    /// Bearer access token. Falls back to EGGSPIRE_TOKEN.
    #[arg(long)]
    token: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Probe server health, version, and orchestration protocol
    Probe,
    /// Fetch server configuration and installed built-in/ACP providers
    Providers,
    /// List projects and threads from orchestration shell snapshot
    List,
    /// Create a new thread in a project
    CreateThread {
        #[arg(long)]
        project_id: String,
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "claudeAgent")]
        provider: String,
        #[arg(long, default_value = "claude-sonnet-4-5")]
        model: String,
        #[arg(long, default_value = "approval-required")]
        runtime_mode: String,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        worktree_path: Option<String>,
    },
    /// Send a user prompt message to an existing thread
    Send {
        #[arg(long)]
        thread_id: String,
        #[arg(long)]
        text: String,
        #[arg(long, default_value = "immediate")]
        dispatch_mode: String,
    },
    /// Respond to a pending approval request (accept, acceptForSession, decline)
    Approve {
        #[arg(long)]
        thread_id: String,
        #[arg(long)]
        request_id: String,
        #[arg(long, default_value = "accept")]
        decision: String,
    },
    /// Fetch full thread diff
    Diff {
        #[arg(long)]
        thread_id: String,
    },
    /// Rollback a thread to a specific checkpoint
    Revert {
        #[arg(long)]
        thread_id: String,
        #[arg(long)]
        scope_id: String,
        #[arg(long)]
        checkpoint_id: String,
    },
    /// Fetch usage summary across providers
    Usage,
    /// Inspect database storage & cleanup report
    Storage,
    /// Open a terminal session on a thread, run a command, and close it
    Terminal {
        #[arg(long)]
        thread_id: String,
        #[arg(long)]
        cwd: String,
        #[arg(long)]
        cmd: Option<String>,
    },
}

fn resolve_connection(cli: &Cli) -> Result<(String, String)> {
    let url = cli
        .url
        .clone()
        .or_else(|| std::env::var("EGGSPIRE_SERVER_URL").ok());
    let token = cli
        .token
        .clone()
        .or_else(|| std::env::var("EGGSPIRE_TOKEN").ok());

    if let (Some(url), Some(token)) = (url.clone(), token.clone()) {
        return Ok((url, token));
    }
    let store = CredentialStore::default_location();
    if let Some(saved) = store.load_active()? {
        let final_url = url.unwrap_or(saved.server_url);
        let final_token = token.unwrap_or(saved.bearer_token);
        if !final_token.is_empty() {
            return Ok((final_url, final_token));
        }
    }
    Err(anyhow!(
        "Missing server URL or bearer token. Pass --url and --token or set EGGSPIRE_SERVER_URL / EGGSPIRE_TOKEN."
    ))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    let (url, token) = resolve_connection(&cli)?;
    let client = T3RpcClient::connect(&url, &token)
        .await
        .with_context(|| format!("failed to connect to {url}"))?;

    match cli.command {
        Commands::Probe => {
            let desc = client.descriptor().await;
            let probe = client.probe().await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "descriptor": desc,
                    "probe": probe,
                }))?
            );
        }
        Commands::Providers => {
            let cfg = client.get_config().await?;
            println!("{}", serde_json::to_string_pretty(&cfg)?);
        }
        Commands::List => {
            let mut stream = client.subscribe_shell().await?;
            let store = ClientStateStore::new();
            if let Some(first) = stream.next().await {
                let frame = first.map_err(|e| anyhow!(e))?;
                store.apply_shell_frame(&frame);
            }
            stream.interrupt();
            let snapshot = store.shell_snapshot();
            println!("{}", serde_json::to_string_pretty(&snapshot)?);
        }
        Commands::CreateThread {
            project_id,
            title,
            provider,
            model,
            runtime_mode,
            branch,
            worktree_path,
        } => {
            let selection = ModelSelection {
                provider,
                model,
                provider_instance_id: None,
            };
            let thread_id = client
                .create_thread_with_worktree(
                    &project_id,
                    &title,
                    &selection,
                    &runtime_mode,
                    branch.as_deref(),
                    worktree_path.as_deref(),
                )
                .await?;
            println!("{}", serde_json::to_string_pretty(&json!({ "threadId": thread_id }))?);
        }
        Commands::Send {
            thread_id,
            text,
            dispatch_mode,
        } => {
            let msg_id = t3_proto::commands::new_id();
            let cmd = t3_proto::commands::message_dispatch(
                &thread_id,
                &msg_id,
                &text,
                Vec::new(),
                &dispatch_mode,
            );
            let res = client.dispatch_command(cmd).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Approve {
            thread_id,
            request_id,
            decision,
        } => {
            let cmd = t3_proto::commands::runtime_request_respond(&thread_id, &request_id, &decision);
            let res = client.dispatch_command(cmd).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Diff { thread_id } => {
            let res = client.get_full_thread_diff(&thread_id, 0).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Revert {
            thread_id,
            scope_id,
            checkpoint_id,
        } => {
            let cmd = t3_proto::commands::checkpoint_rollback(&thread_id, &scope_id, &checkpoint_id);
            let res = client.dispatch_command(cmd).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Usage => {
            let res = client.get_usage_summary("2026-01-01", "2026-12-31", "UTC").await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Storage => {
            let db = client.get_database_storage().await?;
            let cleanup = client.get_storage_cleanup_report().await?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "database": db,
                    "cleanup": cleanup,
                }))?
            );
        }
        Commands::Terminal {
            thread_id,
            cwd,
            cmd,
        } => {
            let opened = client.terminal_open(&thread_id, "default", &cwd, 100, 30).await?;
            let term_id = opened
                .get("terminalId")
                .and_then(|v| v.as_str())
                .unwrap_or("default")
                .to_string();
            if let Some(command_line) = cmd {
                let _ = client
                    .terminal_write(&thread_id, &term_id, &format!("{command_line}\n"))
                    .await?;
            }
            let _ = client.terminal_close(&thread_id, &term_id).await;
            println!("{}", serde_json::to_string_pretty(&opened)?);
        }
    }

    Ok(())
}
