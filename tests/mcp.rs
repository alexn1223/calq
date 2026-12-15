use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

/// Send each request as one line, close stdin, and return the replies keyed by id.
fn session(requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_calq"))
        .args(["--offline", "--now", "2026-12-15T12:00:00Z", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn calq mcp");
    {
        let stdin = child.stdin.as_mut().unwrap();
        for r in requests {
            writeln!(stdin, "{r}").unwrap();
        }
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).expect("each reply is one JSON line"))
        .collect()
}

fn by_id(replies: &[Value], id: i64) -> &Value {
    replies
        .iter()
        .find(|r| r["id"] == id)
        .unwrap_or_else(|| panic!("no reply with id {id} in {replies:?}"))
}

fn init(version: &str) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion": version, "capabilities": {}, "clientInfo": {"name":"test","version":"0"}}})
}

#[test]
fn handshake_list_and_call() {
    let replies = session(&[
        init("2025-06-18"),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"eval","arguments":{"query":"2+2"}}}),
    ]);
    // notifications get no reply
    assert_eq!(replies.len(), 3, "{replies:?}");
    let i = by_id(&replies, 1);
    assert_eq!(i["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(i["result"]["serverInfo"]["name"], "calq");
    assert!(i["result"]["capabilities"]["tools"].is_object());

    let list = &by_id(&replies, 2)["result"];
    let names: Vec<_> = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["eval", "explain", "sources"]);
    assert!(
        list.to_string().len() < 4000,
        "{} chars",
        list.to_string().len()
    );

    let call = &by_id(&replies, 3)["result"];
    assert_eq!(call["isError"], false);
    let text = call["content"][0]["text"].as_str().unwrap();
    let answer: Value = serde_json::from_str(text).unwrap();
    assert_eq!(answer["value"], "4");
}

#[test]
fn unknown_protocol_version_falls_back() {
    let replies = session(&[init("1999-01-01")]);
    assert_eq!(
        by_id(&replies, 1)["result"]["protocolVersion"],
        "2025-11-25"
    );
}

#[test]
fn unknown_method_and_bad_json() {
    let mut child_input = vec![json!({"jsonrpc":"2.0","id":7,"method":"resources/list"})];
    child_input.push(json!({"jsonrpc":"2.0","id":8,"method":"ping"}));
    let replies = session(&child_input);
    assert_eq!(by_id(&replies, 7)["error"]["code"], -32601);
    assert_eq!(by_id(&replies, 8)["result"], json!({}));
}

#[test]
fn failing_query_is_a_tool_error_with_hint() {
    let replies = session(&[
        init("2025-11-25"),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"eval","arguments":{"query":"18:30 -> UTC"}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"eval","arguments":{"query":"2+2\n1/0"}}}),
    ]);
    let r = &by_id(&replies, 2)["result"];
    assert_eq!(r["isError"], true);
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("time zone")
    );
    // a batch with one good line is not a tool error: the agent reads each answer
    let b = &by_id(&replies, 3)["result"];
    assert_eq!(b["isError"], false);
    let answers: Value = serde_json::from_str(b["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(answers.as_array().unwrap().len(), 2);
}

#[test]
fn explain_and_sources_tools() {
    let replies = session(&[
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"explain","arguments":{"topic":"money"}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"sources","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"explain"}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"evaluate","arguments":{"query":"1"}}}),
    ]);
    let money = by_id(&replies, 2)["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(money.contains("via ecb"));
    let src = by_id(&replies, 3)["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    let s: Value = serde_json::from_str(src).unwrap();
    assert!(s["tzdb"]["version"].is_string());
    assert!(
        by_id(&replies, 4)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("calq")
    );
    let unknown = &by_id(&replies, 5)["result"];
    assert_eq!(unknown["isError"], true);
    assert!(
        unknown["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("eval")
    );
}

#[test]
fn malformed_line_gets_parse_error() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_calq"))
        .args(["--offline", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.as_mut().unwrap(), "{{not json").unwrap();
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let v: Value = serde_json::from_str(String::from_utf8(out.stdout).unwrap().trim()).unwrap();
    assert_eq!(v["error"]["code"], -32700);
}

#[test]
fn request_without_method_and_client_responses() {
    let replies = session(&[
        json!({"jsonrpc":"2.0","id":5}),
        json!({"jsonrpc":"2.0","id":6,"result":{}}),
        json!({"jsonrpc":"2.0","id":7,"method":"ping"}),
    ]);
    assert_eq!(by_id(&replies, 5)["error"]["code"], -32600);
    // a response from the client gets no reply
    assert!(replies.iter().all(|r| r["id"] != 6), "{replies:?}");
    assert_eq!(by_id(&replies, 7)["result"], json!({}));
}

#[test]
fn invalid_utf8_line_does_not_end_the_session() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_calq"))
        .args(["--offline", "mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin.write_all(b"\xff\xfe\n").unwrap();
        writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":9,"method":"ping"})).unwrap();
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let replies: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(by_id(&replies, 9)["result"], json!({}));
}
