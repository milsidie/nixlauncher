use clap::Parser;
use nixlauncher::{pipeline, platform};
use std::path::PathBuf;
#[derive(Parser, Debug)]
#[command(
    name = "clilauncher",
    version = "0.2.0",
    about = "Console launcher for Minecraft 26.3 (Horizon, Linux)"
)]
struct Cli {
    #[arg(long, value_name = "NICK")]
    nickname: String,
    #[arg(long, value_name = "FILE")]
    skin: Option<PathBuf>,
    #[arg(long, default_value_t = 854, value_name = "PX")]
    width: u32,
    #[arg(long, default_value_t = 480, value_name = "PX")]
    height: u32,
    #[arg(long, value_name = "DIR")]
    game_dir: Option<PathBuf>,
    #[arg(long)]
    check: bool,
    #[arg(long)]
    prepare_only: bool,
}
fn main() {
    let cli = Cli::parse();
    platform::clear_console();
    let options = pipeline::Options {
        nickname: cli.nickname,
        skin: cli.skin,
        width: cli.width,
        height: cli.height,
        game_dir: cli.game_dir,
        check: cli.check,
        prepare_only: cli.prepare_only,
        detached: false,
        msa_session: None,
    };
    if let Err(err) = pipeline::run(&options) {
        println!();
        println!("[ERROR] {err:#}");
        std::process::exit(1);
    }
}
