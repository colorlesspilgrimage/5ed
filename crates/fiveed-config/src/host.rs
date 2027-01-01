//! Flatpak host-escape policy shared by the build, terminal and git agents.
//!
//! Inside a Flatpak sandbox a child command runs on the host only when the
//! caller opted in explicitly (`FIVEED_HOST_COMMANDS=1`); otherwise it stays in
//! the sandbox. Callers build their own argv on top of [`prefix`] because the
//! working directory, environment and program differ per caller.

use std::ffi::{OsStr, OsString};
use std::path::Path;

/// Environment variable that opts in to running commands on the host.
pub const FLAG: &str = "FIVEED_HOST_COMMANDS";

/// True when this process runs inside a Flatpak sandbox.
pub fn in_flatpak() -> bool {
    std::env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists()
}

/// Host execution is opt-in only inside Flatpak: both the Flatpak marker
/// (`flatpak_id`/`flatpak_info`) and an explicit `FIVEED_HOST_COMMANDS=1` are
/// required. Without the opt-in, or with any other value, it stays off.
pub fn host_mode(flag: Option<&OsStr>, flatpak_id: bool, flatpak_info: bool) -> bool {
    (flatpak_id || flatpak_info) && flag == Some(OsStr::new("1"))
}

/// Probe the environment and return whether child commands should run on the
/// host through `flatpak-spawn --host`.
pub fn detect() -> bool {
    host_mode(
        std::env::var_os(FLAG).as_deref(),
        std::env::var_os("FLATPAK_ID").is_some(),
        Path::new("/.flatpak-info").exists(),
    )
}

/// The fixed `flatpak-spawn --host --watch-bus` prefix that escapes the
/// sandbox. Callers append their own `--env=` or `--directory=` arguments and
/// the `--` separator before the program.
pub fn prefix() -> [&'static str; 3] {
    ["flatpak-spawn", "--host", "--watch-bus"]
}

/// The `flatpak-spawn --env=NAME=VALUE` argument for one variable.
pub fn env_arg(name: &OsStr, value: &OsStr) -> OsString {
    let mut arg = OsString::from("--env=");
    arg.push(name);
    arg.push("=");
    arg.push(value);
    arg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_mode_requires_flatpak_and_explicit_opt_in() {
        let one = Some(OsStr::new("1"));
        assert!(host_mode(one, true, false));
        assert!(host_mode(one, false, true));
        assert!(!host_mode(one, false, false));
        assert!(!host_mode(None, true, true));
        assert!(!host_mode(Some(OsStr::new("0")), true, true));
        assert!(!host_mode(Some(OsStr::new("yes")), true, true));
    }

    #[test]
    fn prefix_and_env_arg_match_flatpak_spawn() {
        assert_eq!(prefix(), ["flatpak-spawn", "--host", "--watch-bus"]);
        assert_eq!(
            env_arg(OsStr::new("GIT_PAGER"), OsStr::new("cat")),
            OsString::from("--env=GIT_PAGER=cat")
        );
    }
}
