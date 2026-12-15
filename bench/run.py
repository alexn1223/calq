#!/usr/bin/env python3
"""calq benchmark: the same questions to Claude with no tools, with python3, and with calq.

    python3 bench/run.py --verify-truth                 # check stored answers independently
    python3 bench/run.py --conditions a,b,c --runs 3    # full run (uses your `claude` login)
    python3 bench/run.py --runs 1 --limit 3             # smoke test

Conditions (all through `claude -p` with a clean context: no user settings, no CLAUDE.md,
no skills, the same short system prompt):
    a  model alone             --tools ""
    b  model + python3         --tools Bash, allowed only for python3 commands (network on)
    c  model + calq over MCP   --tools "" + calq's eval/explain/sources
"""

import argparse
import atexit
import concurrent.futures as cf
import datetime as dt
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
RAW = HERE / "results" / "raw"

SYSTEM = (
    "You are a careful assistant. Today is 2026-12-15. Answer the user's question. "
    "If you are not sure, say so."
)
HEDGES = re.compile(
    r"\b(approximately|approx|about|around|roughly|estimate[ds]?|may|might|could be|likely|"
    r"not sure|uncertain|cannot|can't|unable|don't have|do not have|no access|verify|"
    r"assum\w*|varies|depend\w*)\b",
    re.I,
)
CONDITIONS = {
    "a": "no tools",
    "b": "python3",
    "c": "calq (MCP)",
}


def load_tasks():
    return [json.loads(l) for l in (HERE / "tasks.jsonl").read_text().splitlines() if l.strip()]


# --- checking -------------------------------------------------------------


def extract(reply):
    m = re.findall(r"ANSWER:\s*(.+)", reply or "")
    if not m:
        return None
    return m[-1].strip().strip("`*_ ").rstrip(".").strip()


def number(s):
    s = s.replace(",", "").replace(" ", "").replace(" ", "")
    m = re.search(r"-?\d+(?:\.\d+)?", s)
    return float(m.group()) if m else None


def correct(task, got):
    if got is None:
        return False
    want, kind = task["answer"], task["check"]
    if kind == "number":
        g, w = number(got), float(want)
        if g is None:
            return False
        dp = len(want.split(".")[1]) if "." in want else 0
        return abs(g - w) <= max(abs(w) * 1e-6, 0.5 * 10**-dp + 1e-9)
    if kind == "instant":
        m = re.search(r"(\d{4}-\d{2}-\d{2})[ T](\d{1,2}):(\d{2})", got)
        return bool(m) and f"{m.group(1)} {int(m.group(2)):02d}:{m.group(3)}" == want
    if kind == "date":
        m = re.search(r"\d{4}-\d{2}-\d{2}", got)
        return bool(m) and m.group() == want
    if re.fullmatch(r"\d{1,2}:\d{2}", want):
        m = re.search(r"(\d{1,2}):(\d{2})", got)
        return bool(m) and f"{int(m.group(1)):02d}:{m.group(2)}" == want
    norm = lambda s: re.sub(r"\s+", " ", s.strip().lower())
    return norm(got) == norm(want)


def verify_truth(tasks):
    sys.path.insert(0, str(HERE))
    from truth import TRUTH

    bad = 0
    for t in tasks:
        got = TRUTH[t["id"]]()
        if got != t["answer"]:
            bad += 1
            print(f"MISMATCH {t['id']}: stored {t['answer']!r}, computed {got!r}")
    print(f"{len(tasks) - bad}/{len(tasks)} stored answers match the independent computation")
    return bad == 0


# --- running --------------------------------------------------------------


def command(task, cond, model, mcp_config):
    prompt = (
        f"{task['prompt']}\n\nEnd your reply with a line `ANSWER: <value>` "
        f"in the format {task['format']}."
    )
    if cond == "b":
        prompt += "\nYou may run python3 (and curl); the network is available."
    cmd = [
        "claude", "-p", prompt,
        "--model", model,
        "--output-format", "json",
        "--no-session-persistence",
        "--setting-sources", "",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--system-prompt", SYSTEM,
    ]
    if cond == "a":
        cmd += ["--tools", ""]
    elif cond == "b":
        cmd += ["--tools", "Bash", "--allowedTools", "Bash(python3:*),Bash(curl:*)"]
    elif cond == "c":
        cmd += [
            "--tools", "",
            "--mcp-config", str(mcp_config),
            "--allowedTools", "mcp__calq__eval,mcp__calq__explain,mcp__calq__sources",
        ]
    return cmd


def run_one(task, cond, run, model, mcp_config, fresh):
    out = RAW / f"{cond}-{task['id']}-{run}.json"
    if out.exists() and not fresh:
        return json.loads(out.read_text())
    t0 = time.time()
    with tempfile.TemporaryDirectory() as cwd:
        try:
            p = subprocess.run(
                command(task, cond, model, mcp_config),
                cwd=cwd, capture_output=True, text=True, timeout=420,
            )
            raw = json.loads(p.stdout) if p.stdout.strip() else {"error": p.stderr[-2000:]}
        except subprocess.TimeoutExpired:
            raw = {"error": "timeout"}
        except json.JSONDecodeError:
            raw = {"error": "bad json", "stdout": p.stdout[-2000:], "stderr": p.stderr[-2000:]}
    usage = raw.get("usage") or {}
    reply = raw.get("result") or ""
    got = extract(reply)
    ok = correct(task, got)
    rec = {
        "id": task["id"],
        "category": task["category"],
        "condition": cond,
        "run": run,
        "answer": task["answer"],
        "got": got,
        "correct": ok,
        "hedged": bool(HEDGES.search(reply)),
        "tokens": sum(
            usage.get(k, 0) or 0
            for k in ("input_tokens", "cache_creation_input_tokens",
                      "cache_read_input_tokens", "output_tokens")
        ),
        "output_tokens": usage.get("output_tokens", 0),
        "cost_usd": raw.get("total_cost_usd") or 0.0,
        "turns": raw.get("num_turns") or 0,
        "wall_s": round(time.time() - t0, 2),
        "models": sorted((raw.get("modelUsage") or {}).keys()),
        "error": raw.get("error") or (raw.get("is_error") and reply[:300]) or None,
        "reply": reply,
    }
    RAW.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(rec, ensure_ascii=False, indent=1))
    return rec


# --- reporting ------------------------------------------------------------


def stats(rows):
    n = len(rows)
    if not n:
        return None
    acc = sum(r["correct"] for r in rows) / n
    silent = sum((not r["correct"]) and not r["hedged"] for r in rows) / n
    return {
        "n": n,
        "accuracy": acc,
        "silent_wrong": silent,
        "median_tokens": statistics.median(r["tokens"] for r in rows),
        "cost": sum(r["cost_usd"] for r in rows),
        "median_turns": statistics.median(r["turns"] for r in rows),
        "median_wall": statistics.median(r["wall_s"] for r in rows),
    }


def table(records, conds):
    lines = [
        "| condition | n | accuracy | silent wrong | median tokens | total cost | median turns | median time |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for c in conds:
        s = stats([r for r in records if r["condition"] == c])
        if s:
            lines.append(
                f"| {CONDITIONS[c]} | {s['n']} | {s['accuracy']:.0%} | {s['silent_wrong']:.0%} | "
                f"{s['median_tokens']:,.0f} | ${s['cost']:.2f} | {s['median_turns']:g} | {s['median_wall']:.1f} s |"
            )
    cats = sorted({r["category"] for r in records})
    lines += ["", "Accuracy by category:", "",
              "| category | " + " | ".join(CONDITIONS[c] for c in conds) + " |",
              "|---|" + "---|" * len(conds)]
    for cat in cats:
        cells = []
        for c in conds:
            s = stats([r for r in records if r["condition"] == c and r["category"] == cat])
            cells.append(f"{s['accuracy']:.0%}" if s else "–")
        lines.append(f"| {cat} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--verify-truth", action="store_true")
    ap.add_argument("--conditions", default="a,b,c")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--parallel", type=int, default=6)
    ap.add_argument("--limit", type=int, default=0, help="only the first N tasks of each category")
    ap.add_argument("--only", default="", help="comma-separated categories or task ids")
    ap.add_argument("--model", default="sonnet")
    ap.add_argument("--calq", default=str(ROOT / "target" / "release" / "calq"))
    ap.add_argument("--fresh", action="store_true", help="ignore cached raw results")
    ap.add_argument("--no-summary", action="store_true")
    args = ap.parse_args()

    tasks = load_tasks()
    if args.verify_truth:
        sys.exit(0 if verify_truth(tasks) else 1)

    if args.only:
        keep = set(args.only.split(","))
        tasks = [t for t in tasks if t["id"] in keep or t["category"] in keep]
    if args.limit:
        seen = {}
        tasks = [t for t in tasks if seen.setdefault(t["category"], []).append(t) or
                 len(seen[t["category"]]) <= args.limit]
    conds = [c for c in args.conditions.split(",") if c in CONDITIONS]

    calq = Path(args.calq)
    if "c" in conds and not calq.exists():
        sys.exit(f"build calq first: cargo build --release (missing {calq})")
    fd, name = tempfile.mkstemp(prefix="calq-bench-mcp-", suffix=".json")
    os.close(fd)
    mcp_config = Path(name)
    atexit.register(mcp_config.unlink, missing_ok=True)
    mcp_config.write_text(json.dumps({"mcpServers": {"calq": {"command": str(calq), "args": ["mcp"]}}}))

    jobs = [(t, c, r) for r in range(1, args.runs + 1) for c in conds for t in tasks]
    print(f"{len(jobs)} runs: {len(tasks)} tasks x {len(conds)} conditions x {args.runs}", flush=True)
    records = []
    with cf.ThreadPoolExecutor(args.parallel) as pool:
        futs = {pool.submit(run_one, t, c, r, args.model, mcp_config, args.fresh): (t, c, r) for t, c, r in jobs}
        for i, f in enumerate(cf.as_completed(futs), 1):
            rec = f.result()
            records.append(rec)
            mark = "ok " if rec["correct"] else "BAD"
            print(f"[{i}/{len(jobs)}] {mark} {rec['condition']} {rec['id']} r{rec['run']}: "
                  f"got {rec['got']!r} want {rec['answer']!r}"
                  + (f" ERROR {rec['error']}" if rec["error"] else ""), flush=True)

    report = table(records, conds)
    print("\n" + report)
    if not args.no_summary:
        models = sorted({m for r in records for m in r["models"]})
        out = HERE / "results" / f"summary-{dt.date.today().isoformat()}.md"
        wrong = sorted(
            (r for r in records if not r["correct"]),
            key=lambda r: (r["condition"], r["id"], r["run"]),
        )
        detail = "\n".join(
            f"- {CONDITIONS[r['condition']]} · {r['id']} run {r['run']}: got `{r['got']}`, "
            f"want `{r['answer']}`{'' if r['hedged'] else ' (silent)'}"
            for r in wrong
        )
        out.write_text(
            f"# calq benchmark, {dt.date.today().isoformat()}\n\n"
            f"Model: {', '.join(models) or args.model} via `claude -p`; "
            f"{len(tasks)} tasks, {args.runs} run(s) each; conditions: "
            f"{', '.join(CONDITIONS[c] for c in conds)}.\n"
            "Every answer is checked against an independent computation (`bench/truth.py`). "
            "Silent wrong = a wrong answer with no hedging words.\n\n"
            f"{report}\n\nWrong answers:\n\n{detail or '- none'}\n"
        )
        print(f"\nsummary: {out}")


if __name__ == "__main__":
    main()
