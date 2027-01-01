//! kanithanj-mcp: MCP server over the kanithanj core.
//!   kanithanj-mcp --db <path>                         (stdio, newline-delimited JSON-RPC)
//!   kanithanj-mcp --db <path> --http 127.0.0.1:<port> (Streamable HTTP at /mcp, AG-UI SSE at /agui; local only)
//! No tool submits an application.
use kanithanj_app::{bundled, store::Store, CHARTS};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let db = get("--db").or_else(|| std::env::var("KANITHANJ_STATE_DB").ok()).unwrap_or_else(|| {
        eprintln!("usage: kanithanj-mcp --db <path> [--http 127.0.0.1:<port>]");
        std::process::exit(2)
    });
    let charts = CHARTS.iter().map(|(id, _)| bundled(id)).collect::<Result<Vec<_>, _>>().unwrap();
    let mut st = Store::open(Path::new(&db), "laptop-1", charts).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    let r = match get("--http") {
        Some(addr) => {
            kanithanj_app::mcp::serve_http(&mut st, &addr, |a| eprintln!("kanithanj-mcp listening on http://{a}/mcp"))
        }
        None => kanithanj_app::mcp::serve_stdio(&mut st, std::io::stdin().lock(), std::io::stdout().lock()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
