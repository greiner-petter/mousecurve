use clap::CommandFactory;
use clap_complete::Shell;
use std::io;

pub fn run<C: CommandFactory>(shell: Shell) -> anyhow::Result<()> {
    clap_complete::generate(shell, &mut C::command(), "mousecurvectl", &mut io::stdout());
    Ok(())
}
