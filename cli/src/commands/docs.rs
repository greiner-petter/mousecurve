use clap::CommandFactory;
use clap_complete::Shell;
use std::fs::{self, File};
use std::io;
use std::path::Path;

const NAME: &str = "mousecurvectl";

pub fn completions<C: CommandFactory>(shell: Shell) -> anyhow::Result<()> {
    clap_complete::generate(shell, &mut C::command(), NAME, &mut io::stdout());
    Ok(())
}

/// Completions and man pages where shells and man look for them, under a share directory like /usr/share.
pub fn share<C: CommandFactory>(share: &Path) -> anyhow::Result<()> {
    let completions = [
        (Shell::Bash, "bash-completion/completions/mousecurvectl"),
        (Shell::Zsh, "zsh/site-functions/_mousecurvectl"),
        (Shell::Fish, "fish/vendor_completions.d/mousecurvectl.fish"),
    ];
    for (shell, file) in completions {
        let path = share.join(file);
        fs::create_dir_all(path.parent().unwrap_or(share))?;
        clap_complete::generate(shell, &mut C::command(), NAME, &mut File::create(path)?);
    }
    let manual = share.join("man/man1");
    fs::create_dir_all(&manual)?;
    Ok(clap_mangen::generate_to(C::command(), manual)?)
}
