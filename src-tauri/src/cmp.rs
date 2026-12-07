//! Line framing for the mqvpn management protocol (newline-delimited JSON-RPC 2.0).
use serde_json::{json, Value};

pub struct RpcError {
    pub code: i64,
    pub message: String,
}

pub enum Line {
    Reply { id: u64, result: Result<Value, RpcError> },
    Notify { method: String, params: Value },
    Garbage,
}

/// One request line, newline included. `params: None` omits the member.
pub fn request(id: u64, method: &str, params: Option<Value>) -> String {
    let mut v = json!({"jsonrpc": "2.0", "id": id, "method": method});
    if let Some(p) = params {
        v["params"] = p;
    }
    format!("{v}\n")
}

pub fn classify(line: &str) -> Line {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return Line::Garbage };
    if let Some(id) = v["id"].as_u64() {
        if let Some(r) = v.get("result") {
            return Line::Reply { id, result: Ok(r.clone()) };
        }
        if let (Some(code), Some(message)) = (v["error"]["code"].as_i64(), v["error"]["message"].as_str()) {
            return Line::Reply { id, result: Err(RpcError { code, message: message.into() }) };
        }
    } else if v.get("id").is_none() {
        if let Some(method) = v["method"].as_str() {
            return Line::Notify { method: method.into(), params: v["params"].clone() };
        }
    }
    Line::Garbage
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[test]
    fn request_is_one_line() {
        assert_eq!(request(2, "status.get", None), "{\"id\":2,\"jsonrpc\":\"2.0\",\"method\":\"status.get\"}\n");
        let r = request(3, "events.list", Some(json!({"since": 5})));
        assert_eq!(serde_json::from_str::<Value>(&r).unwrap()["params"]["since"], 5);
        assert_eq!(r.matches('\n').count(), 1);
    }

    #[test]
    fn classifies_lines() {
        assert!(matches!(classify(r#"{"jsonrpc":"2.0","id":2,"result":{"a":1}}"#), Line::Reply { id: 2, result: Ok(v) } if v["a"] == 1));
        assert!(matches!(classify(r#"{"jsonrpc":"2.0","id":2,"error":{"code":1015,"message":"m","data":{}}}"#),
            Line::Reply { id: 2, result: Err(e) } if e.code == 1015 && e.message == "m"));
        assert!(matches!(classify(r#"{"jsonrpc":"2.0","method":"events.notify","params":{"stream_id":1}}"#),
            Line::Notify { method, .. } if method == "events.notify"));
        for bad in ["", "not json", r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"x"}}"#, r#"{"id":"s","result":{}}"#, "[1]"] {
            assert!(matches!(classify(bad), Line::Garbage), "{bad}");
        }
    }
}
