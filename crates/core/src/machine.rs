//! This Mac's own: where its task folders and its clones are, the shell whose environment its
//! hooks get and its default hooks (decisions.md §5, §11). Never in a vault: a vault is shared,
//! these are per machine.

use std::path::{Path, PathBuf};

use crate::task_folder;

/// Where this machine keeps what is its own: task folders, and where its clones are.
#[derive(Clone, Debug)]
pub struct Machine {
    /// Task folders: `OYEZ_WORK`, or `work/` in the vault.
    pub work: PathBuf,
    /// The clones this machine knows (`repos.json`).
    pub clones: PathBuf,
    /// The shell whose environment hooks are given, so a hook has your PATH: your login shell.
    /// `None`, oyez's own. Hooks run in `shell::ZSH` whatever it is.
    pub login_shell: Option<PathBuf>,
    /// The app's default hooks (`hooks.yml` in oyez's folder).
    pub hook_defaults: PathBuf,
    /// The ports each task holds on this Mac, whatever its vault (`ports.json` in oyez's folder).
    pub ports: PathBuf,
    /// Where clones are found without being linked: your home folder.
    pub found_in: Option<PathBuf>,
}

/// Your login shell and what it is given before a command (`-l -c`), so the command has your
/// `PATH`: what Homebrew runs in when oyez updates.
pub fn login_shell() -> Vec<String> {
    vec![your_shell().to_string_lossy().into_owned(), "-l".into(), "-c".into()]
}

/// Your login shell (`SHELL`), else macOS's default.
pub fn your_shell() -> PathBuf {
    std::env::var_os("SHELL").filter(|shell| !shell.is_empty()).map_or_else(|| "/bin/zsh".into(), PathBuf::from)
}

impl Machine {
    /// This machine's, for the vault at `vault`.
    pub fn here(vault: &Path) -> Machine {
        let home = std::env::home_dir();
        let work = task_folder::work_root(vault, std::env::var("OYEZ_WORK").ok().as_deref(), home.as_deref());
        // With no home folder, the vault's own state folder: never a path relative to wherever
        // the app was started.
        let support = match &home {
            Some(home) => crate::settings::support_dir(home),
            None => vault.join(crate::state::STATE_DIR),
        };
        Machine {
            work,
            clones: support.join("repos.json"),
            login_shell: Some(your_shell()),
            hook_defaults: support.join("hooks.yml"),
            ports: support.join("ports.json"),
            found_in: home,
        }
    }
}
