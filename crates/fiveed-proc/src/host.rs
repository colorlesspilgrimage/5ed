//! Flatpak host-command escape policy shared by project builds, agents and git.
//!
//! Inside a Flatpak sandbox a child runs in the sandbox unless the user
//! explicitly opts in with `FIVEED_HOST_COMMANDS=1`; then commands are wrapped
//! in `flatpak-spawn --host`. The pure policy helpers take their inputs so
//! callers and tests can reason about the truth table without touching the
//! process environment.
use std::{
    env,
    ffi::{OsStr, OsString},
    path::Path,
    process::Command,
};

/// Environment variable that opts in to running commands on the Flatpak host.
pub const FLAG: &str = "FIVEED_HOST_COMMANDS";

/// Whether this process is running inside a Flatpak sandbox.
pub fn in_flatpak() -> bool {
    env::var_os("FLATPAK_ID").is_some() || Path::new("/.flatpak-info").exists()
}

/// Host execution is opt-in only inside Flatpak: both the Flatpak marker
/// (`flatpak_id`/`flatpak_info`) and an explicit `FIVEED_HOST_COMMANDS=1` are
/// required. Without the opt-in, or with any other value, it stays off.
pub fn host_mode(flag: Option<&OsStr>, flatpak_id: bool, flatpak_info: bool) -> bool {
    (flatpak_id || flatpak_info) && flag == Some(OsStr::new("1"))
}

/// [`host_mode`] evaluated against the current process environment.
pub fn current_host_mode() -> bool {
    host_mode(
        env::var_os(FLAG).as_deref(),
        env::var_os("FLATPAK_ID").is_some(),
        Path::new("/.flatpak-info").exists(),
    )
}

/// The `flatpak-spawn --env=NAME=VALUE` argument for one variable.
pub fn env_arg(name: &OsStr, value: &OsStr) -> OsString {
    let mut arg = OsString::from("--env=");
    arg.push(name);
    arg.push("=");
    arg.push(value);
    arg
}

/// The full argv for a command run through `flatpak-spawn --host`, including
/// any options placed before `--` (such as `--directory=` or `--env=`).
pub fn host_argv(program: &OsStr, options: &[OsString], args: &[OsString]) -> Vec<OsString> {
    let mut argv = vec![
        OsString::from("flatpak-spawn"),
        OsString::from("--host"),
        OsString::from("--watch-bus"),
    ];
    argv.extend(options.iter().cloned());
    argv.push(OsString::from("--"));
    argv.push(program.to_owned());
    argv.extend(args.iter().cloned());
    argv
}

/// A [`Command`] that runs `program` on the host through `flatpak-spawn`.
pub fn host_command(program: &OsStr, options: &[OsString]) -> Command {
    let argv = host_argv(program, options, &[]);
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_mode_requires_explicit_one_inside_flatpak() {
        let one = OsStr::new("1");
        assert!(host_mode(Some(one), true, false));
        assert!(host_mode(Some(one), false, true));
        assert!(host_mode(Some(one), true, true));
        assert!(!host_mode(Some(one), false, false));
        for flag in [
            None,
            Some(OsStr::new("")),
            Some(OsStr::new("0")),
            Some(OsStr::new("yes")),
            Some(OsStr::new("true")),
            Some(OsStr::new("2")),
        ] {
            assert!(!host_mode(flag, true, true));
            assert!(!host_mode(flag, true, false));
            assert!(!host_mode(flag, false, true));
            assert!(!host_mode(flag, false, false));
        }
    }

    #[test]
    fn env_arg_is_one_argument() {
        assert_eq!(
            env_arg(OsStr::new("LC_ALL"), OsStr::new("C")),
            OsString::from("--env=LC_ALL=C")
        );
        let empty = env_arg(OsStr::new("EMPTY"), OsStr::new(""));
        assert_eq!(empty, OsString::from("--env=EMPTY="));
        assert_eq!(empty.to_string_lossy().matches('=').count(), 2);
    }

    #[test]
    fn host_argv_and_command_share_the_wrapper_prefix() {
        let options = vec![
            OsString::from("--directory=/work/p q"),
            env_arg(OsStr::new("LC_ALL"), OsStr::new("C")),
        ];
        let args = vec![OsString::from("-c"), OsString::from("make -j8")];
        let argv = host_argv(OsStr::new("/bin/sh"), &options, &args);
        let expected: Vec<OsString> = [
            "flatpak-spawn",
            "--host",
            "--watch-bus",
            "--directory=/work/p q",
            "--env=LC_ALL=C",
            "--",
            "/bin/sh",
            "-c",
            "make -j8",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        assert_eq!(argv, expected);
        let command = host_command(OsStr::new("git"), &options);
        let actual: Vec<OsString> = command.get_args().map(OsStr::to_owned).collect();
        assert_eq!(
            actual,
            [
                "--host",
                "--watch-bus",
                "--directory=/work/p q",
                "--env=LC_ALL=C",
                "--",
                "git",
            ]
            .into_iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
        );
        assert_eq!(command.get_program(), OsStr::new("flatpak-spawn"));
    }
}
