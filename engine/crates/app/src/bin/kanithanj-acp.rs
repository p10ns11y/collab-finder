//! kanithanj-acp: ACP agent over the kanithanj core (stdio).  kanithanj-acp --db <path>
//! Prompts are slash commands, `/<operation> {json args}`. Nothing submits an application.
use kanithanj_app::{bundled, store::Store, CHARTS};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let db = args
        .iter()
        .position(|a| a == "--db")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .or_else(|| std::env::var("KANITHANJ_STATE_DB").ok())
        .unwrap_or_else(|| {
            eprintln!("usage: kanithanj-acp --db <path>");
            std::process::exit(2)
        });
    let charts = CHARTS.iter().map(|(id, _)| bundled(id)).collect::<Result<Vec<_>, _>>().unwrap();
    let mut st = Store::open(Path::new(&db), "laptop-1", charts).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    if let Err(e) = kanithanj_app::acp::serve_stdio(&mut st, std::io::stdin().lock(), std::io::stdout().lock()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
