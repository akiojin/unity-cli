//! Typed failures shared by direct transport, daemon IPC and CLI presentation.
use super::editor_discovery::TargetError;
use anyhow::Error;
use serde_json::Value;

/// Stable process exit codes shared by CLI command implementations.
pub mod exit_code {
    pub const SUCCESS: i32 = 0;
    pub const GENERAL_ERROR: i32 = 1;
    pub const INVALID_ARGUMENT: i32 = 2;
    pub const UNAUTHORIZED: i32 = 3;
    pub const PRECONDITION_FAILED: i32 = 4;
    pub const OPERATION_FAILED: i32 = 6;
    pub const EDITOR_UNREACHABLE: i32 = 7;
    pub const TEST_FAILED: i32 = 8;
}

/// A Unity command failure, retaining the complete wire response for JSON output.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct UnityCommandError {
    pub response: Value,
    message: String,
}

impl UnityCommandError {
    pub fn new(response: Value) -> Self {
        let detail = response
            .as_array()
            .and_then(|items| items.iter().find(|item| item["ok"] == false))
            .unwrap_or(&response);
        if let Some((code, reason)) = eval_failure(detail) {
            let message = format!("{reason} (code: {code})");
            return Self { response, message };
        }
        // Local tools report `error` as `{code, message}`; the Bridge as text.
        let structured = detail.get("error").filter(|error| error.is_object());
        let error = detail
            .get("error")
            .and_then(Value::as_str)
            .or_else(|| structured.and_then(|error| error["message"].as_str()))
            .unwrap_or_else(|| {
                if detail
                    .get("status")
                    .and_then(Value::as_str)
                    .is_some_and(|status| status.eq_ignore_ascii_case("error"))
                {
                    "Unity command returned status=error"
                } else {
                    "Unity command failed"
                }
            });
        let code = detail
            .get("code")
            .and_then(Value::as_str)
            .or_else(|| structured.and_then(|error| error["code"].as_str()))
            .unwrap_or("UNKNOWN_ERROR");
        let message = format!("{error} (code: {code})");
        Self { response, message }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FailureKind {
    #[error("INVALID_ARGUMENT")]
    Usage,
    #[error("EDITOR_UNREACHABLE")]
    Unreachable,
    #[error("OPERATION_FAILED")]
    Operation,
}

pub struct Failure {
    pub code: String,
    pub exit: i32,
    pub message: String,
    pub data: Value,
}

/// Map a machine-readable failure code to the stable process exit contract.
pub fn code_exit(code: &str) -> i32 {
    match code {
        "INVALID_ARGUMENT" => exit_code::INVALID_ARGUMENT,
        "UNAUTHORIZED" => exit_code::UNAUTHORIZED,
        "EVAL_UNSUPPORTED" | "EVAL_REQUEST_CONFLICT" => exit_code::INVALID_ARGUMENT,
        "PRECONDITION_FAILED"
        | "TEST_RUNNER_DOMAIN_RELOAD_REQUIRED"
        | "VFX_API_UNSUPPORTED"
        | "EVAL_RELOAD_REQUIRED" => exit_code::PRECONDITION_FAILED,
        "EDITOR_UNREACHABLE" | "EDITOR_NOT_FOUND" | "DEVICE_NOT_FOUND" | "USBMUXD_UNAVAILABLE" => {
            exit_code::EDITOR_UNREACHABLE
        }
        "TEST_FAILED" => exit_code::TEST_FAILED,
        "GENERAL_ERROR" => exit_code::GENERAL_ERROR,
        _ => exit_code::OPERATION_FAILED,
    }
}

pub(crate) fn failed_tests(data: &Value) -> bool {
    data["status"] == "completed"
        && data.get("failedTests").is_some()
        && (data["success"] == false || data["failedTests"].as_u64().unwrap_or(0) > 0)
}

/// Code and reason of a failed C# evaluation (tools-editor FR-003, FR-004).
///
/// The Bridge reports the outcome in `state` while the call itself succeeds.
/// Other tools use `state` for something else, so require the whole result shape.
pub(crate) fn eval_failure(data: &Value) -> Option<(&'static str, String)> {
    const FIELDS: [&str; 5] = ["requestId", "value", "logs", "diagnostics", "exception"];
    let state = data["state"].as_str()?;
    if !FIELDS.iter().all(|field| data.get(field).is_some()) {
        return None;
    }
    let code = match state {
        "completed" | "running" => return None,
        "compile_error" => "EVAL_COMPILE_ERROR",
        "runtime_error" => "EVAL_RUNTIME_ERROR",
        "serialization_error" => "EVAL_SERIALIZATION_ERROR",
        "busy" => "EVAL_BUSY",
        "unknown" => "EVAL_RESULT_UNKNOWN",
        "reload_required" => "EVAL_RELOAD_REQUIRED",
        "unsupported" => "EVAL_UNSUPPORTED",
        "invalid_request" => "INVALID_ARGUMENT",
        "request_conflict" => "EVAL_REQUEST_CONFLICT",
        _ => "OPERATION_FAILED",
    };
    let compile_error = data["diagnostics"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["severity"] == "error"))
        .map(|item| {
            format!(
                "{} (line {}, column {}): {}",
                item["id"].as_str().unwrap_or("error"),
                item["line"],
                item["column"],
                item["message"].as_str().unwrap_or_default()
            )
        });
    let reason = compile_error
        .or_else(|| {
            data.pointer("/exception/message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("Evaluation ended with state {state}"));
    Some((code, reason))
}

pub fn check_response(data: &Value) -> anyhow::Result<()> {
    if data["success"] == false
        || data["status"] == "error"
        || failed_tests(data)
        || eval_failure(data).is_some()
        || data.get("error").is_some_and(|error| !error.is_null())
        || data
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["ok"] == false))
    {
        return Err(UnityCommandError::new(data.clone()).into());
    }
    Ok(())
}

pub fn classify(error: &Error) -> Failure {
    let (code, data) = if let Some(failure) = error.downcast_ref::<UnityCommandError>() {
        let data = failure.response.clone();
        let code = if failed_tests(&data) {
            "TEST_FAILED"
        } else if let Some((code, _)) = eval_failure(&data) {
            code
        } else {
            data["code"]
                .as_str()
                .or_else(|| data.pointer("/error/code").and_then(Value::as_str))
                .or_else(|| {
                    data.as_array()
                        .and_then(|items| items.iter().find(|item| item["ok"] == false))
                        .and_then(|item| item["code"].as_str())
                })
                .unwrap_or("OPERATION_FAILED")
        };
        (code.to_owned(), data)
    } else if let Some(target) = error.downcast_ref::<super::device::DeviceTargetError>() {
        (
            target.code.to_owned(),
            serde_json::json!({"candidates":target.candidates}),
        )
    } else if error.is::<super::usbmux::Unavailable>() {
        ("USBMUXD_UNAVAILABLE".to_owned(), Value::Null)
    } else if let Some(target) = error.downcast_ref::<TargetError>() {
        (target.code().to_owned(), target.to_json()["data"].clone())
    } else if let Some(target) =
        error.downcast_ref::<crate::core::player_discovery::PlayerTargetError>()
    {
        (target.code().to_owned(), target.to_json()["data"].clone())
    } else if matches!(
        error.downcast_ref::<FailureKind>(),
        Some(FailureKind::Unreachable | FailureKind::Usage)
    ) {
        let kind = error.downcast_ref::<FailureKind>().unwrap();
        (kind.to_string(), Value::Null)
    } else if error
        .downcast_ref::<tokio::time::error::Elapsed>()
        .is_some()
    {
        ("TIMEOUT".to_owned(), Value::Null)
    } else if let Some(kind) = error.downcast_ref::<FailureKind>() {
        (kind.to_string(), Value::Null)
    } else {
        ("GENERAL_ERROR".to_owned(), Value::Null)
    };
    let exit = if let Some(target) = error.downcast_ref::<TargetError>() {
        target.exit_code()
    } else if let Some(target) =
        error.downcast_ref::<crate::core::player_discovery::PlayerTargetError>()
    {
        target.exit_code()
    } else {
        code_exit(&code)
    };
    Failure {
        exit,
        code,
        message: format!("{error:#}"),
        data,
    }
}

pub fn batch_error(error: &Error) -> Value {
    let failure = classify(error);
    serde_json::json!({"ok":false, "code":failure.code, "error":failure.message, "details":failure.data})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structured_error_object_reports_its_own_code_and_message() {
        // Issue #600: local tools report `error` as `{code, message}`.
        let response = serde_json::json!({
            "success": false,
            "applied": true,
            "error": {"code": "compile_wait_failed", "message": "compilation state unavailable"}
        });
        let failure = classify(&check_response(&response).unwrap_err());
        assert_eq!(failure.code, "compile_wait_failed");
        assert_eq!(
            failure.message,
            "compilation state unavailable (code: compile_wait_failed)"
        );
        assert_eq!(failure.exit, exit_code::OPERATION_FAILED);
    }

    #[test]
    fn failed_batch_preserves_first_failure_message_and_all_results() {
        let response = serde_json::json!([
            {"ok": true, "result": {"message": "pong"}},
            {"ok": false, "code": "EDITOR_UNREACHABLE", "error": "Failed to connect to Unity at 127.0.0.1:9"},
            {"ok": false, "code": "UNAUTHORIZED", "error": "Missing credential"}
        ]);
        let error = check_response(&response).unwrap_err();
        assert!(format!("{error:#}").contains("Failed to connect to Unity at 127.0.0.1:9"));
        let failure = classify(&error);
        assert_eq!(failure.code, "EDITOR_UNREACHABLE");
        assert_eq!(failure.exit, exit_code::EDITOR_UNREACHABLE);
        assert_eq!(failure.data, response);
    }

    #[test]
    fn only_complete_evaluation_results_are_classified_by_state() {
        // Issue #692: other tools also return a `state`, which is not an outcome.
        for data in [
            serde_json::json!({"state": "unknown"}),
            serde_json::json!({"state": "busy", "requestId": "r1", "value": 1}),
            serde_json::json!({"state": {"isPlaying": true}}),
        ] {
            assert!(check_response(&data).is_ok(), "{data}");
        }
        let result = |state: &str| {
            serde_json::json!({"requestId": "r1", "state": state, "value": null, "logs": [],
                "diagnostics": [], "exception": null})
        };
        assert!(check_response(&result("completed")).is_ok());
        let failure = classify(&check_response(&result("added_later")).unwrap_err());
        assert_eq!(failure.code, "OPERATION_FAILED");
        assert_eq!(failure.exit, exit_code::OPERATION_FAILED);
        assert_eq!(failure.data, result("added_later"));
    }
}
