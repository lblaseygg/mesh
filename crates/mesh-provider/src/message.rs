//! Codex app-server frames this spike sends and reads.
//!
//! The wire format is JSON-RPC 2.0 with the `"jsonrpc"` member omitted, which
//! is what `codex app-server` documents for stdio. A present `"jsonrpc":"2.0"`
//! is accepted so a capture that includes it still parses.

use serde_json::json;
use serde_json::Value;

use crate::error::ProviderError;
use crate::event::ApprovalDecision;
use crate::event::ApprovalKind;
use crate::event::InitializeReport;
use crate::event::ProviderEvent;
use crate::event::RpcId;
use crate::event::TurnOutcome;
use crate::event::CLIENT_NAME;
use crate::event::CLIENT_TITLE;

const JSONRPC_VERSION: &str = "2.0";

/// A decoded frame, before it is normalized for the engine.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Incoming {
    Response {
        id: RpcId,
        result: Value,
    },
    Error {
        id: RpcId,
        code: i64,
        message: String,
    },
    Notification {
        method: String,
        params: Value,
    },
    ServerRequest {
        id: RpcId,
        method: String,
        params: Value,
    },
}

pub(crate) fn initialize_request(id: i64) -> Value {
    json!({
        "method": "initialize",
        "id": id,
        "params": {
            "clientInfo": {
                "name": CLIENT_NAME,
                "title": CLIENT_TITLE,
                "version": env!("CARGO_PKG_VERSION"),
            }
        }
    })
}

pub(crate) fn initialized_notification() -> Value {
    json!({ "method": "initialized" })
}

pub(crate) fn thread_start_request(id: i64, cwd: Option<&str>) -> Value {
    let mut params = serde_json::Map::new();
    if let Some(cwd) = cwd {
        params.insert("cwd".to_owned(), Value::String(cwd.to_owned()));
    }
    params.insert(
        "approvalPolicy".to_owned(),
        Value::String("on-request".to_owned()),
    );
    params.insert(
        "sandbox".to_owned(),
        Value::String("workspace-write".to_owned()),
    );
    json!({
        "method": "thread/start",
        "id": id,
        "params": Value::Object(params),
    })
}

pub(crate) fn turn_start_request(id: i64, thread_id: &str, text: &str) -> Value {
    json!({
        "method": "turn/start",
        "id": id,
        "params": {
            "threadId": thread_id,
            "input": [{ "type": "text", "text": text }],
        }
    })
}

pub(crate) fn interrupt_request(id: i64, thread_id: &str, turn_id: &str) -> Value {
    json!({
        "method": "turn/interrupt",
        "id": id,
        "params": {
            "threadId": thread_id,
            "turnId": turn_id,
        }
    })
}

pub(crate) fn approval_response(id: &RpcId, decision: ApprovalDecision) -> Value {
    json!({
        "id": rpc_id_value(id),
        "result": { "decision": decision.wire_value() }
    })
}

pub(crate) fn parse_incoming(value: Value) -> Result<Incoming, ProviderError> {
    let mut object = match value {
        Value::Object(object) => object,
        _ => {
            return Err(ProviderError::Unexpected {
                detail: "frame is not a JSON object".to_owned(),
            });
        }
    };
    if let Some(version) = object.remove("jsonrpc") {
        let version = version.as_str().unwrap_or_default();
        if version != JSONRPC_VERSION {
            return Err(ProviderError::Unexpected {
                detail: format!("jsonrpc version {version} is not {JSONRPC_VERSION}"),
            });
        }
    }

    let id = object.get("id").map(rpc_id_from_value).transpose()?;
    let method = object
        .get("method")
        .map(|value| expect_string(value, "method"))
        .transpose()?;
    let has_result = object.contains_key("result");
    let error = object.get("error").cloned();

    if let Some(error) = error {
        let id = id.ok_or_else(|| ProviderError::Unexpected {
            detail: "rpc error has no id".to_owned(),
        })?;
        let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("provider error")
            .to_owned();
        return Ok(Incoming::Error { id, code, message });
    }
    if has_result {
        let id = id.ok_or_else(|| ProviderError::Unexpected {
            detail: "rpc result has no id".to_owned(),
        })?;
        let result = object.remove("result").unwrap_or(Value::Null);
        return Ok(Incoming::Response { id, result });
    }
    if let Some(method) = method {
        let params = object.remove("params").unwrap_or_else(|| json!({}));
        return Ok(match id {
            Some(id) => Incoming::ServerRequest { id, method, params },
            None => Incoming::Notification { method, params },
        });
    }
    Err(ProviderError::Unexpected {
        detail: "frame has no method, result, or error".to_owned(),
    })
}

pub(crate) fn initialize_report(result: &Value) -> Result<InitializeReport, ProviderError> {
    Ok(InitializeReport {
        user_agent: required_string(result, "initialize", "userAgent")?,
        platform_family: required_string(result, "initialize", "platformFamily")?,
        platform_os: required_string(result, "initialize", "platformOs")?,
    })
}

pub(crate) fn thread_id_from_result(result: &Value) -> Result<String, ProviderError> {
    nested_string(result, "thread/start", &["thread", "id"])
}

pub(crate) fn turn_id_from_result(result: &Value) -> Result<String, ProviderError> {
    nested_string(result, "turn/start", &["turn", "id"])
}

/// Map a server-originated frame onto an engine event.
///
/// Responses stay with the request that is waiting on them, so this returns
/// `Ok(None)` for those. Unknown notifications become
/// [`ProviderEvent::UnknownNotification`] instead of failing the read.
pub(crate) fn incoming_event(incoming: Incoming) -> Result<Option<ProviderEvent>, ProviderError> {
    match incoming {
        Incoming::Response { .. } | Incoming::Error { .. } => Ok(None),
        Incoming::Notification { method, params } => Ok(Some(notification_event(method, params)?)),
        Incoming::ServerRequest { id, method, params } => {
            Ok(Some(server_request_event(id, method, params)?))
        }
    }
}

fn notification_event(method: String, params: Value) -> Result<ProviderEvent, ProviderError> {
    match method.as_str() {
        "thread/started" => Ok(ProviderEvent::ThreadStarted {
            thread_id: nested_string(&params, &method, &["thread", "id"])?,
        }),
        "turn/started" => Ok(ProviderEvent::TurnStarted {
            thread_id: required_string(&params, &method, "threadId")?,
            turn_id: nested_string(&params, &method, &["turn", "id"])?,
        }),
        "item/started" => item_event(&method, &params, true),
        "item/completed" => item_event(&method, &params, false),
        "item/agentMessage/delta" => Ok(ProviderEvent::AgentTextDelta {
            thread_id: required_string(&params, &method, "threadId")?,
            turn_id: required_string(&params, &method, "turnId")?,
            item_id: required_string(&params, &method, "itemId")?,
            delta: required_string(&params, &method, "delta")?,
        }),
        "serverRequest/resolved" => Ok(ProviderEvent::ServerRequestResolved {
            thread_id: required_string(&params, &method, "threadId")?,
            request_id: rpc_id_from_value(required_value(&params, &method, "requestId")?)?,
        }),
        "turn/completed" => Ok(ProviderEvent::TurnFinished {
            thread_id: required_string(&params, &method, "threadId")?,
            turn_id: nested_string(&params, &method, &["turn", "id"])?,
            status: turn_outcome(&nested_string(&params, &method, &["turn", "status"])?)?,
        }),
        _ => Ok(ProviderEvent::UnknownNotification { method }),
    }
}

fn item_event(method: &str, params: &Value, started: bool) -> Result<ProviderEvent, ProviderError> {
    let thread_id = required_string(params, method, "threadId")?;
    let turn_id = required_string(params, method, "turnId")?;
    let item = required_value(params, method, "item")?;
    let item_id = required_string(item, method, "id")?;
    let item_type = required_string(item, method, "type")?;
    if started {
        Ok(ProviderEvent::ItemStarted {
            thread_id,
            turn_id,
            item_id,
            item_type,
        })
    } else {
        let status = item
            .get("status")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        Ok(ProviderEvent::ItemCompleted {
            thread_id,
            turn_id,
            item_id,
            item_type,
            status,
        })
    }
}

fn server_request_event(
    id: RpcId,
    method: String,
    params: Value,
) -> Result<ProviderEvent, ProviderError> {
    let kind = match method.as_str() {
        "item/commandExecution/requestApproval" => ApprovalKind::Command,
        "item/fileChange/requestApproval" => ApprovalKind::FileChange,
        _ => return Err(ProviderError::Unsupported { method }),
    };
    Ok(ProviderEvent::ApprovalRequested {
        request_id: id,
        kind,
        thread_id: required_string(&params, &method, "threadId")?,
        turn_id: required_string(&params, &method, "turnId")?,
        item_id: required_string(&params, &method, "itemId")?,
        command: params
            .get("command")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        reason: params
            .get("reason")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
    })
}

fn turn_outcome(status: &str) -> Result<TurnOutcome, ProviderError> {
    match status {
        "completed" => Ok(TurnOutcome::Completed),
        "interrupted" => Ok(TurnOutcome::Interrupted),
        "failed" => Ok(TurnOutcome::Failed),
        other => Err(ProviderError::Unexpected {
            detail: format!("unsupported turn status {other}"),
        }),
    }
}

fn rpc_id_value(id: &RpcId) -> Value {
    match id {
        RpcId::Number(value) => Value::Number((*value).into()),
        RpcId::String(value) => Value::String(value.clone()),
    }
}

fn rpc_id_from_value(value: &Value) -> Result<RpcId, ProviderError> {
    if let Some(number) = value.as_i64() {
        Ok(RpcId::Number(number))
    } else if let Some(text) = value.as_str() {
        Ok(RpcId::String(text.to_owned()))
    } else {
        Err(ProviderError::Unexpected {
            detail: "rpc id is not a string or integer".to_owned(),
        })
    }
}

fn required_value<'a>(
    value: &'a Value,
    context: &str,
    field: &str,
) -> Result<&'a Value, ProviderError> {
    value.get(field).ok_or_else(|| ProviderError::MissingField {
        context: context.to_owned(),
        field: field.to_owned(),
    })
}

fn required_string(value: &Value, context: &str, field: &str) -> Result<String, ProviderError> {
    expect_string(required_value(value, context, field)?, field)
}

fn nested_string(value: &Value, context: &str, path: &[&str]) -> Result<String, ProviderError> {
    let mut current = value;
    for field in path {
        current = required_value(current, context, field)?;
    }
    let field = path.last().copied().unwrap_or("value");
    expect_string(current, field)
}

fn expect_string(value: &Value, field: &str) -> Result<String, ProviderError> {
    value
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| ProviderError::Unexpected {
            detail: format!("{field} is not a string"),
        })
}

#[cfg(test)]
mod tests {
    use super::approval_response;
    use super::incoming_event;
    use super::initialize_report;
    use super::parse_incoming;
    use crate::event::ApprovalDecision;
    use crate::event::ApprovalKind;
    use crate::event::ProviderEvent;
    use crate::event::RpcId;
    use crate::framing::FrameBuffer;
    use serde_json::json;

    #[test]
    fn approve_and_deny_use_codex_decision_names() {
        let id = RpcId::Number(100);
        assert_eq!(
            approval_response(&id, ApprovalDecision::Approve),
            json!({"id": 100, "result": {"decision": "accept"}})
        );
        assert_eq!(
            approval_response(&id, ApprovalDecision::Deny),
            json!({"id": 100, "result": {"decision": "decline"}})
        );
    }

    #[test]
    fn initialize_report_drops_codex_home() {
        let report = initialize_report(&json!({
            "userAgent": "codex/synthetic",
            "codexHome": "/Users/example/.codex",
            "platformFamily": "unix",
            "platformOs": "macos"
        }))
        .expect("report");
        let rendered = format!("{report:?}");
        assert!(!rendered.contains("codexHome"));
        assert!(!rendered.contains(".codex"));
        assert_eq!(report.user_agent, "codex/synthetic");
        assert_eq!(report.platform_family, "unix");
        assert_eq!(report.platform_os, "macos");
    }

    #[test]
    fn unknown_notification_survives_a_partial_line() {
        let mut buffer = FrameBuffer::new();
        assert!(buffer
            .push(br#"{"method":"codex/notARealNotification""#)
            .expect("partial")
            .is_empty());
        let frames = buffer
            .push(
                br#","params":{"threadId":"thr_synthetic"}}
{"jsonrpc":"2.0","method":"warning","params":{"message":"ignored"}}
"#,
            )
            .expect("complete lines");
        let first = parse_incoming(frames[0].clone()).expect("unknown");
        let second = parse_incoming(frames[1].clone()).expect("jsonrpc 2.0");
        assert_eq!(
            incoming_event(first).expect("event"),
            Some(ProviderEvent::UnknownNotification {
                method: "codex/notARealNotification".to_owned(),
            })
        );
        assert_eq!(
            incoming_event(second).expect("event"),
            Some(ProviderEvent::UnknownNotification {
                method: "warning".to_owned(),
            })
        );
    }

    #[test]
    fn file_change_approval_is_normalized() {
        let incoming = parse_incoming(json!({
            "method": "item/fileChange/requestApproval",
            "id": "apr_1",
            "params": {
                "threadId": "thr_synthetic",
                "turnId": "turn_synthetic",
                "itemId": "item_patch",
                "reason": "Write README.md",
                "startedAtMs": 1
            }
        }))
        .expect("request");
        let event = incoming_event(incoming).expect("event").expect("approval");
        assert_eq!(
            event,
            ProviderEvent::ApprovalRequested {
                request_id: RpcId::String("apr_1".to_owned()),
                kind: ApprovalKind::FileChange,
                thread_id: "thr_synthetic".to_owned(),
                turn_id: "turn_synthetic".to_owned(),
                item_id: "item_patch".to_owned(),
                command: None,
                reason: Some("Write README.md".to_owned()),
            }
        );
    }

    #[test]
    fn unsupported_server_request_is_an_error() {
        let incoming = parse_incoming(json!({
            "method": "account/chatgptAuthTokens/refresh",
            "id": 9,
            "params": {}
        }))
        .expect("request");
        let error = incoming_event(incoming).expect_err("unsupported");
        assert!(error
            .to_string()
            .contains("account/chatgptAuthTokens/refresh"));
    }

    #[test]
    fn rejects_a_different_jsonrpc_version() {
        let error = parse_incoming(json!({"jsonrpc": "1.0", "method": "initialized"}))
            .expect_err("version");
        assert!(error.to_string().contains("jsonrpc version"));
    }
}
