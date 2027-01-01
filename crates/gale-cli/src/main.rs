//! `gale` CLI entry point — parse args, run the top-level Op,
//! render output, exit with the right code.

use std::io::IsTerminal;
use std::process::ExitCode;

use clap::Parser;

use gale::cli::args::Args;
use gale::cli::op::Op;
use gale::cli::ui;

#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();

    ui::set_plain(args.plain);
    if args.plain || !std::io::stdout().is_terminal() {
        owo_colors::set_override(false);
    }

    match args.command.run(()).await {
        Ok(output) => {
            if args.plain {
                // `--plain` → machine-readable JSON. Skip unit-shaped
                // outputs (action ops with nothing meaningful to
                // emit) so consumers don't have to special-case
                // empty bodies.
                let json =
                    serde_json::to_string_pretty(&output).expect("OpOutput serialize never fails");
                if json != "null" && json != "{}" {
                    println!("{json}");
                }
            } else {
                let rendered = output.to_string();
                print!("{rendered}");
                if !rendered.ends_with('\n') {
                    println!();
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui::format_error(&e));
            ExitCode::from(1)
        }
    }
}
