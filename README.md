# calq

**An exact calculator for AI agents: time zones, dates, working days, money on a date, deposits and loans, units, and scientific math up to differential equations.**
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

$ calq -t eval "ode(y'' = -sin(y), y(0) = 1, y'(0) = 0, y(5))"
≈ -0.023951285

$ calq -t eval "2026-03-29 03:30 Kyiv"
error: 2026-03-29 03:30 does not exist in Europe/Kyiv (clocks jump forward from UTC+02:00 to UTC+03:00) …
```

## Why

Language models are good at reasoning and unreliable at the parts of real-world arithmetic that depend on data: tz rules, daylight-saving edges, month ends, a country's working-day law, an official exchange rate on a given day. Without a tool, a model either guesses or writes a throwaway script. A script costs tokens and turns, and still depends on whether the model remembered the rule.

calq gives the model a tiny language for exactly these questions. Every answer says how it was computed and what was assumed, and calq never fills a gap silently.

## Benchmark

60 real-world questions, 3 runs each, asked to Claude Sonnet 5.5 through `claude -p` with a clean context. Every answer is checked against an independent computation ([bench/](bench/)).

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

**Science (16 more tasks, 2026-12-17):** function values to many digits, integrals, a root, four ODE values and two solution checks, same setup.

| | no tools | Python | calq |
|---|---|---|---|
| accuracy | 98% | 100% | **100%** |
| median tokens | 1.8k | 6.4k | **4.6k** |
| median time | 8.6 s | 6.0 s | 7.1 s |
| total cost, 48 runs | $0.71 | $0.33 | $0.42 |

The model alone is already good at this: its one miss was a nonlinear pendulum, off in the fourth digit (it did hedge). Here calq doesn't win on accuracy, and it isn't faster either (time varies run to run). It uses about a quarter fewer tokens than Python, and every number comes with its error bound. Full results: [bench/results/summary-2026-12-17.md](bench/results/summary-2026-12-17.md).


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

The server exposes three tools: `eval(query)`, `explain(topic?)` and `sources()`. Their descriptions take about 360 tokens of context in total.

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

`calq explain` prints the cheat sheet below, and `calq explain <topic>` covers time, dates, workdays, money, finance, units, math, calculus and syntax. Every example line is evaluated by the test suite, so the reference can't drift from the engine.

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
Deposits and loans (rates with %, terms with a unit; conventions stated):
  interest(5000 EUR, 4%, 180 days)            → 98.63 EUR
  annuity(100000 USD, 12%, 12)                → 8,884.88 USD
Units (exact decimals, data rates, temperatures):
  150 km / 2 h -> mph                         → 46.6 mph
  1.5 GB / 20 Mbps -> min                     → 10 min
  72 degF -> degC                             → 22.22 °C
Math (exact when possible; otherwise ≈ with the estimated error stated):
  sqrt(2) * sin(30 deg)                       → 0.707106781186
  integral(e^(-x), x, 0, inf)                 → 1
  ode(y' = -2*y, y(0) = 1, y(3))              → 0.002478752
Numbers:
  1500 + 20%                                  → 1800
  let rate = 43.2081; 100 * rate              → 4320.81
```

## Deposits and loans

`calq explain finance` gives the full reference. Six functions cover the common cases:

| Function | What it returns |
|---|---|
| `interest(amount, rate, term[, basis])` | simple interest, no capitalisation |
| `compound(amount, rate, term, n)` | interest when it is added to the deposit `n` times a year |
| `after_tax(amount, tax1, tax2, ...)` | the amount after taxes charged on the same base (rates add up) |
| `annuity(amount, annual_rate, months)` | equal monthly loan payment |
| `diff_payment(amount, annual_rate, months, k)` | the k-th payment when the principal is repaid in equal parts |
| `flat_payment(amount, monthly_fee, months)` | `amount / months + amount × fee`: instalment plans and consumer loans with a monthly fee on the original amount |

Conventions:

- Rates are written with `%`. A plain `4.5` is refused as ambiguous, and `0.045` is read as 4.5%.
- The term is `N days`, `N months`, `N years`, or a date range `a..b`. Days count as days/365 by default. Months count as months/12. A date range uses actual/actual: the days in each calendar year over 365 or 366, with the last day excluded.
- Amounts keep their currency. Nothing is rounded until the result is shown, so an overpayment computed as `payment × months − amount` is exact.
- Every answer states its convention in `assumptions`, and the steps in `trace`.

### Your own values

calq has no country's taxes, bank rates or product rules built in. You pass them as arguments, so the same functions work for any bank or country.

Name your values once with `let` and reuse them on the following lines of the same query:

```console
$ calq -t eval "let tax = 20%; let rate = 4%; after_tax(interest(5000 EUR, rate, 180 days), tax)"
0.2
0.04
78.90 EUR
```

Several taxes on the same interest are passed separately. calq adds them up instead of applying them one after another:

```console
$ calq -t eval "after_tax(interest(5000 EUR, 4%, 180 days), 15%, 5%)"
78.90 EUR
```

A different day-count basis goes in as the fourth argument of `interest`, either 360, 365 or 366:

```console
$ calq -t eval "interest(36000 USD, 10%, 90 days, 360)"
900.00 USD
```

Loan overpayment and the total repaid:

```console
$ calq -t eval "flat_payment(3000 EUR, 2.5%, 12) * 12 - 3000 EUR"
900.00 EUR
$ calq -t eval "annuity(100000 USD, 12%, 12) * 12"
106,618.55 USD
```

calq does not store values between calls. To make an agent use your numbers, put them in its instructions, for example:

```text
Deposit income is taxed at 15% + 5% of the interest: after_tax(interest(...), 15%, 5%).
Our instalment plan charges 2.5% a month on the original amount: flat_payment(amount, 2.5%, months).
Take rates only from our documents; if a rate is a range, compute both ends.
```

## Scientific math and differential equations

`calq explain math` and `calq explain calculus` give the full reference.

| | |
|---|---|
| functions | `sqrt`, `cbrt`, `root(x, n)`, `exp`, `ln`, `log10`, `log2`, `log(x, base)`, `sin` … `atanh`, `atan2`, `abs`, `floor`, `ceil`, `mod`, `n!`, `binom`, `perm`; constants `pi`, `e` |
| angles | `30 deg` or `0.5 rad`; a plain number in `sin` is read as radians, and the answer says so |
| derivatives | `diff(x^x, x, 1.7)`, up to 4th order |
| integrals | `integral(sin(x)/x, x, 0, 10)`; bounds may be `inf` |
| roots | `solve(e^x = 3*x, x)` finds the roots where the curve crosses zero, scanning 20,001 points of a range |
| ODEs | `ode(y' = y*(1 - y), y(0) = 0.1, y(3))`, higher orders, systems, and tables `y(0..2 by 0.5)` |
| checking a solution | `check(y = C1*sin(x) + C2*cos(x), y'' = -y, y(0) = 2, y'(0) = 3)` → `true` |

Results stay exact when they can: `sqrt(16)` is `4`, `10!` is `3628800`, `binom(30, 13)` is `119759850`. Anything else is computed in 64-bit floating point. The answer is marked `≈`, states its estimated error, and shows only the digits that error supports:

```console
$ calq eval "integral(sin(x)/x, x, 0, 10)"
```
```json
{
  "ok": true,
  "value": "1.6583475942189",
  "text": "≈ 1.6583475942189",
  "type": "number",
  "trace": ["adaptive Gauss–Kronrod (7/15 points), 4 intervals, estimated error ±1e-14"],
  "assumptions": ["approximate (64-bit floating point): estimated error ±1e-14"],
  ...
}
```

What calq refuses rather than guesses:

- `tan(pi/2)` is a pole, `ln(-1)` is outside the domain, and `log(100)` is ambiguous (ln or log10?). All three are errors with a hint.
- `sqrt(2)*sqrt(2) - 2` gives `≈ 0 (±2e-15)` with a warning about cancellation, not `4.4e-16`.
- A solution that blows up (`y' = y^2, y(0) = 1` near t = 1) or a stiff problem is an error that says so.
- There is no symbolic algebra: calq won't derive `y = C·e^(-2x)` for you. Derive it yourself (or let the model do it), then `check` it.
- `2x` is not `2*x`. calq has no implied multiplication, because `2t` already means 2 tonnes.

## Principles

- **No silent guesses.** A time without a zone is an error, not "probably UTC". `EST` is refused because it is ambiguous. A local time that happens twice gives both instants. `1,500.50` is rejected rather than read in one locale. When calq does assume something (latest rate, today's date, lower-case `usd`), the assumption is stated in the answer.
- **Exact decimals.** `0.1 + 0.2` is `0.3`, money is exact, and unit factors are exact rationals. Floating point is used only where no exact answer exists (`sqrt(2)`, integrals, ODEs), and then the answer says `≈` and gives its error.
- **Every answer is checkable.** The trace shows the steps, and the sources name the data and its date.
- **Small surface.** There are three tools and one language, instead of a tool per operation.
- **Fast and local.** Startup takes about 5 ms. Only exchange rates touch the network, and they are cached on disk.

## Data and caveats

- **Time zones:** the IANA tz database is built into the binary. `calq sources` shows its version.
- **Ukrainian working days:** `UA` follows the law in force. Since 2022-02-24, martial law (Law 2136-IX, art. 6) suspends the public holidays of Labour Code art. 73 and the weekend-transfer rule, so only Saturdays and Sundays are days off. The holiday data was last checked on **2026-12-15**. Dates after that carry a warning that martial law is assumed to continue. `UA_CAL` applies the peacetime calendar. Any other ISO country code means weekends only, and calq says so.
- **Exchange rates:** pairs with UAH use the official [NBU](https://bank.gov.ua) rate. Other pairs use [ECB](https://data-api.ecb.europa.eu) reference rates when the ECB publishes both currencies, and a cross through UAH otherwise. Rates for past dates are cached forever in `~/.cache/calq/rates.json` (or `$XDG_CACHE_HOME`). With `--offline` or no network, cached rates are used, and an older rate comes with a warning.
- **Deposits and loans:** the functions follow textbook formulas. A real product can differ: day counts, payment dates, fees, early repayment. The result is an estimate, so check the product's contract for exact terms.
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
