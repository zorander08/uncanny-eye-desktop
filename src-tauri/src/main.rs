#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State};
use tiny_http::{Header, Response, Server, StatusCode};

const EMOTIONS: &[&str] = &[
    "neutral",
    "shock",
    "love",
    "strongly-in-love",
    "rage",
    "fear",
    "focus",
    "disgust",
    "sadness",
    "sleepy",
    "hunt",
    "dream",
    "curiosity",
    "suspicion",
    "awe",
];

const ANATOMIES: &[&str] = &["entity", "masculine", "feminine"];
const PUPIL_SHAPES: &[&str] = &[
    "auto",
    "round",
    "ovoid",
    "slit",
    "w-bar",
    "diamond",
    "heart",
    "expressive",
];
const RENDER_MODES: &[&str] = &[
    "ascii",
    "dense",
    "punctuation",
    "extended",
    "alphanumeric",
    "etching",
    "custom",
    "fullcolor-ascii",
    "pixel",
];

#[derive(Clone, Debug, Serialize)]
struct AgentState {
    connected: bool,
    emotion: String,
    intensity: f32,
    anatomy: String,
    iris: String,
    pupil_shape: String,
    render_mode: String,
    light: f32,
    gaze_x: f32,
    gaze_y: f32,
    paused: bool,
    click_through: bool,
    last_command: String,
}

impl Default for AgentState {
    fn default() -> Self {
        Self {
            connected: false,
            emotion: "neutral".into(),
            intensity: 0.9,
            anatomy: "entity".into(),
            iris: "sapphire".into(),
            pupil_shape: "auto".into(),
            render_mode: "pixel".into(),
            light: 0.6,
            gaze_x: 0.0,
            gaze_y: 0.0,
            paused: false,
            click_through: false,
            last_command: String::new(),
        }
    }
}

struct HostState {
    state: Mutex<AgentState>,
    click_through: AtomicBool,
}

impl HostState {
    fn new() -> Self {
        Self {
            state: Mutex::new(AgentState::default()),
            click_through: AtomicBool::new(false),
        }
    }
}

type SharedHost = Arc<HostState>;

fn field<'a>(body: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|name| body.get(*name))
}

fn str_field(body: &Value, names: &[&str]) -> Option<String> {
    field(body, names).and_then(|v| v.as_str()).map(|s| s.trim().to_string())
}

fn num_field(body: &Value, names: &[&str]) -> Option<f32> {
    field(body, names).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            .map(|n| n as f32)
    })
}

fn bool_field(body: &Value, names: &[&str]) -> Option<bool> {
    field(body, names).and_then(|v| {
        v.as_bool()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<bool>().ok()))
    })
}

fn validate_emotion(value: &str) -> Result<String, String> {
    let lowered = value.trim().to_lowercase().replace('_', "-");
    if EMOTIONS.contains(&lowered.as_str()) {
        Ok(lowered)
    } else {
        Err(format!(
            "unknown emotion '{value}'. Available: {}",
            EMOTIONS.join(", ")
        ))
    }
}

fn show_dashboard(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("dashboard") {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn toggle_overlay(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("overlay") {
        match win.is_visible() {
            Ok(true) => {
                let _ = win.hide();
            }
            _ => {
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    }
}

fn set_click_through_value(app: &AppHandle, host: &SharedHost, enabled: bool) {
    host.click_through.store(enabled, Ordering::SeqCst);
    if let Ok(mut st) = host.state.lock() {
        st.click_through = enabled;
    }
    if let Some(win) = app.get_webview_window("overlay") {
        let _ = win.set_ignore_cursor_events(enabled);
    }
    let _ = app.emit("click-through", json!({ "enabled": enabled }));
}

fn toggle_click_through(app: &AppHandle, host: &SharedHost) {
    let next = !host.click_through.load(Ordering::SeqCst);
    set_click_through_value(app, host, next);
}

fn emit_command(app: &AppHandle, payload: Value) -> Result<(), String> {
    app.emit("agent-command", payload)
        .map_err(|e| format!("failed to emit command: {e}"))
}

fn dispatch_command(
    app: &AppHandle,
    host: &SharedHost,
    body: &Value,
) -> Result<Value, String> {
    if !body.is_object() {
        return Err("request body must be a JSON object".into());
    }
    let action = str_field(body, &["action"])
        .map(|s| s.to_lowercase())
        .or_else(|| {
            if body.get("emotion").is_some() {
                Some("emotion".into())
            } else {
                None
            }
        })
        .unwrap_or_default();

    if action.is_empty() {
        return Err("missing 'action' field".into());
    }

    let mut st = host.state.lock().map_err(|_| "state lock poisoned".to_string())?;
    st.connected = true;
    st.last_command = action.clone();
    drop(st);

    match action.as_str() {
        "emotion" | "set_emotion" | "show_emotion" => {
            let raw = str_field(body, &["emotion", "id", "name"])
                .ok_or_else(|| "missing 'emotion'".to_string())?;
            let emotion = validate_emotion(&raw)?;
            let intensity = num_field(body, &["intensity", "strength"])
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            {
                let mut st = host.state.lock().map_err(|_| "state lock poisoned".to_string())?;
                st.emotion = emotion.clone();
                st.intensity = intensity;
            }
            emit_command(
                app,
                json!({ "action": "emotion", "emotion": emotion, "intensity": intensity }),
            )?;
            Ok(json!({ "ok": true, "emotion": emotion, "intensity": intensity }))
        }
        "intensity" | "set_intensity" => {
            let intensity = num_field(body, &["intensity", "value"])
                .ok_or_else(|| "missing 'intensity'".to_string())?
                .clamp(0.0, 1.0);
            {
                let mut st = host.state.lock().map_err(|_| "state lock poisoned".to_string())?;
                st.intensity = intensity;
            }
            emit_command(app, json!({ "action": "intensity", "intensity": intensity }))?;
            Ok(json!({ "ok": true, "intensity": intensity }))
        }
        "pulse_emotion" | "pulse" => {
            let raw = str_field(body, &["emotion", "id", "name"])
                .ok_or_else(|| "missing 'emotion'".to_string())?;
            let emotion = validate_emotion(&raw)?;
            let strength = num_field(body, &["strength"]).unwrap_or(0.7).clamp(0.05, 1.0);
            let decay_sec = num_field(body, &["decay_sec", "decay"]).unwrap_or(2.5).clamp(0.2, 30.0);
            emit_command(
                app,
                json!({
                    "action": "pulse_emotion",
                    "emotion": emotion,
                    "strength": strength,
                    "decay_sec": decay_sec
                }),
            )?;
            Ok(json!({ "ok": true, "emotion": emotion, "strength": strength }))
        }
        "gaze" | "look" => {
            let x = num_field(body, &["x", "yaw"]).unwrap_or(0.0).clamp(-1.0, 1.0);
            let y = num_field(body, &["y", "pitch"]).unwrap_or(0.0).clamp(-1.0, 1.0);
            let pin = bool_field(body, &["pin"]).unwrap_or(true);
            {
                let mut st = host.state.lock().map_err(|_| "state lock poisoned".to_string())?;
                st.gaze_x = x;
                st.gaze_y = y;
            }
            emit_command(app, json!({ "action": "gaze", "x": x, "y": y, "pin": pin }))?;
            Ok(json!({ "ok": true, "x": x, "y": y }))
        }
        "blink" => {
            let depth = num_field(body, &["depth"]).unwrap_or(1.0).clamp(0.0, 1.0);
            let slow = num_field(body, &["slow"]).unwrap_or(1.0).clamp(0.25, 3.0);
            let double = bool_field(body, &["double"]).unwrap_or(false);
            emit_command(
                app,
                json!({ "action": "blink", "depth": depth, "slow": slow, "double": double }),
            )?;
            Ok(json!({ "ok": true }))
        }
        "tear" => {
            emit_command(app, json!({ "action": "tear" }))?;
            Ok(json!({ "ok": true }))
        }
        "startle" => {
            let intensity = num_field(body, &["intensity"]).unwrap_or(0.9).clamp(0.0, 1.0);
            emit_command(app, json!({ "action": "startle", "intensity": intensity }))?;
            Ok(json!({ "ok": true }))
        }
        "poke" => {
            emit_command(app, json!({ "action": "poke" }))?;
            Ok(json!({ "ok": true }))
        }
        "reboot" => {
            emit_command(app, json!({ "action": "reboot" }))?;
            Ok(json!({ "ok": true }))
        }
        "reset" => {
            emit_command(app, json!({ "action": "reset" }))?;
            Ok(json!({ "ok": true }))
        }
        "menu" | "show_menu" | "toggle_menu" => {
            emit_command(app, json!({ "action": "menu" }))?;
            Ok(json!({ "ok": true }))
        }
        "command" | "console" => {
            let text = str_field(body, &["text", "command"]).unwrap_or_default();
            if text.is_empty() {
                return Err("missing 'text'".into());
            }
            if text.chars().count() > 240 {
                return Err("command is too long (max 240 characters)".into());
            }
            emit_command(app, json!({ "action": "command", "text": text }))?;
            Ok(json!({ "ok": true }))
        }
        "config" | "set_config" | "appearance" => {
            let mut patch = Map::new();
            let mut st = host.state.lock().map_err(|_| "state lock poisoned".to_string())?;

            if let Some(v) = str_field(body, &["anatomy"]) {
                let v = v.to_lowercase();
                if !ANATOMIES.contains(&v.as_str()) {
                    return Err(format!("unknown anatomy '{v}'. Available: {}", ANATOMIES.join(", ")));
                }
                st.anatomy = v.clone();
                patch.insert("anatomy".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["iris"]) {
                if v.is_empty() || v.len() > 48 {
                    return Err("invalid iris".into());
                }
                st.iris = v.clone();
                patch.insert("iris".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["pupilShape", "pupil_shape", "pupil"]) {
                let v = v.to_lowercase().replace('_', "-");
                if !PUPIL_SHAPES.contains(&v.as_str()) {
                    return Err(format!(
                        "unknown pupil_shape '{v}'. Available: {}",
                        PUPIL_SHAPES.join(", ")
                    ));
                }
                st.pupil_shape = v.clone();
                patch.insert("pupilShape".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["renderMode", "render_mode", "style"]) {
                let v = v.to_lowercase().replace('_', "-");
                if !RENDER_MODES.contains(&v.as_str()) {
                    return Err(format!(
                        "unknown render_mode '{v}'. Available: {}",
                        RENDER_MODES.join(", ")
                    ));
                }
                st.render_mode = v.clone();
                patch.insert("renderMode".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["skin"]) {
                if st.anatomy.is_empty() {
                    return Err("invalid skin".into());
                }
                patch.insert("skin".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["organism"]) {
                patch.insert("organism".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["backdrop"]) {
                patch.insert("backdrop".into(), json!(v));
            }
            if let Some(v) = str_field(body, &["colorMode", "color_mode"]) {
                patch.insert("colorMode".into(), json!(v));
            }
            if let Some(v) = num_field(body, &["light"]) {
                let v = v.clamp(0.0, 1.0);
                st.light = v;
                patch.insert("light".into(), json!(v));
            }
            if let Some(v) = num_field(body, &["zoom"]) {
                patch.insert("zoom".into(), json!(v.clamp(0.5, 3.0)));
            }
            if let Some(v) = num_field(body, &["brightness"]) {
                patch.insert("brightness".into(), json!(v.clamp(0.0, 2.0)));
            }
            if let Some(v) = num_field(body, &["contrast"]) {
                patch.insert("contrast".into(), json!(v.clamp(0.0, 2.0)));
            }
            if let Some(v) = num_field(body, &["saturation"]) {
                patch.insert("saturation".into(), json!(v.clamp(0.0, 2.0)));
            }
            if let Some(v) = num_field(body, &["detail"]) {
                patch.insert("detail".into(), json!(v.clamp(0.0, 2.0)));
            }
            if let Some(v) = num_field(body, &["reflections"]) {
                patch.insert("reflections".into(), json!(v.clamp(0.0, 2.0)));
            }
            if let Some(v) = bool_field(body, &["microTremor", "micro_tremor"]) {
                patch.insert("microTremor".into(), json!(v));
            }
            if let Some(v) = bool_field(body, &["microRestless", "micro_restless"]) {
                patch.insert("microRestless".into(), json!(v));
            }
            if let Some(v) = bool_field(body, &["showFilaments", "show_filaments"]) {
                patch.insert("showFilaments".into(), json!(v));
            }
            if let Some(v) = bool_field(body, &["showSpores", "show_spores"]) {
                patch.insert("showSpores".into(), json!(v));
            }
            if let Some(v) = bool_field(body, &["paused", "pause"]) {
                st.paused = v;
                patch.insert("paused".into(), json!(v));
            }
            if let Some(v) = body.get("heart").filter(|v| v.is_object()) {
                patch.insert("heart".into(), v.clone());
            }
            if let Some(v) = num_field(body, &["seed"]) {
                patch.insert("seed".into(), json!(v.round() as i64));
            }
            if patch.is_empty() {
                return Err("no recognized configuration fields".into());
            }
            drop(st);
            emit_command(app, json!({ "action": "config", "patch": patch }))?;
            Ok(json!({ "ok": true, "applied": patch }))
        }
        "click_through" | "set_click_through" => {
            let enabled = bool_field(body, &["enabled"]).unwrap_or(false);
            set_click_through_value(app, host, enabled);
            Ok(json!({ "ok": true, "click_through": enabled }))
        }
        other => Err(format!("unknown action '{other}'")),
    }
}

fn cors_header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid HTTP header")
}

fn add_cors(response: Response<std::io::Cursor<Vec<u8>>>) -> Response<std::io::Cursor<Vec<u8>>> {
    response
        .with_header(cors_header("Access-Control-Allow-Origin", "*"))
        .with_header(cors_header(
            "Access-Control-Allow-Headers",
            "Content-Type, Authorization, X-Eye-Token",
        ))
        .with_header(cors_header(
            "Access-Control-Allow-Methods",
            "GET, POST, OPTIONS",
        ))
}

fn respond_json(request: tiny_http::Request, status: u16, body: &Value) {
    let response = Response::from_string(body.to_string())
        .with_status_code(StatusCode(status))
        .with_header(cors_header("Content-Type", "application/json; charset=utf-8"));
    let _ = request.respond(add_cors(response));
}

fn respond_empty(request: tiny_http::Request, status: u16) {
    let response = Response::from_string(String::new()).with_status_code(StatusCode(status));
    let _ = request.respond(add_cors(response));
}

fn command_docs() -> Value {
    json!({
        "name": "uncanny-eye-agent-api",
        "version": "4.3.0-frankenstein",
        "base_url": "http://127.0.0.1:47821",
        "endpoints": {
            "GET /health": "Liveness and connection status",
            "GET /state": "Current eye state known by the desktop host",
            "GET /emotions": "List of available emotion ids",
            "GET /commands": "This document",
            "POST /command": "Generic command: {action, ...}",
            "POST /emotion": "Shorthand: {emotion, intensity?}",
            "POST /gaze": "Shorthand: {x, y} each in -1..1",
            "POST /blink": "Shorthand: {depth?, slow?, double?}",
            "POST /config": "Shorthand: {pupilShape?, iris?, anatomy?, renderMode?, light?, ...}"
        },
        "actions": [
            "emotion", "intensity", "pulse_emotion", "gaze", "blink", "tear",
            "startle", "poke", "reboot", "reset", "menu", "command", "config",
            "click_through"
        ],
        "emotions": EMOTIONS,
        "pupil_shapes": PUPIL_SHAPES,
        "render_modes": RENDER_MODES,
        "anatomies": ANATOMIES,
        "examples": [
            {"action": "emotion", "emotion": "awe", "intensity": 0.9},
            {"action": "gaze", "x": 0.4, "y": -0.1},
            {"action": "config", "pupilShape": "expressive", "iris": "celestial-jade"},
            {"action": "pulse_emotion", "emotion": "suspicion", "strength": 0.8, "decay_sec": 3}
        ]
    })
}

fn spawn_agent_server(app: AppHandle, host: SharedHost) {
    thread::spawn(move || {
        let port = std::env::var("UNCANNY_EYE_PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(47821);
        let addr = format!("127.0.0.1:{port}");
        let server = match Server::http(&addr) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[uncanny-eye] agent API failed to bind {addr}: {e}");
                return;
            }
        };
        eprintln!("[uncanny-eye] agent API listening on http://{addr}");
        for mut request in server.incoming_requests() {
            let method = request.method().as_str().to_uppercase();
            let path = request.url().split('?').next().unwrap_or("/").to_string();

            if method == "OPTIONS" {
                respond_empty(request, 204);
                continue;
            }

            let mut body_text = String::new();
            if method == "POST" {
                let _ = request.as_reader().read_to_string(&mut body_text);
            }

            if method == "GET" && path == "/health" {
                let st = host.state.lock().map(|s| s.clone()).unwrap_or_default();
                respond_json(
                    request,
                    200,
                    &json!({
                        "ok": true,
                        "name": "uncanny-eye",
                        "version": "4.3.0-frankenstein",
                        "connected": st.connected,
                        "port": port
                    }),
                );
                continue;
            }
            if method == "GET" && path == "/state" {
                let st = host.state.lock().map(|s| s.clone()).unwrap_or_default();
                respond_json(request, 200, &json!({ "ok": true, "state": st }));
                continue;
            }
            if method == "GET" && path == "/emotions" {
                respond_json(request, 200, &json!({ "ok": true, "emotions": EMOTIONS }));
                continue;
            }
            if method == "GET" && path == "/commands" {
                respond_json(request, 200, &command_docs());
                continue;
            }

            if method == "POST" {
                let mut body: Value = match serde_json::from_str(&body_text) {
                    Ok(v) => v,
                    Err(e) => {
                        respond_json(
                            request,
                            400,
                            &json!({ "ok": false, "error": format!("invalid JSON: {e}") }),
                        );
                        continue;
                    }
                };
                let shorthand = match path.as_str() {
                    "/command" => None,
                    "/emotion" => Some("emotion"),
                    "/gaze" => Some("gaze"),
                    "/blink" => Some("blink"),
                    "/config" => Some("config"),
                    _ => {
                        respond_json(
                            request,
                            404,
                            &json!({ "ok": false, "error": "unknown endpoint" }),
                        );
                        continue;
                    }
                };
                if let Some(action) = shorthand {
                    if let Value::Object(ref mut map) = body {
                        map.entry("action".to_string()).or_insert(json!(action));
                    }
                }
                match dispatch_command(&app, &host, &body) {
                    Ok(result) => {
                        let mut response = result;
                        if let Value::Object(ref mut map) = response {
                            map.insert("ok".into(), json!(true));
                            map.insert("state".into(), json!(
                                host.state.lock().map(|s| s.clone()).unwrap_or_default()
                            ));
                        }
                        respond_json(request, 200, &response);
                    }
                    Err(e) => {
                        respond_json(request, 400, &json!({ "ok": false, "error": e }));
                    }
                }
                continue;
            }

            respond_json(
                request,
                404,
                &json!({ "ok": false, "error": "unknown endpoint" }),
            );
        }
    });
}

#[tauri::command]
fn report_state(host: State<'_, SharedHost>, state: Value) -> Result<(), String> {
    let mut st = host.state.lock().map_err(|_| "state lock poisoned".to_string())?;
    st.connected = true;
    if let Some(v) = str_field(&state, &["emotion"]) {
        if EMOTIONS.contains(&v.to_lowercase().as_str()) {
            st.emotion = v.to_lowercase();
        }
    }
    if let Some(v) = num_field(&state, &["intensity"]) {
        st.intensity = v.clamp(0.0, 1.0);
    }
    if let Some(v) = str_field(&state, &["anatomy"]) {
        st.anatomy = v;
    }
    if let Some(v) = str_field(&state, &["iris"]) {
        st.iris = v;
    }
    if let Some(v) = str_field(&state, &["pupilShape", "pupil_shape"]) {
        st.pupil_shape = v;
    }
    if let Some(v) = str_field(&state, &["renderMode", "render_mode"]) {
        st.render_mode = v;
    }
    if let Some(v) = num_field(&state, &["light"]) {
        st.light = v;
    }
    if let Some(v) = bool_field(&state, &["paused"]) {
        st.paused = v;
    }
    Ok(())
}

#[tauri::command]
fn open_dashboard(app: AppHandle) {
    show_dashboard(&app);
}

#[tauri::command]
fn toggle_click_through_cmd(app: AppHandle, host: State<'_, SharedHost>) -> bool {
    let next = !host.click_through.load(Ordering::SeqCst);
    set_click_through_value(&app, &host, next);
    next
}

#[tauri::command]
fn set_click_through(app: AppHandle, host: State<'_, SharedHost>, enabled: bool) -> bool {
    set_click_through_value(&app, &host, enabled);
    enabled
}

#[tauri::command]
fn get_host_state(host: State<'_, SharedHost>) -> AgentState {
    host.state.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

fn main() {
    let host: SharedHost = Arc::new(HostState::new());
    let host_setup = host.clone();

    tauri::Builder::default()
        .manage(host.clone())
        .setup(move |app| {
            let handle = app.handle().clone();

            // Agent HTTP API on 127.0.0.1:47821
            spawn_agent_server(handle.clone(), host_setup.clone());

            // Tray menu
            let dashboard_item =
                MenuItem::with_id(app, "dashboard", "Открыть панель управления", true, None::<&str>)?;
            let toggle_item = MenuItem::with_id(app, "toggle", "Показать / скрыть глаз", true, None::<&str>)?;
            let menu_item = MenuItem::with_id(app, "menu", "Колесо эмоций", true, None::<&str>)?;
            let click_item =
                MenuItem::with_id(app, "click_through", "Сквозные клики (click-through)", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&dashboard_item, &toggle_item, &menu_item, &click_item, &quit_item],
            )?;

            let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))
                .expect("valid tray icon");
            let host_tray = host_setup.clone();
            TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .menu(&menu)
                .tooltip("Uncanny Eye — ИИ-аватар")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "dashboard" => show_dashboard(app),
                    "toggle" => toggle_overlay(app),
                    "menu" => {
                        if let Some(win) = app.get_webview_window("overlay") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                        let _ = emit_command(app, json!({ "action": "menu" }));
                    }
                    "click_through" => toggle_click_through(app, &host_tray),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "overlay" || window.label() == "dashboard" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            report_state,
            open_dashboard,
            toggle_click_through_cmd,
            set_click_through,
            get_host_state,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Uncanny Eye desktop");
}
