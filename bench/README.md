# calq benchmark

60 real-world questions, asked to the same model in three ways:

| condition | tools |
|---|---|
| no tools | none: the model answers from what it knows |
| python3 | Bash, allowed to run `python3` and `curl`, with network access (it can call the NBU API itself) |
| calq (MCP) | calq's `eval`, `explain` and `sources` over MCP |

Every run goes through `claude -p` with a clean context: no user settings or CLAUDE.md (`--setting-sources ""`), no skills, only the MCP servers given (`--strict-mcp-config`), the same short system prompt, and a fresh temporary working directory.

## Tasks

`tasks.jsonl` has one task per line: `id`, `category`, `prompt`, `format`, `answer` and `check` (`exact`, `number`, `instant` or `date`).

| category | n | what it tests |
|---|---|---|
| dst | 12 | daylight-saving edges in Kyiv, London and New York; 23- and 25-hour days |
| zones | 8 | conversions across odd offsets (Kathmandu +5:45, Kolkata +5:30) and the date line |
| months | 8 | month and year arithmetic with clamping (Jan 31 + 1 month, leap days) |
| intervals | 6 | day counts, weekdays, weeks and days |
| workdays_ua | 8 | Ukrainian working days under martial law, plus the peacetime calendar |
| money_nbu | 10 | conversions at the official NBU rate on past dates |
| units | 8 | speed, data rates, temperature, area, price per kg |

The answers are computed independently of calq in `truth.py`, with Python's `zoneinfo`, `dateutil` and direct calls to the NBU API. `python3 bench/run.py --verify-truth` checks every stored answer against that computation.

## Running

```sh
cargo build --release
python3 bench/run.py --verify-truth
python3 bench/run.py --runs 1 --limit 1            # smoke test, a few cents
python3 bench/run.py --runs 3 --parallel 6         # full run, 540 calls
```

Raw replies go to `results/raw/` (git-ignored) and are reused on re-runs; `--fresh` ignores them. A summary is written to `results/summary-YYYY-MM-DD.md`.

## Metrics

- **accuracy:** the `ANSWER:` line matches the truth (numbers to the requested decimals).
- **silent wrong:** a wrong answer with no hedging words ("approximately", "may", "cannot", "assume"…), the most harmful kind.
- **tokens:** input + cache + output, as reported by `claude -p`.
- **cost, turns, time:** `total_cost_usd`, `num_turns` and wall time per question.
