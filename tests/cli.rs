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
