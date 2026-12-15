# calq

**An exact calculator for AI agents: time zones, dates, working days, money on a date, units.**
Agents send it a one-line query instead of guessing or writing Python, and get back an exact answer with its steps, assumptions and sources.
It's a single 4 MB binary that works as a CLI and as an MCP server, with no runtime to install.

```console
$ calq -t eval "18:30 Kyiv -> New York on 2026-03-29"
Sun 2026-03-29 11:30 America/New_York (UTC-04:00)

$ calq -t eval "2026-01-31 + 1 month"
Sat 2026-02-28  (warning: day clamped from 31 to 28: 2026-02 has 28 days)

$ calq -t eval "workdays(UA, 2026-11-01..2026-11-30)"
21

$ calq -t eval "100 USD -> UAH @ 2026-03-01"
4,320.81 UAH

$ calq -t eval "12.50 UAH/kg -> USD/kg @ 2026-03-01"
0.29 USD/kg

$ calq -t eval "2026-03-29 03:30 Kyiv"
error: 2026-03-29 03:30 does not exist in Europe/Kyiv (clocks jump forward from UTC+02:00 to UTC+03:00) …
```

## Why

Language models are good at reasoning and unreliable at the parts of real-world arithmetic that depend on data: tz rules, daylight-saving edges, month ends, a country's working-day law, an official exchange rate on a given day. Without a tool, a model either guesses or writes a throwaway script. A script costs tokens and turns, and still depends on whether the model remembered the rule.

calq gives the model a tiny language for exactly these questions. Every answer says how it was computed and what was assumed, and calq never fills a gap silently.

## Benchmark

60 questions, 3 runs each, asked to Claude Sonnet 5.5 through `claude -p` with a clean context. Every answer is checked against an independent computation ([bench/](bench/)).

| | no tools | Python + network | calq |
|---|---|---|---|
| **all 60 tasks** | 83% | 99% | **100%** |
| money at the official NBU rate | 0% | 100% | **100%** |
| Ukrainian working days | 96% | 92% | **100%** |
| time zones, DST, dates, units | 100% | 100% | 100% |
| median tokens, money tasks | 1.5k | 8.2k | **4.2k** |
| median time, money tasks | 6.4 s | 5.8 s | **4.9 s** |

What this shows:

- A strong model already handles time zones and calendar arithmetic on its own. Where it fails is **data it cannot know**: an official exchange rate on a date, or a country's working-day law. It can't answer those at all, or it answers with the wrong rule.
- Python gets the rates, but it spends about twice the tokens fetching and parsing them. It also applies whatever rule the model remembers: it counted 25 December as a Ukrainian day off, which it isn't under martial law.
- On questions the model already knows, calq costs one extra tool call (about +1k tokens). That's the price of an answer that comes with a trace and a source.

Full results: [bench/results/summary-2026-12-15.md](bench/results/summary-2026-12-15.md).


## Install

Download a binary from [Releases](https://github.com/alexn1223/calq/releases) (macOS arm64/x86_64, Linux x86_64 static, Windows x86_64), or build from source:

```sh
cargo install --git https://github.com/alexn1223/calq
```

## Connect it to your agent

**Claude Code**

```sh
claude mcp add calq -s user -- calq mcp
```

**Codex**, in `~/.codex/config.toml`:

```toml
[mcp_servers.calq]
command = "calq"
args = ["mcp"]
```

**Claude Desktop**, in `claude_desktop_config.json`:

```json
{ "mcpServers": { "calq": { "command": "/full/path/to/calq", "args": ["mcp"] } } }
```

The server exposes three tools: `eval(query)`, `explain(topic?)` and `sources()`. Their descriptions take about 300 tokens of context in total.

## What an answer looks like

```console
$ calq eval "100 USD -> UAH @ 2026-03-01"
```
```json
{
  "ok": true,
  "value": "4320.81 UAH",
  "text": "4,320.81 UAH",
  "type": "money",
  "trace": ["100 USD × 43.2081 = 4320.81 UAH (NBU 2026-03-01)"],
  "assumptions": [],
  "warnings": [],
  "sources": ["NBU official rate (bank.gov.ua): USD 2026-03-01"]
}
```

An error tells the agent what to do next:

```json
{
  "ok": false,
  "error": "2026-03-29 03:30 does not exist in Europe/Kyiv (clocks jump forward from UTC+02:00 to UTC+03:00)",
  "hint": "pick one of the instants below, or write the time with an explicit offset",
  "suggestions": ["2026-03-29T02:30:00+02:00[Europe/Kyiv]", "2026-03-29T04:30:00+03:00[Europe/Kyiv]"]
}
```

Several lines in one query give several answers. A failing line doesn't stop the others.

## The language

`calq explain` prints the cheat sheet below, and `calq explain <topic>` covers time, dates, workdays, money, units and syntax. Every example line is evaluated by the test suite, so the reference can't drift from the engine.

```text
Time zones (cities, IANA names, UTC; a time without a zone is an error):
  18:30 Kyiv -> New York on 2026-03-29        → 11:30 America/New_York
  2026-03-29T01:30Z -> London                 → 02:30 Europe/London
  2026-03-30 09:00 Kyiv - 2026-03-29 09:00 London → 22 h
Dates (calendar-aware; a clamped month end comes with a warning):
  2026-01-31 + 1 month                        → 2026-02-28
  2026-12-25 - 2026-10-08                     → 78 days
  weekday(2026-12-25)                         → Friday
Working days (UA = law in force: under martial law only weekends are off;
UA_CAL = peacetime holiday calendar; other country codes = weekends only):
  workdays(UA, 2026-12-20..2027-01-10)        → 15
  workdays(UA_CAL, 2026-12-20..2027-01-10)    → 13
  add_workdays(UA, 2026-12-24, 5)             → 2026-12-31
Money (official rates: NBU for UAH pairs, ECB otherwise; @ date, via nbu|ecb):
  100 USD -> UAH @ 2026-03-01                 → 4,320.81 UAH
  100 EUR -> PLN @ 2026-03-01 via ecb         → 422.43 PLN
  12.50 UAH/kg -> USD/kg @ 2026-03-01         → 0.29 USD/kg
Units (exact decimals, data rates, temperatures):
  150 km / 2 h -> mph                         → 46.6 mph
  1.5 GB / 20 Mbps -> min                     → 10 min
  72 degF -> degC                             → 22.22 °C
Numbers:
  1500 + 20%                                  → 1800
  let rate = 43.2081; 100 * rate              → 4320.81
```

## Principles

- **No silent guesses.** A time without a zone is an error, not "probably UTC". `EST` is refused because it is ambiguous. A local time that happens twice gives both instants. `1,500.50` is rejected rather than read in one locale. When calq does assume something (latest rate, today's date, lower-case `usd`), the assumption is stated in the answer.
- **Exact decimals.** There are no floats anywhere: `0.1 + 0.2` is `0.3`, money is exact, and unit factors are exact rationals.
- **Every answer is checkable.** The trace shows the steps, and the sources name the data and its date.
- **Small surface.** There are three tools and one language, instead of a tool per operation.
- **Fast and local.** Startup takes about 5 ms. Only exchange rates touch the network, and they are cached on disk.

## Data and caveats

- **Time zones:** the IANA tz database is built into the binary. `calq sources` shows its version.
- **Ukrainian working days:** `UA` follows the law in force. Since 2022-02-24, martial law (Law 2136-IX, art. 6) suspends the public holidays of Labour Code art. 73 and the weekend-transfer rule, so only Saturdays and Sundays are days off. The holiday data was last checked on **2026-12-15**. Dates after that carry a warning that martial law is assumed to continue. `UA_CAL` applies the peacetime calendar. Any other ISO country code means weekends only, and calq says so.
- **Exchange rates:** pairs with UAH use the official [NBU](https://bank.gov.ua) rate. Other pairs use [ECB](https://data-api.ecb.europa.eu) reference rates when the ECB publishes both currencies, and a cross through UAH otherwise. Rates for past dates are cached forever in `~/.cache/calq/rates.json` (or `$XDG_CACHE_HOME`). With `--offline` or no network, cached rates are used, and an older rate comes with a warning.
- calq is not legal or financial advice. It shows its sources so that you can check them.

## Development

```sh
cargo test                         # unit, CLI and MCP tests (network tests are #[ignore])
cargo test -- --ignored            # also hit the live NBU and ECB APIs
python3 bench/run.py --verify-truth
python3 bench/run.py --runs 3      # needs the claude CLI; see bench/README.md
```

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
