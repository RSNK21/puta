use clap::Parser;

/// Puta command-line tools: convert publications and legacy-font text.
#[derive(Parser)]
#[command(name = "puta", version)]
struct Cli {}

fn main() {
    env_logger::init();
    let _cli = Cli::parse();
    println!("puta {}", env!("CARGO_PKG_VERSION"));
}
