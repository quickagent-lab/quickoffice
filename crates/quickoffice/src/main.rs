mod cli;
mod dispatch;
mod js_vm;
mod mcp;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = cli::run_cli(args) {
        eprintln!("quickoffice error: {err:#}");
        std::process::exit(1);
    }
}
