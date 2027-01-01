//! AI control through the Model Context Protocol.
//!
//! The assistant starts `ferrobeat --mcp`, which speaks MCP on stdin and stdout. That process passes
//! tool calls to the open app over a loopback socket. The app only listens while the switch in
//! Options is on, and only to callers that know a random token kept in a file private to the user, so
//! web pages and other users of the computer cannot reach it.

use crate::{skills, tools};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

const MODERN: &str = "2026-07-28";
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// The official extension for skills: https://modelcontextprotocol.io/extensions/skills/overview
const SKILLS: &str = "io.modelcontextprotocol/skills";
const MAX_LINE: u64 = 4 << 20;

pub type Reply = Result<Value, String>;
pub struct Call {
    pub tool: String,
    pub args: Value,
    pub reply: Sender<Reply>,
}

fn address_file() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_RUNTIME_DIR").or_else(|| Some(var("HOME")?.join(".cache")))?
    };
    Some(dir.join("ferrobeat").join("mcp.json"))
}

fn write_private(path: &PathBuf, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap_or(path))?;
    // Start from a fresh file, so an old one cannot lend it looser permissions.
    let _ = std::fs::remove_file(path);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(text.as_bytes())
}

// ---- app side ----

/// Listening while it exists.
pub struct Server {
    pub calls: Receiver<Call>,
    on: Arc<AtomicBool>,
    port: u16,
    record: String,
}

impl Server {
    /// `wake` is called whenever a call is waiting in `calls`.
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Result<Server, String> {
        let err = |e: std::io::Error| format!("Could not turn on AI control: {e}");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(err)?;
        let port = listener.local_addr().map_err(err)?.port();
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).map_err(|e| format!("Could not turn on AI control: {e}"))?;
        let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let record = json!({"port": port, "token": token}).to_string();
        let path = address_file().ok_or("Could not find a private folder for AI control.")?;
        write_private(&path, &record).map_err(err)?;
        let on = Arc::new(AtomicBool::new(true));
        let (tx, calls) = channel();
        let (flag, wake) = (on.clone(), Arc::new(wake));
        std::thread::spawn(move || {
            for s in listener.incoming() {
                if !flag.load(Relaxed) {
                    break;
                }
                let Ok(s) = s else { continue };
                let (tx, flag, wake, token) = (tx.clone(), flag.clone(), wake.clone(), token.clone());
                std::thread::spawn(move || serve(s, &token, &flag, &tx, &*wake));
            }
        });
        Ok(Server { calls, on, port, record })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.on.store(false, Relaxed);
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)); // wakes the accept loop
        // A second copy of the app may have written its own address since.
        if let Some(p) = address_file().filter(|p| std::fs::read_to_string(p).is_ok_and(|t| t == self.record)) {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// One connection: a token line, a request line, then one reply line.
fn serve(s: TcpStream, token: &str, on: &AtomicBool, tx: &Sender<Call>, wake: &dyn Fn()) -> Option<()> {
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut lines = BufReader::new(s.try_clone().ok()?.take(MAX_LINE)).lines();
    let given = lines.next()?.ok()?;
    // Compare every byte, so timing says nothing about the token.
    let same = given.len() == token.len() && given.bytes().zip(token.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0;
    if !same {
        return None;
    }
    let req: Value = serde_json::from_str(&lines.next()?.ok()?).ok()?;
    let (reply, answer) = channel();
    if !on.load(Relaxed) {
        return None;
    }
    tx.send(Call { tool: req["tool"].as_str()?.into(), args: req["args"].clone(), reply }).ok()?;
    wake();
    let r = answer.recv_timeout(Duration::from_secs(600)).unwrap_or(Err("Ferrobeat did not answer.".into()));
    let line = match r {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"error": e}),
    };
    writeln!(&s, "{line}").ok()
}

// ---- assistant side ----

fn call_app(tool: &str, args: &Value) -> Reply {
    const OFF: &str = "Ferrobeat is not open, or AI control is off. Ask the person to open Ferrobeat and turn on Options, AI control.";
    let at: Value = address_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or(OFF)?;
    let port = at["port"].as_u64().and_then(|p| u16::try_from(p).ok()).ok_or(OFF)?;
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).map_err(|_| OFF)?;
    let text = format!("{}\n{}\n", at["token"].as_str().unwrap_or(""), json!({"tool": tool, "args": args}));
    if text.len() as u64 > MAX_LINE {
        return Err("That is too much for one call. Split it into several.".into());
    }
    s.write_all(text.as_bytes()).map_err(|_| OFF)?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    let mut v: Value = serde_json::from_str(&line).map_err(|_| OFF)?;
    match v.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.into()),
        None => Ok(v["ok"].take()),
    }
}

fn abilities() -> Value {
    json!({"tools": {}, "resources": {}, "prompts": {}, "extensions": {SKILLS: {}}})
}
/// What the person can pick from a menu in clients that show prompts.
fn prompts() -> Value {
    let arg = |about: &str| json!([{"name": "request", "description": about, "required": false}]);
    json!([
        {"name": "make_song", "title": "Make a song", "description": "Make a new song or beat in any genre",
            "arguments": arg("What you want, such as: a dark, sparse drum and bass song")},
        {"name": "change_song", "title": "Change this song", "description": "Change the song that is open in Ferrobeat",
            "arguments": arg("What should change, such as: darker, and the snare quieter")},
    ])
}
fn prompt(name: &str, args: &Value) -> Option<Value> {
    let (skill, about, open) = match name {
        "make_song" => {
            ("make-a-song", "Make a new song in Ferrobeat.", "I have not said what kind of song yet, so ask me.")
        }
        "change_song" => (
            "change-a-song",
            "Change the song that is open in Ferrobeat.",
            "I have not said what to change yet, so ask me.",
        ),
        _ => return None,
    };
    let wish = args["request"].as_str().map(str::trim).filter(|r| !r.is_empty());
    let wish = wish.map_or(open.to_string(), |r| format!("What I want: {r}"));
    let text = format!("{about} First call get_skill with name \"{skill}\" and follow it. {wish}");
    Some(json!({"messages": [{"role": "user", "content": {"type": "text", "text": text}}]}))
}

/// Answers one MCP message. `None` for notifications.
fn answer(m: &Value, call: &dyn Fn(&str, &Value) -> Reply) -> Option<Value> {
    let id = m.get("id").filter(|i| !i.is_null())?.clone();
    let fail = |code: i64, text: &str, data: Value| {
        let mut e = json!({"code": code, "message": text});
        if !data.is_null() {
            e["data"] = data;
        }
        Some(json!({"jsonrpc": "2.0", "id": id, "error": e}))
    };
    let Some(method) = m["method"].as_str() else { return fail(-32600, "Invalid request", Value::Null) };
    let params = &m["params"];
    let info = json!({"name": "ferrobeat", "title": "Ferrobeat", "version": env!("CARGO_PKG_VERSION")});
    // 2026-07-28 and later put the version on every request; older clients open with `initialize`.
    let version = params["_meta"]["io.modelcontextprotocol/protocolVersion"].as_str();
    if let Some(v) = version.filter(|v| *v != MODERN) {
        return fail(-32022, "Unsupported protocol version", json!({"supported": [MODERN], "requested": v}));
    }
    let mut result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let v = LEGACY.iter().find(|v| **v == asked).unwrap_or(&LEGACY[0]);
            json!({"protocolVersion": v, "capabilities": abilities(), "serverInfo": info, "instructions": tools::INSTRUCTIONS})
        }
        "ping" => json!({}),
        "server/discover" => json!({
            "supportedVersions": [MODERN], "capabilities": abilities(), "instructions": tools::INSTRUCTIONS,
            "ttlMs": 3_600_000, "cacheScope": "public"
        }),
        "tools/list" => json!({"tools": tools::list(), "ttlMs": 3_600_000, "cacheScope": "public"}),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            if !tools::list().as_array().is_some_and(|l| l.iter().any(|t| t["name"] == name)) {
                return fail(-32602, &format!("Unknown tool: {name}"), Value::Null);
            }
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            // Skills are part of the program, so they can be read before the app is open.
            let (text, bad) = match if name == "get_skill" { skills::get(&args) } else { call(name, &args) } {
                // As plain text, which reads better than text inside JSON.
                Ok(v) if v["skill"].is_string() => {
                    let of = |k: &str| v[k].as_str().unwrap_or("");
                    (format!("{}\n\n{}", of("song_type"), of("skill")).trim().to_string(), false)
                }
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": bad})
        }
        "skills/list" => {
            let all: Vec<_> = skills::SKILLS.iter().map(|s| s.entry()).collect();
            json!({"skills": all, "ttlMs": 3_600_000, "cacheScope": "public"})
        }
        "resources/list" => {
            let one = |s: &skills::Skill| json!({"uri": s.uri(), "name": s.name, "description": s.description, "mimeType": "text/markdown", "size": s.text.len()});
            json!({"resources": skills::SKILLS.iter().map(one).collect::<Vec<_>>(), "ttlMs": 3_600_000, "cacheScope": "public"})
        }
        "resources/templates/list" => json!({"resourceTemplates": [], "ttlMs": 3_600_000, "cacheScope": "public"}),
        "skills/get" | "resources/read" => {
            let uri = params["uri"].as_str().unwrap_or("");
            let Some(s) = skills::SKILLS.iter().find(|s| s.uri() == uri) else {
                return fail(-32602, "There is nothing at that address", json!({"uri": uri}));
            };
            if method == "skills/get" {
                json!({"skill": s.entry()})
            } else {
                json!({"contents": [{"uri": uri, "mimeType": "text/markdown", "text": s.text}], "ttlMs": 3_600_000, "cacheScope": "public"})
            }
        }
        "prompts/list" => json!({"prompts": prompts(), "ttlMs": 3_600_000, "cacheScope": "public"}),
        "prompts/get" => match prompt(params["name"].as_str().unwrap_or(""), &params["arguments"]) {
            Some(p) => p,
            None => return fail(-32602, "Unknown prompt", Value::Null),
        },
        _ => return fail(-32601, &format!("Unknown method: {method}"), Value::Null),
    };
    if version.is_some() || method == "server/discover" {
        result["resultType"] = json!("complete");
        result["_meta"] = json!({"io.modelcontextprotocol/serverInfo": info});
    }
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// Answers a line from the assistant. Clients of 2025-03-26 may send several messages in one list.
fn answer_line(line: &str, call: &dyn Fn(&str, &Value) -> Reply) -> Option<Value> {
    let bad = |code: i64, text: &str| Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": code, "message": text}}));
    match serde_json::from_str::<Value>(line) {
        Ok(Value::Array(all)) if !all.is_empty() => {
            let all: Vec<Value> = all.iter().filter_map(|m| answer(m, call)).collect();
            (!all.is_empty()).then_some(Value::Array(all))
        }
        Ok(m @ Value::Object(_)) => answer(&m, call),
        Ok(_) => bad(-32600, "Invalid request"),
        Err(_) => bad(-32700, "Parse error"),
    }
}

/// `ferrobeat --mcp`: runs until the assistant closes stdin.
pub fn run_stdio() {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(r) = answer_line(&line, &call_app)
            && writeln!(out, "{r}").and_then(|_| out.flush()).is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(m: Value) -> Option<Value> {
        answer(&m, &|t, a| if t == "undo" { Err("no".into()) } else { Ok(json!({"t": t, "a": a})) })
    }
    fn modern(method: &str, mut params: Value, v: &str) -> Value {
        params["_meta"] =
            json!({"io.modelcontextprotocol/protocolVersion": v, "io.modelcontextprotocol/clientCapabilities": {}});
        ask(json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params})).unwrap()
    }

    #[test]
    fn older_clients_can_connect() {
        let r = ask(
            json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
        )
        .unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(ask(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let r = ask(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).unwrap();
        assert!(r["result"]["tools"].as_array().unwrap().len() > 10);
    }

    #[test]
    fn current_clients_can_connect() {
        let r = modern("server/discover", json!({}), MODERN);
        assert_eq!(
            (&r["result"]["supportedVersions"][0], &r["result"]["resultType"]),
            (&json!(MODERN), &json!("complete"))
        );
        assert_eq!(modern("tools/list", json!({}), "1900-01-01")["error"]["code"], -32022);
        assert_eq!(modern("tools/call", json!({"name": "get_song"}), MODERN)["result"]["isError"], false);
        assert_eq!(modern("tools/call", json!({"name": "undo"}), MODERN)["result"]["isError"], true);
        assert_eq!(modern("tools/call", json!({"name": "rm"}), MODERN)["error"]["code"], -32602);
        assert_eq!(modern("nope", json!({}), MODERN)["error"]["code"], -32601);
    }

    #[test]
    fn every_line_gets_its_answer() {
        let line = |l: &str| answer_line(l, &|_, _| Ok(json!({})));
        let ping = r#"{"jsonrpc": "2.0", "id": 1, "method": "ping"}"#;
        let note = r#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#;
        assert_eq!(line(ping).unwrap()["id"], 1);
        assert!(line(note).is_none() && line(&format!("[{note}]")).is_none());
        assert_eq!(line(&format!("[{ping}, {note}, {ping}]")).unwrap().as_array().unwrap().len(), 2);
        for (bad, code) in [("[]", -32600), ("5", -32600), ("{", -32700)] {
            assert_eq!(line(bad).unwrap()["error"]["code"], code, "{bad}");
        }
    }

    #[test]
    fn someone_new_finds_the_skills() {
        let get = |method: &str, params: Value| modern(method, params, MODERN);
        // Whatever the client shows: the instructions, the tools, the resources, the menu or the skills.
        let hello = get("server/discover", json!({}))["result"].clone();
        let intro = hello["instructions"].as_str().unwrap();
        assert!(intro.contains("get_skill") && intro.len() < 2000, "{} would be cut off", intro.len());
        assert_eq!(get("tools/list", json!({}))["result"]["tools"][0]["name"], "get_skill");
        for t in tools::list().as_array().unwrap() {
            assert!(t["description"].as_str().unwrap().len() < 2000, "{} would be cut off", t["name"]);
        }
        // With the app closed, which the stand-in for the app would answer differently.
        let r = get("tools/call", json!({"name": "get_skill", "arguments": {"name": "neurofunk"}}));
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.starts_with("'neurofunk' is the song type Neurofunk") && text.contains("## Avoid"), "{text}");
        assert!(hello["capabilities"]["extensions"][SKILLS].is_object());
        let list = get("skills/list", json!({}))["result"]["skills"].clone();
        for s in list.as_array().unwrap() {
            let uri = s["uri"].as_str().unwrap();
            let read = get("resources/read", json!({"uri": uri}))["result"]["contents"][0]["text"].clone();
            let (text, file) = (read.as_str().unwrap(), &s["resources"][0]);
            assert_eq!(file["size"], text.len());
            assert!(uri.ends_with(&format!("/{}/SKILL.md", s["frontmatter"]["name"].as_str().unwrap())));
            assert_eq!(get("skills/get", json!({"uri": uri}))["result"]["skill"], *s);
        }
        assert_eq!(
            get("resources/list", json!({}))["result"]["resources"].as_array().unwrap().len(),
            list.as_array().unwrap().len()
        );
        assert_eq!(get("resources/read", json!({"uri": "skill://ferrobeat/nope/SKILL.md"}))["error"]["code"], -32602);
        let p = get("prompts/get", json!({"name": "make_song", "arguments": {"request": "a sad beat"}}));
        assert!(p["result"]["messages"][0]["content"]["text"].as_str().unwrap().contains("a sad beat"));
        assert_eq!(get("prompts/get", json!({"name": "nope"}))["error"]["code"], -32602);
    }
}
