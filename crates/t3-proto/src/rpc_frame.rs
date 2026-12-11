use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Outbound Effect RPC JSON frame sent from client to server over `/ws`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "_tag")]
pub enum ClientRpcFrame {
    Request {
        id: String,
        tag: String,
        payload: Value,
        headers: Vec<(String, String)>,
    },
    Ack {
        #[serde(rename = "requestId")]
        request_id: String,
    },
    Interrupt {
        #[serde(rename = "requestId")]
        request_id: String,
    },
    Ping,
    Pong,
    Eof,
}

impl ClientRpcFrame {
    pub fn request(id: impl Into<String>, tag: impl Into<String>, payload: Value) -> Self {
        Self::Request {
            id: id.into(),
            tag: tag.into(),
            payload,
            headers: Vec::new(),
        }
    }

    pub fn ack(request_id: impl Into<String>) -> Self {
        Self::Ack {
            request_id: request_id.into(),
        }
    }

    pub fn interrupt(request_id: impl Into<String>) -> Self {
        Self::Interrupt {
            request_id: request_id.into(),
        }
    }
}

/// Inbound Effect RPC JSON frame received from server over `/ws`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "_tag")]
pub enum ServerRpcFrame {
    Exit {
        #[serde(rename = "requestId")]
        request_id: String,
        exit: RpcExit,
    },
    Chunk {
        #[serde(rename = "requestId")]
        request_id: String,
        values: Vec<Value>,
    },
    Pong,
    Ping,
    Defect {
        defect: Value,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "_tag")]
pub enum RpcExit {
    Success { value: Value },
    Failure { cause: Value },
}

impl RpcExit {
    pub fn into_result(self) -> Result<Value, String> {
        match self {
            RpcExit::Success { value } => Ok(value),
            RpcExit::Failure { cause } => Err(format_rpc_cause(&cause)),
        }
    }
}

pub fn format_rpc_cause(cause: &Value) -> String {
    if let Some(arr) = cause.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|entry| {
                let tag = entry.get("_tag").and_then(Value::as_str).unwrap_or("Error");
                if let Some(err) = entry.get("error") {
                    if let Some(msg) = err.get("message").and_then(Value::as_str) {
                        return Some(format!("{tag}: {msg}"));
                    }
                    return Some(format!("{tag}: {err}"));
                }
                if let Some(defect) = entry.get("defect") {
                    return Some(format!("{tag}: {defect}"));
                }
                Some(entry.to_string())
            })
            .collect();
        if !parts.is_empty() {
            return parts.join("; ");
        }
    }
    cause.to_string()
}

/// Decode a WebSocket text payload that may contain either a single frame or a JSON array batch.
pub fn decode_server_frames(raw: &str) -> Result<Vec<ServerRpcFrame>, serde_json::Error> {
    let value: Value = serde_json::from_str(raw)?;
    if let Value::Array(items) = value {
        items
            .into_iter()
            .map(serde_json::from_value)
            .collect()
    } else {
        Ok(vec![serde_json::from_value(value)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip_real_probe_and_shell_frames() {
        let req = ClientRpcFrame::request("1", "server.probe", json!({}));
        let encoded = serde_json::to_string(&req).unwrap();
        assert_eq!(
            encoded,
            r#"{"_tag":"Request","id":"1","tag":"server.probe","payload":{},"headers":[]}"#
        );

        let probe_exit = r#"{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success","value":{"serverTime":"2026-12-11T14:11:09.138Z"}}}"#;
        let frames = decode_server_frames(probe_exit).unwrap();
        assert_eq!(frames.len(), 1);
        match &frames[0] {
            ServerRpcFrame::Exit { request_id, exit } => {
                assert_eq!(request_id, "1");
                let val = exit.clone().into_result().unwrap();
                assert_eq!(val["serverTime"], "2026-12-11T14:11:09.138Z");
            }
            other => panic!("unexpected frame: {other:?}"),
        }

        let shell_chunk = r#"{"_tag":"Chunk","requestId":"2","values":[{"kind":"snapshot","snapshot":{"schemaVersion":2,"snapshotSequence":0,"threads":[],"archivedThreads":[],"projects":[]}}]}"#;
        let frames = decode_server_frames(shell_chunk).unwrap();
        assert!(matches!(frames[0], ServerRpcFrame::Chunk { ref request_id, ref values } if request_id == "2" && values.len() == 1));
    }
}
