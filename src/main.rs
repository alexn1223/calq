use calq::Ctx;
use calq::answer::Answer;
use calq::rates::{HttpRates, default_cache_path};
use clap::{Parser, Subcommand};
use std::io::Read;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "calq",
    version,
    about = "Exact real-world calculator for AI agents: time zones, dates, working days, money, units"
)]
struct Cli {
    /// Pretend the current time is this RFC 3339 instant (for reproducible runs).
    #[arg(long, global = true)]
    now: Option<String>,
    /// Never touch the network; rates come from the local cache only.
    #[arg(long, global = true)]
    offline: bool,
    /// Print one readable line per answer instead of JSON.
    #[arg(long, short, global = true)]
    text: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Evaluate a query (use - to read it from stdin).
    Eval {
        #[arg(allow_hyphen_values = true)]
        query: String,
    },
    /// Print the language reference: a cheat sheet, or one topic
    /// (time, dates, workdays, money, units, syntax).
    Explain { topic: Option<String> },
    /// Print data versions, holiday rules and the rate cache as JSON.
    Sources,
    /// Run as an MCP server on stdin/stdout (for Claude Code, Codex, Claude Desktop).
    Mcp,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let now = match &cli.now {
        Some(s) => match s.parse::<jiff::Timestamp>() {
            Ok(t) => t,
            Err(e) => {
                eprintln!("calq: invalid --now '{s}': {e}");
                return ExitCode::from(2);
            }
        },
        None => jiff::Timestamp::now(),
    };
    let local_zone = jiff::tz::TimeZone::system();
    let local_zone_name = local_zone.iana_name().unwrap_or("UTC").to_string();
    let rates = HttpRates::new(default_cache_path(), cli.offline);
    let ctx = Ctx {
        now,
        local_zone,
        local_zone_name,
        rates: &rates,
    };

    match cli.command {
        Command::Eval { query } => {
            let query = if query == "-" {
                let mut s = String::new();
                if std::io::stdin().read_to_string(&mut s).is_err() {
                    eprintln!("calq: could not read stdin");
                    return ExitCode::from(2);
                }
                s
            } else {
                query
            };
            let answers = calq::eval_query(&query, &ctx);
            print_answers(&answers, cli.text)
        }
        Command::Explain { topic } => match calq::explain::text(topic.as_deref()) {
            Ok(doc) => {
                println!("{doc}");
                ExitCode::SUCCESS
            }
            Err(e) => print_answers(&[Answer::err(e)], cli.text),
        },
        Command::Mcp => {
            let server = calq::mcp::Server {
                fixed_now: cli.now.as_ref().map(|_| now),
                rates: &rates,
            };
            match server.serve(std::io::stdin().lock(), std::io::stdout().lock()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("calq mcp: {e}");
                    ExitCode::from(1)
                }
            }
        }
        Command::Sources => {
            let report = calq::explain::sources_json(&rates);
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            ExitCode::SUCCESS
        }
    }
}

fn print_answers(answers: &[Answer], text: bool) -> ExitCode {
    if answers.is_empty() {
        eprintln!("calq: empty query (try: calq eval \"18:30 Kyiv -> UTC\")");
        return ExitCode::from(2);
    }
    if text {
        for a in answers {
            println!("{}", a.text_line());
        }
    } else if answers.len() == 1 {
        println!("{}", serde_json::to_string(&answers[0]).unwrap());
    } else {
        println!("{}", serde_json::to_string(answers).unwrap());
    }
    if answers.iter().all(Answer::is_ok) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
