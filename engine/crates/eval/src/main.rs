//! kanithanj-eval: `--write` regenerates eval/postings.jsonl + eval/scoreboard.json; `--check FILE` compares.
use kanithanj_eval::{check, generate, scoreboard, Scoreboard};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ps = generate();
    let sb = scoreboard(&ps);
    match args.first().map(String::as_str) {
        Some("--write") => {
            let dir = Path::new(args.get(1).map_or("eval", String::as_str));
            let lines: Vec<String> = ps.iter().map(|p| serde_json::to_string(p).expect("json")).collect();
            std::fs::write(dir.join("postings.jsonl"), lines.join("\n") + "\n").expect("write postings");
            std::fs::write(dir.join("scoreboard.json"), serde_json::to_string_pretty(&sb).expect("json") + "\n")
                .expect("write scoreboard");
        }
        Some("--check") => {
            let path = args.get(1).map_or("eval/scoreboard.json", String::as_str);
            let base: Scoreboard = serde_json::from_str(&std::fs::read_to_string(path).expect("read scoreboard"))
                .expect("parse scoreboard");
            if let Err(e) = check(&base, &sb) {
                eprintln!("eval regressed:\n{e}");
                std::process::exit(1);
            }
            println!("eval ok: no metric below {path}");
        }
        _ => println!("{}", serde_json::to_string_pretty(&sb).expect("json")),
    }
}
