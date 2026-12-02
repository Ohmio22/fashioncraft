//! `fashioncraft-pipeline`: 2D sewing patterns to 3D garments without a window, on the CPU.
//!
//! `fashioncraft-pipeline mcp` serves the Model Context Protocol over stdin and stdout; every
//! tool is also callable once from the command line (`fashioncraft-pipeline call <tool> <json>`)
//! for scripts and batch jobs. See `fashioncraft::pipeline` and `docs/pipeline-mcp.md`.
use std::process::ExitCode;

const HELP: &str = "\
fashioncraft-pipeline: 2D sewing patterns to 3D garments, headless, on the CPU

Usage:
  fashioncraft-pipeline mcp                  Serve MCP over stdin and stdout.
  fashioncraft-pipeline tools                List the tools, as JSON.
  fashioncraft-pipeline call <tool> <json>   Run one tool with JSON arguments ('-' reads stdin).
  fashioncraft-pipeline --version

An MCP client entry, for example in Claude Desktop or Claude Code:
  {\"mcpServers\": {\"fashioncraft-pipeline\": {\"command\": \"/path/to/fashioncraft-pipeline\", \"args\": [\"mcp\"]}}}
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mcp") => {
            let stdin = std::io::stdin();
            fashioncraft::pipeline::serve_mcp(stdin.lock(), std::io::stdout().lock());
            ExitCode::SUCCESS
        }
        Some("tools") => {
            let tools: Vec<serde_json::Value> = fashioncraft::pipeline::tools()
                .iter()
                .map(|t| serde_json::json!({"name": t.name, "description": t.description, "inputSchema": t.input_schema}))
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&tools).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Some("call") => {
            let Some(tool) = args.get(1) else {
                eprintln!("fashioncraft-pipeline: call needs a tool name\n\n{HELP}");
                return ExitCode::from(2);
            };
            let text = match args.get(2).map(String::as_str) {
                None => "{}".to_string(),
                Some("-") => {
                    let mut s = String::new();
                    if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut s) {
                        eprintln!("fashioncraft-pipeline: {e}");
                        return ExitCode::FAILURE;
                    }
                    s
                }
                Some(json) => json.to_string(),
            };
            let arguments: serde_json::Value = match serde_json::from_str(&text) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("fashioncraft-pipeline: arguments are not JSON: {e}");
                    return ExitCode::from(2);
                }
            };
            match fashioncraft::pipeline::call(tool, &arguments) {
                Ok(value) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&value).unwrap_or_default()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("fashioncraft-pipeline: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("--version" | "-V") => {
            println!("fashioncraft-pipeline {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        None | Some("--help" | "-h" | "help") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("fashioncraft-pipeline: unknown command '{other}'\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}
