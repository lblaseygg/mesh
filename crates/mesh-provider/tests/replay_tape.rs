//! Replay the synthetic Codex tape. No `codex` binary, no network, no credentials.

use mesh_provider::ApprovalDecision;
use mesh_provider::ApprovalKind;
use mesh_provider::CodexClient;
use mesh_provider::Provider;
use mesh_provider::ProviderEvent;
use mesh_provider::RpcId;
use mesh_provider::TapeTransport;
use mesh_provider::TurnOutcome;

const PROMPT: &str = "Say hello, then run pwd.";
const CWD: &str = "/Users/example/project";
const THREAD_ID: &str = "thr_synthetic";
const TURN_ID: &str = "turn_synthetic";

#[tokio::test]
async fn synthetic_tape_replays_the_normalized_sequence() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tapes/codex/stdio-session.jsonl");
    let raw = std::fs::read_to_string(&path).expect("read tape");
    assert!(
        raw.contains("SYNTHETIC"),
        "the fixture must stay marked synthetic until a real capture replaces it"
    );
    assert!(
        !raw.to_ascii_lowercase().contains("api_key") && !raw.contains("sk-"),
        "the tape must not carry provider credentials"
    );

    let tape = TapeTransport::from_jsonl(&raw).expect("parse tape");
    let mut client = CodexClient::new(tape);
    assert_eq!(client.name(), "codex");

    let report = client.initialize().await.expect("initialize");
    assert_eq!(report.user_agent, "codex/synthetic");
    assert_eq!(report.platform_os, "macos");

    let thread_id = client.start_thread(Some(CWD)).await.expect("thread");
    assert_eq!(thread_id, THREAD_ID);
    let turn_id = client.start_turn(&thread_id, PROMPT).await.expect("turn");
    assert_eq!(turn_id, TURN_ID);

    let mut events = Vec::new();
    loop {
        let event = client
            .next_event()
            .await
            .expect("event")
            .expect("tape ended before turn/completed");
        let approval_id = approval_id(&event);
        let interrupt_here = matches!(
            &event,
            ProviderEvent::UnknownNotification { method } if method == "turn/diff/updated"
        );
        let finished = matches!(event, ProviderEvent::TurnFinished { .. });
        events.push(event);
        if let Some(request_id) = approval_id {
            client
                .resolve_approval(&request_id, ApprovalDecision::Approve)
                .await
                .expect("approve");
        }
        if interrupt_here {
            client
                .interrupt(&thread_id, &turn_id)
                .await
                .expect("interrupt");
        }
        if finished {
            break;
        }
    }

    assert_eq!(events, expected_events());
    assert!(
        client.next_event().await.expect("eof").is_none(),
        "the tape has no frames after turn/completed"
    );
}

fn approval_id(event: &ProviderEvent) -> Option<RpcId> {
    match event {
        ProviderEvent::ApprovalRequested { request_id, .. } => Some(request_id.clone()),
        ProviderEvent::ThreadStarted { .. }
        | ProviderEvent::TurnStarted { .. }
        | ProviderEvent::ItemStarted { .. }
        | ProviderEvent::AgentTextDelta { .. }
        | ProviderEvent::ServerRequestResolved { .. }
        | ProviderEvent::ItemCompleted { .. }
        | ProviderEvent::TurnFinished { .. }
        | ProviderEvent::UnknownNotification { .. } => None,
    }
}

fn expected_events() -> Vec<ProviderEvent> {
    let thread_id = THREAD_ID.to_owned();
    let turn_id = TURN_ID.to_owned();
    vec![
        ProviderEvent::ThreadStarted {
            thread_id: thread_id.clone(),
        },
        ProviderEvent::TurnStarted {
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
        },
        ProviderEvent::ItemStarted {
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
            item_id: "item_hello".to_owned(),
            item_type: "agentMessage".to_owned(),
        },
        ProviderEvent::AgentTextDelta {
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
            item_id: "item_hello".to_owned(),
            delta: "Hello from the synthetic tape.".to_owned(),
        },
        ProviderEvent::ItemCompleted {
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
            item_id: "item_hello".to_owned(),
            item_type: "agentMessage".to_owned(),
            status: None,
        },
        ProviderEvent::ItemStarted {
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
            item_id: "item_pwd".to_owned(),
            item_type: "commandExecution".to_owned(),
        },
        ProviderEvent::ApprovalRequested {
            request_id: RpcId::Number(100),
            kind: ApprovalKind::Command,
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
            item_id: "item_pwd".to_owned(),
            command: Some("pwd".to_owned()),
            reason: Some("Command needs approval before it runs.".to_owned()),
        },
        ProviderEvent::ServerRequestResolved {
            thread_id: thread_id.clone(),
            request_id: RpcId::Number(100),
        },
        ProviderEvent::ItemCompleted {
            thread_id: thread_id.clone(),
            turn_id: turn_id.clone(),
            item_id: "item_pwd".to_owned(),
            item_type: "commandExecution".to_owned(),
            status: Some("completed".to_owned()),
        },
        ProviderEvent::UnknownNotification {
            method: "turn/diff/updated".to_owned(),
        },
        ProviderEvent::TurnFinished {
            thread_id,
            turn_id,
            status: TurnOutcome::Interrupted,
        },
    ]
}
