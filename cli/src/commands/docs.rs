use clap::CommandFactory;
use clap_complete::Shell;
use std::io;
use std::path::Path;

pub fn completions<C: CommandFactory>(shell: Shell) -> anyhow::Result<()> {
    clap_complete::generate(shell, &mut C::command(), "mousecurvectl", &mut io::stdout());
    Ok(())
}

pub fn manual<C: CommandFactory>(directory: &Path) -> anyhow::Result<()> {
    Ok(clap_mangen::generate_to(C::command(), directory)?)
}
