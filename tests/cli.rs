use std::process::Command;

fn calq(args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_calq"))
        .args(["--now", "2026-12-15T12:00:00Z", "--offline"])
        .args(args)
        .output()
        .expect("run calq");
    (
        String::from_utf8(out.stdout).unwrap(),
        out.status.code().unwrap_or(-1),
    )
}

#[test]
fn eval_prints_json() {
    let (out, code) = calq(&["eval", "2+2"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["value"], "4");
    assert_eq!(code, 0);
}

#[test]
fn text_mode_prints_text_only() {
    let (out, _) = calq(&["eval", "--text", "2+2"]);
    assert_eq!(out.trim(), "4");
}

#[test]
fn batch_prints_array_and_error_exit_code() {
    let (out, code) = calq(&["eval", "1+1; nope"]);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v.as_array().unwrap().len(), 2);
    assert_eq!(code, 1);
}

#[test]
fn explain_prints_reference_and_topics() {
    let (out, code) = calq(&["explain"]);
    assert_eq!(code, 0);
    assert!(out.contains("workdays(UA"), "{out}");
    let (out, code) = calq(&["explain", "money"]);
    assert_eq!(code, 0);
    assert!(out.contains("via ecb"), "{out}");
}

#[test]
fn explain_unknown_topic_is_json_error() {
    let (out, code) = calq(&["explain", "tim"]);
    assert_eq!(code, 1);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"], false);
    assert_eq!(v["suggestions"][0], "time");
}

#[test]
fn sources_prints_json_report() {
    let (out, code) = calq(&["sources"]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v["tzdb"]["version"].as_str().unwrap().starts_with("20"));
    assert_eq!(v["rates"]["offline"], true);
}

#[test]
fn query_may_start_with_minus() {
    let (out, code) = calq(&["eval", "--text", "-5 degC -> degF"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.starts_with("23"), "{out}");
}
