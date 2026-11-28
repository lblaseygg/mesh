//! Talk to a Codex CLI already installed on this machine.
//!
//! Mesh does not read or store provider credentials. `codex app-server` uses
//! whatever login the CLI already has. This example is not run in CI.
//!
//! Record the version before treating a live capture as the fixture:
//!
//! ```text
//! codex --version
//! ```
//!
//! Paste that line into the version matrix in
//! `docs/adr/0003-codex-app-server-adapter.md`. A real tape replaces
//! `tapes/codex/stdio-session.jsonl`, which is synthetic.
//!
//! ```text
//! cargo run -p mesh-provider --example codex_live
//! cargo run -p mesh-provider --example codex_live -- --codex /opt/homebrew/bin/codex --prompt "Say hello"
//! cargo run -p mesh-provider --example codex_live -- --approve
//! ```
//!
//! `--approve` answers a command or file approval with Codex `accept`.
//! Without it, the example sends `decline`. An ignored test covers the same
//! handshake when built with `--features codex-live`.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::process::ExitCode;
use std::time::Duration;

use mesh_provider::ApprovalDecision;
use mesh_provider::CodexClient;
use mesh_provider::Provider;
use mesh_provider::ProviderError;
use mesh_provider::ProviderEvent;

struct Options {
    program: OsString,
    cwd: PathBuf,
    prompt: String,
    approve: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("codex_live: {error}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn run() -> Result<(), String> {
    let options = Options::from_args(env::args_os().skip(1))?;
    let version = codex_version(&options.program);
    println!("codex --version: {version}");
    println!(
        "Record that line in docs/adr/0003-codex-app-server-adapter.md. \
         The committed tape under tapes/codex/ is synthetic until you replace it."
    );

    let mut client = CodexClient::spawn(&options.program)
        .await
        .map_err(|error| format!("failed to spawn codex app-server: {error}"))?;
    let report = client
        .initialize()
        .await
        .map_err(|error| format!("initialize failed: {error}"))?;
    println!(
        "initialized user_agent={} platform={} {}",
        report.user_agent, report.platform_family, report.platform_os
    );

    let cwd = options.cwd.display().to_string();
    let thread_id = client.start_thread(Some(&cwd)).await.map_err(show_error)?;
    println!("thread {thread_id}");
    let turn_id = client
        .start_turn(&thread_id, &options.prompt)
        .await
        .map_err(show_error)?;
    println!("turn {turn_id}");

    let decision = if options.approve {
        ApprovalDecision::Approve
    } else {
        ApprovalDecision::Deny
    };
    for _ in 0..40 {
        let event = tokio::time::timeout(Duration::from_secs(45), client.next_event())
            .await
            .map_err(|_| "timed out waiting for a Codex event".to_owned())?
            .map_err(show_error)?;
        let Some(event) = event else {
            println!("codex closed the stream");
            return Ok(());
        };
        println!("{event:?}");
        if let ProviderEvent::ApprovalRequested { request_id, .. } = &event {
            client
                .resolve_approval(request_id, decision)
                .await
                .map_err(show_error)?;
            println!("resolved approval {request_id} as {decision:?}");
        }
        if matches!(event, ProviderEvent::TurnFinished { .. }) {
            return Ok(());
        }
    }

    println!("interrupting after 40 events");
    client
        .interrupt(&thread_id, &turn_id)
        .await
        .map_err(show_error)?;
    Ok(())
}

fn show_error(error: ProviderError) -> String {
    error.to_string()
}

fn codex_version(program: &OsString) -> String {
    let output = Command::new(program).arg("--version").output();
    let Ok(output) = output else {
        return "(could not run codex --version)".to_owned();
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        "(codex --version printed nothing)".to_owned()
    } else {
        line.to_owned()
    }
}

impl Options {
    fn from_args(mut args: impl Iterator<Item = OsString>) -> Result<Self, String> {
        let mut program = OsString::from("codex");
        let mut prompt = "Reply with the single word hello.".to_owned();
        let mut cwd = env::current_dir().map_err(|error| error.to_string())?;
        let mut approve = false;
        while let Some(arg) = args.next() {
            let Some(flag) = arg.to_str() else {
                return Err("arguments must be valid Unicode".to_owned());
            };
            match flag {
                "--approve" => approve = true,
                "--codex" => {
                    program = args
                        .next()
                        .ok_or_else(|| "--codex needs a path".to_owned())?;
                }
                "--cwd" => {
                    let value = args.next().ok_or_else(|| "--cwd needs a path".to_owned())?;
                    cwd = PathBuf::from(value);
                }
                "--prompt" => {
                    let value = args
                        .next()
                        .ok_or_else(|| "--prompt needs text".to_owned())?;
                    prompt = value
                        .to_str()
                        .ok_or_else(|| "--prompt must be valid Unicode".to_owned())?
                        .to_owned();
                }
                "--help" | "-h" => {
                    return Err(
                        "usage: codex_live [--codex PATH] [--cwd PATH] [--prompt TEXT] [--approve]"
                            .to_owned(),
                    );
                }
                other => return Err(format!("unknown argument {other}")),
            }
        }
        Ok(Self {
            program,
            cwd,
            prompt,
            approve,
        })
    }
}
