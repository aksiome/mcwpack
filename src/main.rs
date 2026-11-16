mod cli;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use anyhow::Result;
use clap::Parser;
use log::LevelFilter;
use mcwpack::{Config, DirOutput, Packager, ZipOutput};

const DEFAULT_CONFIG: &str = "mcwpack.yaml";

#[derive(Parser)]
#[clap(
    name = "Minecraft World Packager",
    version = clap::crate_version!(),
    author = "Aksiome",
)]
pub struct Opts {
    #[clap(value_name = "WORLD_PATH")]
    world: Option<PathBuf>,
    /// Set the output zip
    #[arg(short, value_name = "ZIP_PATH", conflicts_with = "dir")]
    zip: Option<PathBuf>,
    /// Set the output directory
    #[arg(short, value_name = "DIR_PATH", conflicts_with = "zip")]
    dir: Option<PathBuf>,
    /// Use the given config file
    #[arg(short, value_name = "CONFIG_FILE")]
    config: Option<PathBuf>,
    /// Show debug trace
    #[arg(short, long, conflicts_with = "quiet")]
    verbose: bool,
    /// Silence warning
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,
    /// Force colorization
    #[arg(long)]
    colors: bool,
    /// Ignore prompts
    #[arg(long)]
    noprompt: bool,
}

#[derive(Clone, Copy)]
enum OutputKind {
    Zip,
    Dir,
}

fn main() -> ExitCode {
    let opts = Opts::parse();

    if opts.colors {
        console::set_colors_enabled(true);
        console::set_colors_enabled_stderr(true);
    }

    cli::init_logger(match (opts.verbose, opts.quiet) {
        (true, _) => LevelFilter::Trace,
        (_, true) => LevelFilter::Error,
        _ => LevelFilter::Warn,
    });

    match run(opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            log::error!("{err:#}");
            ExitCode::FAILURE
        },
    }
}

fn run(opts: Opts) -> Result<()> {
    let world = match &opts.world {
        Some(path) => cli::canonicalize(path).map_err(|err| anyhow::anyhow!("the world path is not valid ({err})"))?,
        None if opts.noprompt => anyhow::bail!("a world path must be provided when noprompt is enabled"),
        None => cli::canonicalize(&cli::enter_path("Please enter the world path: ", true))?,
    };

    let config_path = opts.config.clone().unwrap_or_else(|| world.join(DEFAULT_CONFIG));
    let Some(config) = cli::load_config(&config_path, opts.noprompt) else {
        anyhow::bail!("no valid config file");
    };

    let (kind, target) = match (opts.dir, opts.zip) {
        (Some(path), _) => (OutputKind::Dir, path),
        (_, Some(path)) => (OutputKind::Zip, path.with_extension("zip")),
        _ if opts.noprompt => anyhow::bail!("a target path must be provided when noprompt is enabled (use either -z or -d)"),
        _ => (OutputKind::Zip, cli::enter_path("Please enter the zip output path: ", false).with_extension("zip")),
    };

    // with noprompt an existing output is overwritten (same as the default answer)
    let proceed = !target.exists() || opts.noprompt || match kind {
        OutputKind::Dir => cli::confirm("The output directory already exists, do you want to continue?", true),
        OutputKind::Zip => cli::confirm("The output zip file already exists, do you want to replace it?", true),
    };
    if !proceed {
        return Ok(());
    }

    package(config, world, kind, &std::path::absolute(&target)?)
}

fn package(config: Config, world: PathBuf, kind: OutputKind, target: &Path) -> Result<()> {
    let time = Instant::now();
    cli::print_start(&world);

    match kind {
        OutputKind::Dir => Packager::new(config, world, DirOutput::new(target)).with_progress().run()?,
        OutputKind::Zip => Packager::new(config, world, ZipOutput::create(target)?).with_progress().run()?,
    }

    cli::print_finish(target, &time.elapsed());
    Ok(())
}
