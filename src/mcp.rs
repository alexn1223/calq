//! MCP server over stdio: newline-delimited JSON-RPC 2.0, three tools.
//!
//! Hand-written rather than an SDK: the protocol surface calq needs is four methods,
//! and this keeps the binary small and free of an async runtime.

use crate::Ctx;
use crate::answer::Answer;
use crate::rates::HttpRates;
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "calq computes exact answers about time zones, dates, working days, \
money on a date, units, math and numeric calculus (integrals, roots, ODEs); send it the calculation instead of working it out by hand or writing code. \
Each answer carries a trace, assumptions and warnings: pass the assumptions and warnings on to the user.";

fn tools() -> Value {
    json!([
        {
            "name": "eval",
            "title": "Calculate",
            "description": "Compute exactly: time zones, dates, working days, money on a date, deposits and loans, units, \
    math functions, derivatives, integrals, roots and differential equations (numeric, with error estimates); check a proposed ODE solution. \
    One expression per line. Returns JSON with value, text, trace, assumptions, warnings. \
    Examples: `18:30 Kyiv -> UTC on 2026-03-29`; `2026-01-31 + 1 month`; \
    `workdays(UA, 2026-12-20..2027-01-10)`; `100 USD -> UAH @ 2026-03-01`; `5 kg * 12.50 UAH/kg`. \
    Call explain for the full syntax.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "One or more expressions, one per line or separated by ';'"}
                },
                "required": ["query"]
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": true}
        },
        {
            "name": "explain",
            "title": "Syntax reference",
            "description": "Syntax reference with tested examples. Topics: time, dates, workdays, money, finance, units, math, calculus, syntax.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": {"type": "string", "description": "Omit for the cheat sheet"}
                }
            },
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        },
        {
            "name": "sources",
            "title": "Data sources",
            "description": "Data versions and freshness: tzdb, holiday snapshot, martial-law table, cached rates.",
            "inputSchema": {"type": "object", "properties": {}},
            "annotations": {"readOnlyHint": true, "openWorldHint": false}
        }
    ])
}

fn tool_result(text: String, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

pub struct Server<'r> {
    /// Fixed clock for reproducible runs; `None` reads the clock on every call.
    pub fixed_now: Option<jiff::Timestamp>,
    pub rates: &'r HttpRates,
}

impl Server<'_> {
    fn call_tool(&self, params: &Value) -> Value {
        let name = params["name"].as_str().unwrap_or("");
        let args = &params["arguments"];
        match name {
            "eval" => {
                let Some(query) = args["query"].as_str() else {
                    return tool_result(
                        "missing argument 'query' (a string such as \"18:30 Kyiv -> UTC\")".into(),
                        true,
                    );
                };
                let local_zone = jiff::tz::TimeZone::system();
                let ctx = Ctx {
                    now: self.fixed_now.unwrap_or_else(jiff::Timestamp::now),
                    local_zone_name: local_zone.iana_name().unwrap_or("UTC").to_string(),
                    local_zone,
                    rates: self.rates,
                };
                let answers = crate::eval_query(query, &ctx);
                if answers.is_empty() {
                    return tool_result(
                        "empty query: send an expression such as \"18:30 Kyiv -> UTC\"".into(),
                        true,
                    );
                }
                let all_failed = !answers.iter().any(Answer::is_ok);
                let text = if answers.len() == 1 {
                    serde_json::to_string(&answers[0])
                } else {
                    serde_json::to_string(&answers)
                }
                .unwrap_or_default();
                tool_result(text, all_failed)
            }
            "explain" => match crate::explain::text(args["topic"].as_str()) {
                Ok(doc) => tool_result(doc, false),
                Err(e) => tool_result(
                    serde_json::to_string(&Answer::err(e)).unwrap_or_default(),
                    true,
                ),
            },
            "sources" => tool_result(crate::explain::sources_json(self.rates).to_string(), false),
            other => tool_result(
                format!("unknown tool '{other}'; the tools are eval, explain and sources"),
                true,
            ),
        }
    }

    /// The reply to one message, or `None` for a notification.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id")?.clone();
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            // A client's reply to a server request needs no answer.
            if msg.get("result").is_some() || msg.get("error").is_some() {
                return None;
            }
            return Some(json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32600, "message": "invalid request: 'method' must be a string"}
            }));
        };
        let result = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().unwrap_or("");
                let version = VERSIONS
                    .iter()
                    .find(|v| **v == asked)
                    .unwrap_or(&VERSIONS[0]);
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "calq", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": tools()}),
            "tools/call" => self.call_tool(&msg["params"]),
            _ => {
                return Some(json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": {"code": -32601, "message": format!("method not found: {method}")}
                }));
            }
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    pub fn serve(&self, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        for bytes in input.split(b'\n') {
            let bytes = bytes?;
            let Ok(line) = std::str::from_utf8(&bytes) else {
                let r = json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {"code": -32700, "message": "parse error: the line is not valid UTF-8"}
                });
                writeln!(output, "{r}")?;
                output.flush()?;
                continue;
            };
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(line) {
                Ok(msg) if msg.is_object() => self.handle(&msg),
                Ok(_) => Some(json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {"code": -32600, "message": "expected one JSON-RPC request object per line"}
                })),
                Err(e) => Some(json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {"code": -32700, "message": format!("parse error: {e}")}
                })),
            };
            if let Some(r) = reply {
                writeln!(output, "{r}")?;
                output.flush()?;
            }
        }
        Ok(())
    }
}
