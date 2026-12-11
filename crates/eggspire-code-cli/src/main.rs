use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use serde_json::json;
use t3_client::{ClientStateStore, CredentialStore, T3RpcClient};
use t3_proto::{ModelSelection, ThreadDetailState, commands};

async fn load_detail(client: &T3RpcClient, thread_id: &str) -> Result<ThreadDetailState> {
    let projection = client.get_thread_projection(thread_id).await?;
    Ok(ThreadDetailState::from_projection(&projection, None))
}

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
    /// Pair with a server using the pairing URL or token that `t3 serve` prints, and save it
    Pair {
        /// Pairing URL (`http://host:3773/pair#token=...`) or a bare pairing token
        pairing: String,
        /// Server URL, needed only with a bare token
        #[arg(long)]
        server: Option<String>,
    },
    /// Register a folder on the server's machine as a project
    CreateProject {
        #[arg(long)]
        title: String,
        #[arg(long)]
        path: String,
    },
    /// Turn a built-in provider on or off (e.g. kiro)
    EnableProvider {
        #[arg(long)]
        instance_id: String,
        #[arg(long)]
        driver: Option<String>,
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        enabled: bool,
    },
    /// Start an agent in a new git worktree with a first message
    Launch {
        #[arg(long)]
        project_id: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        text: String,
        /// Provider instance id from `providers` (claudeAgent, codex, kiro, ...)
        #[arg(long, default_value = "claudeAgent")]
        provider: String,
        #[arg(long, default_value = "default")]
        model: String,
        #[arg(long, default_value = "approval-required")]
        runtime_mode: String,
        /// New branch for the worktree; omit to run in the project folder itself
        #[arg(long)]
        branch: Option<String>,
        #[arg(long, default_value = "main")]
        base_ref: String,
    },
    /// Show a thread: messages, pending approval, checkpoints and changed files
    Show {
        #[arg(long)]
        thread_id: String,
    },
    /// Send a message to a thread (queues after a running turn)
    Send {
        #[arg(long)]
        thread_id: String,
        #[arg(long)]
        text: String,
    },
    /// Answer the thread's pending approval (accept, acceptForSession, decline, cancel)
    Approve {
        #[arg(long)]
        thread_id: String,
        /// Defaults to the pending request
        #[arg(long)]
        request_id: Option<String>,
        #[arg(long, default_value = "accept")]
        decision: String,
    },
    /// Print the thread's full diff up to its latest checkpoint
    Diff {
        #[arg(long)]
        thread_id: String,
    },
    /// Undo the thread's latest turn and restore its files
    Revert {
        #[arg(long)]
        thread_id: String,
    },
    /// Commit the thread's worktree (accept its changes)
    Commit {
        #[arg(long)]
        thread_id: String,
        #[arg(long)]
        message: String,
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
        "Not paired yet. Run `eggspire-code-cli pair <pairing URL>` or pass --url and --token."
    ))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    if let Commands::Pair { pairing, server } = &cli.command {
        let label = format!("eggspire-code-cli on {}", std::env::consts::OS);
        let conn = t3_client::pair_with_server(server.as_deref().unwrap_or(""), pairing, &label).await?;
        let (id, url) = (conn.id.clone(), conn.server_url.clone());
        CredentialStore::default_location().save_connection(conn)?;
        println!("{}", serde_json::to_string_pretty(&json!({ "paired": url, "environmentId": id }))?);
        return Ok(());
    }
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
        Commands::Pair { .. } => unreachable!(),
        Commands::CreateProject { title, path } => {
            let project_id = client.create_project(&title, &path).await?;
            println!("{}", serde_json::to_string_pretty(&json!({ "projectId": project_id }))?);
        }
        Commands::EnableProvider { instance_id, driver, enabled } => {
            let driver = driver.unwrap_or_else(|| instance_id.clone());
            client.set_provider_enabled(&instance_id, &driver, enabled).await?;
            println!("{}", serde_json::to_string_pretty(&json!({ "instanceId": instance_id, "enabled": enabled }))?);
        }
        Commands::Launch { project_id, title, text, provider, model, runtime_mode, branch, base_ref } => {
            let strategy = match branch.as_deref() {
                Some(b) => commands::worktree_strategy(&base_ref, b),
                None => commands::root_strategy(),
            };
            let thread_id = client
                .launch_thread(commands::launch_thread(
                    &project_id,
                    &title,
                    &ModelSelection::new(provider, model),
                    &runtime_mode,
                    "default",
                    strategy,
                    &text,
                ))
                .await?;
            println!("{}", serde_json::to_string_pretty(&json!({ "threadId": thread_id }))?);
        }
        Commands::Show { thread_id } => {
            let detail = load_detail(&client, &thread_id).await?;
            println!("{}", serde_json::to_string_pretty(&detail)?);
        }
        Commands::Send { thread_id, text } => {
            let detail = load_detail(&client, &thread_id).await?;
            let cmd = commands::message_dispatch(&thread_id, &text, detail.active_run_id.as_deref());
            println!("{}", serde_json::to_string_pretty(&client.dispatch_command(cmd).await?)?);
        }
        Commands::Approve { thread_id, request_id, decision } => {
            let request_id = match request_id {
                Some(r) => r,
                None => load_detail(&client, &thread_id)
                    .await?
                    .pending_approval
                    .map(|a| a.request_id)
                    .ok_or_else(|| anyhow!("thread has no pending approval"))?,
            };
            let cmd = commands::runtime_request_respond(&thread_id, &request_id, &decision);
            println!("{}", serde_json::to_string_pretty(&client.dispatch_command(cmd).await?)?);
        }
        Commands::Diff { thread_id } => {
            let detail = load_detail(&client, &thread_id).await?;
            let diff = client
                .full_thread_diff_text(&thread_id, detail.latest_turn_count as u64)
                .await?;
            println!("{diff}");
        }
        Commands::Revert { thread_id } => {
            let detail = load_detail(&client, &thread_id).await?;
            let target = detail
                .revert_target()
                .ok_or_else(|| anyhow!("nothing to revert on this thread"))?;
            let cmd = commands::checkpoint_rollback(&thread_id, &target.scope_id, &target.checkpoint_id);
            println!("{}", serde_json::to_string_pretty(&client.dispatch_command(cmd).await?)?);
        }
        Commands::Commit { thread_id, message } => {
            let detail = load_detail(&client, &thread_id).await?;
            let cwd = detail
                .shell
                .worktree_path
                .ok_or_else(|| anyhow!("thread has no worktree"))?;
            let res = client.commit_worktree(&thread_id, &cwd, &message).await?;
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
