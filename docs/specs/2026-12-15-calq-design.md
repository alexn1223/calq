# calq: a real-world calculator built for agents

Design, 15 Dec 2026. Status: approved by Alex on 15 Dec 2026 ("так давай"). Definition of done: ready for Alex to record a TikTok about it and publish it.

Decisions taken after the builder check:
- Number scope (Claude's call; Alex did not object): exact decimals only. No roots, logs or trig in v1. Division that cannot end exactly is rounded to 28 significant digits with a warning.
- Release: the repo is created private on GitHub (alexn1223/calq). Done means publishable: a README with a demo, CI, prebuilt binaries through GitHub Releases, and benchmark numbers. Making the repo public and publishing to crates.io are Alex's decision at the end.
- Benchmark runner: there is no ANTHROPIC_API_KEY on the machine, so the harness may run `claude -p` with a restricted tool set per condition (`--tools`, `--strict-mcp-config`) and read usage from `--output-format json`. Every condition carries the same Claude Code system prompt.
- The gate is kept but does not stop the build: the baseline numbers are reported to Alex and become part of the demo ("with calq vs without").
- MCP: a small JSON-RPC stdio server written by hand (initialize, tools/list, tools/call, ping) instead of `rmcp`. Reasons: `rmcp` is at 3.x and its API changes often, it needs tokio, and calq needs only three methods. HTTP: `ureq` (sync, rustls).
- Holidays, checked 15 Dec 2026:
  - Part 6 of article 6 of Law 2136-IX suspends article 73 KZpP (holidays) and parts 3–5 of article 67 (weekend transfer) while martial law lasts.
  - The current article 73 list, per a secondary source (dtkt.ua, 2 Jan 2026):
    - Holidays: 1 Jan, 8 Mar, 1 May, 8 May, 28 Jun, 15 Jul, 24 Aug, 1 Oct and 25 Dec.
    - Non-working days: Easter (Orthodox, Sunday), Trinity (Easter + 49) and 25 Dec.
  - Encoding:
    - Martial law is a data table starting 2022-02-24 with no end date. Any date after the data snapshot gets a warning that the snapshot assumes martial law continues.
    - Region `UA` applies the law in force (weekends only during martial law). Region `UA_CAL` applies the article 73 list as if in peacetime, including the weekend-transfer rule.
    - Before 2024 the current list is applied, with an assumption that the older list changes are not modelled. Working name `calq` (free on crates.io; `reckon` is taken).

## Intent

A small local program that an AI agent (Claude Code, Codex, Claude Desktop) plugs in once and then uses to compute real-world quantities: time across time zones, calendar dates, working days, money in other currencies on a given date, and physical units. The agent sends a short query and gets back an exact answer with the steps and the assumptions behind it. It does not write Python for this, and it does not guess.

It follows the pattern of Sculta, a headless 3D engine for agents: one native binary with no window, a small query language instead of many tools, answers that are easy for a model to check, and errors that say how to fix the query.

Why: a personal project to learn how to build tools whose only user is a model, on a problem where models measurably fail. Published 2026 benchmarks (CivilTime-Bench, MULTITEMPBENCH, SPAN at AAAI 2026) show models getting daylight saving changes, time zone offsets, month arithmetic and calendar conversions wrong. Writing code helps (SPAN's code-writing agent reaches about 95%), but it costs tokens and steps and still misses edge cases. If the tool works, it can be published as open source and perhaps offered through AlexGPT later. Neither is a goal of v1.

## Goals (v1)

1. One Rust binary, `calq`, with two front doors over the same engine:
   - CLI: `calq eval '<query>'` prints the result as JSON. `calq explain [topic]` prints the language reference.
   - MCP server over stdio: `calq mcp`. Installed in Claude Code with `claude mcp add calq -- calq mcp`; Codex through its MCP config.
2. A query language covering:
   - exact decimal arithmetic, percentages, variables;
   - physical units and conversion between them;
   - instants and local times in IANA time zones, conversion between zones;
   - calendar date arithmetic and differences;
   - working days, with Ukrainian public holidays;
   - currency conversion on a given date, from official sources.
3. Every answer carries a trace (the steps), the assumptions made, warnings, and the data sources used.
4. Ambiguity is never resolved silently (see "Ambiguity rules").
5. A measurement harness that compares Claude with no tools, Claude with Python, and Claude with calq on the same tasks.

## Non-goals

- Symbolic algebra, calculus, plotting, statistics. Python, SymPy and Wolfram cover these.
- A generic proxy over the public-apis list (about 1,400 APIs). New data sources are added one by one, only when a query needs them.
- A hosted or remote version in v1. The engine is kept free of I/O, so a later WASM build for Cloudflare Workers stays possible.
- Any LLM inside calq. It is fully deterministic.
- A human UI.

## Anti-goals (a failure even if it works)

- An answer that is wrong without a warning, or a default that the answer does not state.
- Tool sprawl: more than 3 MCP tools, or more than about 1,000 tokens of tool descriptions.
- Needing the network for anything except fetching rates.
- An error message that does not tell the agent what to change.

## The language (sketch; exact syntax is the builder's)

One query is one expression. Several expressions separated by newlines or `;` form a batch, and each gets its own result. `let` binds a name for later expressions in the same batch.

```
2 + 2 * 3                                   -> 8
20% of 1500                                 -> 300
1500 + 20%                                  -> 1800
5 kg * 12.50 UAH/kg                         -> 62.50 UAH
72 degF -> degC                             -> 22.22 degC
3.5 GB / 20 MB/s -> min                     -> 2.92 min (warning: decimal GB/MB used)
18:30 Kyiv -> UTC on 2026-03-29             -> 2026-03-29T15:30Z (Kyiv is UTC+3 after the switch)
now in Kyiv                                 -> current instant, Kyiv offset shown
2026-01-31 + 1 month                        -> 2026-02-28 (warning: day clamped from 31)
2026-06-01 - 2026-03-15 in days             -> 78 days
workdays(UA, 2026-12-20..2027-01-10)        -> count and list of excluded days
2026-12-24 + 5 workdays UA                  -> date
100 USD -> UAH @ 2026-03-01                 -> NBU official rate for that date
100 EUR -> PLN @ 2026-03-01 via ecb         -> ECB reference rates
let r = 41.20 UAH/USD; 1500 USD * r         -> 61800.00 UAH
```

Names that must be accepted: IANA zones (`Europe/Kyiv`) and a curated alias table (`Kyiv`, `Kiev`, `Київ`, `Киев`, `UTC`, `London`, `NYC` and so on). Ambiguous abbreviations such as `EST`, `IST` and `CST` are errors that list the candidate zones.

## Answer contract

Every result is JSON. Success:

```json
{ "ok": true,
  "value": "2026-03-29T15:30:00Z",
  "text": "18:30 in Kyiv on 29 Mar 2026 is 15:30 UTC",
  "type": "instant",
  "trace": ["Europe/Kyiv switches to UTC+3 at 2026-03-29T01:00Z", "18:30+03:00 = 15:30Z"],
  "assumptions": [],
  "warnings": [],
  "sources": ["tzdb 2026x (embedded)"] }
```

Failure:

```json
{ "ok": false,
  "error": "unknown currency 'UAH2'",
  "hint": "currency codes are ISO 4217",
  "suggestions": ["UAH"] }
```

`value` is machine-exact (ISO 8601, decimal string, quantity with unit). `text` is one short sentence a model can quote.

## Ambiguity rules

- A local time that does not exist (in the DST gap) or occurs twice (in the overlap) is an error that lists the possible instants.
- A currency conversion without a date uses the latest available rate and records the date used in `assumptions`.
- Adding months to a day that does not exist in the target month clamps to the last day and adds a warning.
- Decimal against binary prefixes (GB vs GiB): `GB` is decimal, with a warning when bytes are converted to or from time or rates.
- `1500 + 20%` means 1500 × 1.2, and the trace says so.
- Rounding: money keeps full precision through the calculation and is rounded only in `text`, to the currency's minor unit, half away from zero. `value` holds the unrounded decimal.
- Ukrainian holidays: under martial law, public holidays in Ukraine have been working days (Law 2136-IX, 2022). `workdays(UA, ...)` must follow the rule that is in force on each date and state which rule it applied. **The builder verifies the current legal status and the dates it applies to before encoding it.** A switch such as `UA:calendar` or `UA:legal` may be needed.

## Data

- Time zones: the tzdb is embedded in the binary through the `jiff` crate. Its version is reported in `sources`.
- Holidays: an embedded table for UA, generated at build time from a reviewed source (for example the Python `holidays` package, MIT) for 2020–2030. Other countries: weekends only in v1, stated in `assumptions`.
- Rates:
  - UAH pairs: NBU official API (`bank.gov.ua/NBUStatService/v1/statdirectory/exchange`, by date, JSON).
  - Other pairs: ECB reference rates.
  - Cross rates are computed through UAH (NBU) or EUR (ECB), and the trace shows the leg rates.
  - Fetched rates are cached on disk (`~/.cache/calq/`). Offline, calq uses the cache and warns if the cached rate is not for the requested date.
  - Weekends and holidays use the rate the source publishes for that date, or the last published one, and say which.
- Units: calq's own table with dimension vectors, so that runtime units like `UAH/kg` can be combined. Compile-time unit crates do not fit this.

## MCP surface

- `eval(query: string)` returns one result or a list of results for a batch.
- `explain(topic?: string)` returns the language reference, short by default, with examples per topic (time, dates, money, units).
- `sources()` returns data versions, cache contents and freshness.

The tool descriptions are kept to about 1,000 tokens or less. Ship a GBNF grammar of the language if it is cheap to do so (stretch).

## Measurement

The harness lives in the repo (`bench/`) and runs through the Anthropic API.

- Task sets:
  1. Samples from the public date and time benchmarks named above. The builder checks that they are available and what their licences allow.
  2. About 60 tasks of our own: DST edges in Kyiv, London and New York; month arithmetic; UA working days; NBU currency conversions on past dates (ground truth from NBU); unit and money combinations.
  Every task has a machine-checkable answer.
- Conditions: (a) model alone, (b) model with a Python execution tool, (c) model with calq over MCP. Model: `claude-sonnet-5-5`, each task run 3 times.
- Metrics: accuracy, silent-wrong rate (a wrong answer with no stated uncertainty), input and output tokens, tool calls, wall time.
- Harness setup (Claude's call): a local harness on the Messages API with client-side tools. It does not use Claude Code headless (which adds its own tools to every condition) or Anthropic's server-side code execution (restricted network, its own tzdata).
  - (b) gets one `python` tool: a local subprocess with network access, so it can call the NBU API itself. This keeps the test fair.
  - (c) gets the calq tools. The harness starts `calq mcp` itself and relays the tool calls.
  - No condition gets web search.
- Order and gate (Claude's call): run (a) and (b) first, before building calq. If (b) reaches 98% or more accuracy and 1% or less silent-wrong on our own task set, stop and report to Alex, with tokens and tool calls per task, before going further. Cost is reported, not gated: Alex decides with the numbers in front of him.

## Constraints and technology (decided)

- Rust; a single static binary for macOS (arm64, x86_64), Linux and Windows through GitHub Releases. Install with `cargo install calq` or by downloading a binary.
- Local only in v1. The engine crate (parser, evaluator, units, time) does no I/O. Rates come in through a trait, so a WASM build can come later.
- Libraries: `jiff` (time zones and calendar), `rust_decimal` (exact decimals), `serde`/`serde_json`, `clap` (CLI), `rmcp` (MCP over stdio), an HTTP client with rustls for rates.
- Targets: startup under 20 ms, binary under 10 MB.
- License: MIT OR Apache-2.0 (default; Alex may change it).
- Project folder: `/Volumes/Projects/My_Projects/calq`, its own git repo, private on GitHub until Alex decides to open it.

## Approaches considered

- **A. One small query language behind 3 tools (chosen).** Fewest tokens and steps. New capabilities add words, not tools. Costs: the language needs careful design.
- **B. About a dozen typed tools** (`convert_currency`, `convert_time` and so on). Quicker to build and familiar to agents, but descriptions grow with every feature and combined tasks need several calls. Rejected.
- **C. A generic proxy over open APIs.** Widest reach, but a thin wrapper with no checks, and the agent has to know each API. Rejected.
- **Hosting:** local like Sculta (chosen), against remote on Cloudflare Workers. Local costs nothing to run and keeps queries on the user's machine. Remote would reach claude.ai in the browser and ChatGPT. Deferred: the I/O-free engine leaves room for it.

## Left to the builder

- Concrete grammar and the parser approach (hand-written Pratt parser, `chumsky` or `pest`).
- Exact JSON field names beyond the contract above, and the cache format.
- The alias table contents and the unit list for v1 (at least length, mass, volume, area, time, data size, temperature, speed, and currency as a unit).
- How `explain` is organised.
