use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

fn api_port() -> u16 {
    std::env::var("UNCANNY_EYE_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(47821)
}

fn http_request(method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let port = api_port();
    let addr = format!("127.0.0.1:{port}");
    let mut stream = TcpStream::connect(&addr).map_err(|e| {
        format!(
            "Cannot connect to Uncanny Eye desktop app at {addr} ({e}). Запусти uncanny-eye-desktop.exe."
        )
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let payload = body.map(|b| b.to_string()).unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: application/json\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("write failed: {e}"))?;

    let mut raw = String::new();
    stream
        .read_to_string(&mut raw)
        .map_err(|e| format!("read failed: {e}"))?;
    let (_, resp_body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    serde_json::from_str(resp_body).map_err(|e| format!("invalid JSON from app: {e}"))
}

fn call_tool(name: &str, args: &Value) -> Result<String, String> {
    let args = if args.is_object() {
        args.clone()
    } else {
        json!({})
    };

    let with_action = |action: &str| {
        let mut body = args.clone();
        if let Value::Object(ref mut map) = body {
            map.insert("action".to_string(), json!(action));
        }
        body
    };

    let value = match name {
        "eye_get_state" => http_request("GET", "/state", None)?,
        "eye_list_emotions" => http_request("GET", "/emotions", None)?,
        "eye_set_emotion" => {
            let body = with_action("emotion");
            http_request("POST", "/command", Some(&body))?
        }
        "eye_pulse_emotion" => {
            let body = with_action("pulse_emotion");
            http_request("POST", "/command", Some(&body))?
        }
        "eye_set_gaze" => {
            let body = with_action("gaze");
            http_request("POST", "/command", Some(&body))?
        }
        "eye_blink" => {
            let body = with_action("blink");
            http_request("POST", "/command", Some(&body))?
        }
        "eye_tear" => http_request("POST", "/command", Some(&json!({ "action": "tear" })))?,
        "eye_startle" => {
            let body = with_action("startle");
            http_request("POST", "/command", Some(&body))?
        }
        "eye_poke" => http_request("POST", "/command", Some(&json!({ "action": "poke" })))?,
        "eye_reset" => http_request("POST", "/command", Some(&json!({ "action": "reset" })))?,
        "eye_toggle_menu" => http_request("POST", "/command", Some(&json!({ "action": "menu" })))?,
        "eye_set_appearance" => {
            let body = with_action("config");
            http_request("POST", "/command", Some(&body))?
        }
        "eye_command" => {
            let body = with_action("command");
            http_request("POST", "/command", Some(&body))?
        }
        other => return Err(format!("unknown tool '{other}'")),
    };

    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

fn tools() -> Value {
    json!([
        {
            "name": "eye_set_emotion",
            "description": "Set the eye's displayed emotion and optional intensity (0..1). Available emotions: neutral, shock, love, strongly-in-love, rage, fear, focus, disgust, sadness, sleepy, hunt, dream, curiosity, suspicion, awe.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "emotion": {
                        "type": "string",
                        "enum": ["neutral","shock","love","strongly-in-love","rage","fear","focus","disgust","sadness","sleepy","hunt","dream","curiosity","suspicion","awe"]
                    },
                    "intensity": { "type": "number", "minimum": 0, "maximum": 1 }
                },
                "required": ["emotion"]
            }
        },
        {
            "name": "eye_pulse_emotion",
            "description": "Briefly flash an emotion then return to the previous emotion.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "emotion": { "type": "string" },
                    "strength": { "type": "number", "minimum": 0, "maximum": 1 },
                    "decay_sec": { "type": "number", "minimum": 0.2, "maximum": 30 }
                },
                "required": ["emotion"]
            }
        },
        {
            "name": "eye_set_gaze",
            "description": "Point the eye's gaze at a normalized target. x/y in -1..1 (left/right, up/down); 0,0 is center.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "x": { "type": "number", "minimum": -1, "maximum": 1 },
                    "y": { "type": "number", "minimum": -1, "maximum": 1 },
                    "pin": { "type": "boolean", "description": "Hold gaze steady until cleared (default true)" }
                }
            }
        },
        {
            "name": "eye_blink",
            "description": "Trigger a blink (optionally slow or double).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "depth": { "type": "number", "minimum": 0, "maximum": 1 },
                    "slow": { "type": "number", "minimum": 0.25, "maximum": 3 },
                    "double": { "type": "boolean" }
                }
            }
        },
        {
            "name": "eye_set_appearance",
            "description": "Change appearance: anatomy, iris, pupilShape, renderMode, light, skin, organism, microTremor, microRestless, etc.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "anatomy": { "type": "string", "enum": ["entity", "masculine", "feminine"] },
                    "iris": { "type": "string", "description": "Iris id, e.g. sapphire, emerald, celestial-jade" },
                    "pupilShape": { "type": "string", "enum": ["auto","round","ovoid","slit","w-bar","diamond","heart","expressive"] },
                    "renderMode": { "type": "string", "enum": ["ascii","dense","punctuation","extended","alphanumeric","etching","custom","fullcolor-ascii","pixel"] },
                    "light": { "type": "number", "minimum": 0, "maximum": 1 },
                    "zoom": { "type": "number", "minimum": 0.5, "maximum": 3 },
                    "microTremor": { "type": "boolean" },
                    "microRestless": { "type": "boolean" },
                    "skin": { "type": "string" },
                    "organism": { "type": "string" },
                    "paused": { "type": "boolean" }
                }
            }
        },
        {
            "name": "eye_command",
            "description": "Run a console command on the eye (same syntax as the in-app console).",
            "inputSchema": {
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }
        },
        {
            "name": "eye_get_state",
            "description": "Get the current known state of the eye (emotion, intensity, appearance, connection).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "eye_list_emotions",
            "description": "List available emotion ids.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "eye_tear",
            "description": "Trigger a tear.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "eye_startle",
            "description": "Trigger a startle reaction.",
            "inputSchema": {
                "type": "object",
                "properties": { "intensity": { "type": "number", "minimum": 0, "maximum": 1 } }
            }
        },
        {
            "name": "eye_poke",
            "description": "Poke the eye (physical reaction).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "eye_reset",
            "description": "Reset the eye to its default state.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "eye_toggle_menu",
            "description": "Toggle the Kando-style radial emotion wheel around the eye.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

fn handle_message(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));

    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let protocol = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05");
            Ok(json!({
                "protocolVersion": protocol,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "uncanny-eye", "version": "4.3.0" },
                "instructions": "Control the UNCANNY EYE Windows desktop avatar. The desktop app must be running (agent HTTP API on 127.0.0.1:47821). Use eye_set_emotion to show emotions, eye_set_gaze to aim the eye, and eye_set_appearance to restyle it."
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call_tool(name, &args) {
                Ok(text) => Ok(json!({
                    "content": [{ "type": "text", "text": text }],
                    "isError": false
                })),
                Err(e) => Ok(json!({
                    "content": [{ "type": "text", "text": e }],
                    "isError": true
                })),
            }
        }
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((-32601, format!("method not found: {other}"))),
    };

    let id = id.unwrap_or(Value::Null);
    Some(match result {
        Ok(value) => json!({ "jsonrpc": "2.0", "id": id, "result": value }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    })
}

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if let Some(resp) = handle_message(&msg) {
            if writeln!(out, "{}", resp).is_err() {
                break;
            }
            let _ = out.flush();
        }
    }
}
