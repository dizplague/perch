//! Runs scripts as child processes.

use std::{
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use super::{Interpreter, Script};
use crate::{Error, Result, error::IoContext, text::preview};

const MAX_OUTPUT: u64 = 4 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(10);

pub struct Run<'a> {
    pub script: &'a Script,
    pub arg: &'a str,
    pub variables: &'a [(String, String)],
    pub folder: &'a Path,
    pub cache: &'a Path,
    pub cancelled: &'a dyn Fn() -> bool,
}

/// Deletes the temporary script when the run ends, however it ends.
struct TemporaryScript(PathBuf);

impl Drop for TemporaryScript {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn write_script(script: &Script, cache: &Path) -> Result<TemporaryScript> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let extension = match script.interpreter {
        Interpreter::PowerShell => "ps1",
        Interpreter::Cmd => "cmd",
        Interpreter::Python => "py",
        Interpreter::Node => "js",
        Interpreter::Bash => "sh",
    };
    fs::create_dir_all(cache).at(cache)?;
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = cache.join(format!(
        "script-{}-{number}.{extension}",
        std::process::id()
    ));
    let mut source = script.source.replace("\r\n", "\n");
    match script.interpreter {
        // Without a byte order mark, Windows PowerShell reads the file as ANSI.
        Interpreter::PowerShell => source.insert(0, '\u{feff}'),
        Interpreter::Cmd => {
            source = format!("@chcp 65001 >nul\n{source}").replace('\n', "\r\n");
        }
        _ => {}
    }
    fs::write(&path, source).at(&path)?;
    Ok(TemporaryScript(path))
}

/// The argument is passed as data and never becomes part of the script text. Batch files get it only
/// as `%PERCH_QUERY%`, because `cmd` would interpret special characters on its command line.
fn command(interpreter: Interpreter, script: &Path, arg: &str) -> Command {
    let (program, before): (&str, &[&str]) = match interpreter {
        Interpreter::PowerShell => (
            "powershell.exe",
            &[
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
                 $ErrorActionPreference = 'Stop'; $global:LASTEXITCODE = 0; \
                 & $env:PERCH_SCRIPT $env:PERCH_QUERY; exit $LASTEXITCODE",
            ],
        ),
        Interpreter::Cmd => ("cmd.exe", &[]),
        Interpreter::Python => ("python", &["-X", "utf8"]),
        Interpreter::Node => ("node", &[]),
        Interpreter::Bash => ("bash", &[]),
    };
    let mut command = Command::new(program);
    command.args(before).env("PERCH_SCRIPT", script);
    #[cfg(windows)]
    if interpreter == Interpreter::Cmd {
        use std::os::windows::process::CommandExt;
        // `cmd` has its own quoting rules: with /S it removes only the outer pair of quotes, so the
        // path may contain spaces.
        command.raw_arg(r#"/D /S /C ""%PERCH_SCRIPT%"""#);
    }
    if !matches!(interpreter, Interpreter::PowerShell | Interpreter::Cmd) {
        command.args([script.as_os_str().to_owned(), OsString::from(arg)]);
    }
    command
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Ends the script and everything it started.
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    let mut killer = {
        let mut c = Command::new("taskkill.exe");
        c.args(["/T", "/F", "/PID", &child.id().to_string()]);
        hide_console(&mut c);
        c
    };
    #[cfg(not(windows))]
    let mut killer = {
        let mut c = Command::new("kill");
        c.args(["-9", "--", &format!("-{}", child.id())]);
        c
    };
    let _ = killer.stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}

fn read_in_background(stream: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut stream = stream;
        let mut bytes = Vec::new();
        let _ = stream.by_ref().take(MAX_OUTPUT).read_to_end(&mut bytes);
        let _ = sender.send(bytes);
        // Keep draining, so a script with too much output is not blocked forever.
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
    });
    receiver
}

/// Runs a script to completion and returns its output without trailing line breaks.
pub fn run(run: &Run) -> Result<String> {
    let file = write_script(run.script, run.cache)?;
    let mut command = command(run.script.interpreter, &file.0, run.arg);
    command
        .current_dir(run.folder)
        .envs(run.variables.iter().map(|(k, v)| (k, v)))
        .env("PERCH_SCRIPT", &file.0)
        .env("PERCH_QUERY", run.arg)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);
    let mut child = command.spawn().map_err(|e| {
        let program = command.get_program().to_string_lossy();
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::Script(format!("“{program}” is not installed or not on the PATH."))
        } else {
            Error::Script(format!("cannot start “{program}”: {e}"))
        }
    })?;
    let stdout = child.stdout.take().map(read_in_background);
    let stderr = child.stderr.take().map(read_in_background);

    let deadline = Instant::now() + Duration::from_secs(run.script.timeout_seconds);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => {
                kill_tree(&mut child);
                return Err(Error::Script(e.to_string()));
            }
        }
        if (run.cancelled)() {
            kill_tree(&mut child);
            return Err(Error::Cancelled);
        }
        if Instant::now() >= deadline {
            kill_tree(&mut child);
            return Err(Error::Script(format!(
                "it took longer than {} seconds.",
                run.script.timeout_seconds
            )));
        }
        thread::sleep(POLL);
    };
    // A background process started by the script may keep the pipe open; do not wait for it.
    let text = |r: Option<Receiver<Vec<u8>>>| {
        r.and_then(|r| r.recv_timeout(Duration::from_secs(2)).ok())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    let output = text(stdout);
    if !status.success() {
        let details = preview(&text(stderr), 300);
        return Err(Error::Script(if details.is_empty() {
            format!("it ended with {status}.")
        } else {
            details
        }));
    }
    Ok(output.trim_end_matches(['\r', '\n']).to_owned())
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn bash(source: &str, arg: &str, timeout: u64, cancelled: &dyn Fn() -> bool) -> Result<String> {
        let dir = tempfile::tempdir().unwrap();
        let script = Script {
            interpreter: Interpreter::Bash,
            source: source.into(),
            timeout_seconds: timeout,
        };
        let result = run(&Run {
            script: &script,
            arg,
            variables: &[("NAME".into(), "value".into())],
            folder: dir.path(),
            cache: &dir.path().join("cache"),
            cancelled,
        });
        assert_eq!(
            fs::read_dir(dir.path().join("cache")).unwrap().count(),
            0,
            "script left behind"
        );
        result
    }

    #[test]
    fn passes_arguments_as_data() {
        let nasty = "$(echo hacked); \"quotes\" 'x'";
        let out = bash("echo \"$1|$PERCH_QUERY|$NAME\"", nasty, 5, &|| false).unwrap();
        assert_eq!(out, format!("{nasty}|{nasty}|value"));
    }

    #[test]
    fn reports_errors_timeouts_and_cancellation() {
        let failed = bash("echo broken >&2; exit 3", "", 5, &|| false).unwrap_err();
        assert_eq!(failed.to_string(), "The script failed: broken");

        let start = Instant::now();
        assert!(matches!(
            bash("sleep 20 & wait", "", 1, &|| false),
            Err(Error::Script(_))
        ));
        assert!(matches!(
            bash("sleep 20", "", 60, &|| true),
            Err(Error::Cancelled)
        ));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn large_output_does_not_block() {
        let out = bash("head -c 6000000 /dev/zero | tr '\\0' a", "", 20, &|| false).unwrap();
        assert_eq!(out.len() as u64, MAX_OUTPUT);
    }
}

/// Run by the Windows build job; they need real Windows shells.
#[cfg(all(test, windows))]
#[allow(clippy::unwrap_used)]
mod windows_tests {
    use super::*;

    fn run_in_folder_with_spaces(interpreter: Interpreter, source: &str) -> Result<String> {
        let dir = tempfile::tempdir().unwrap();
        let script = Script {
            interpreter,
            source: source.into(),
            timeout_seconds: 30,
        };
        run(&Run {
            script: &script,
            arg: "a & b \"é\"",
            variables: &[],
            folder: dir.path(),
            cache: &dir.path().join("with spaces & more"),
            cancelled: &|| false,
        })
    }

    #[test]
    fn powershell_receives_the_argument() {
        let out = run_in_folder_with_spaces(Interpreter::PowerShell, "param($q)\n\"<$q>\"");
        assert_eq!(out.unwrap(), "<a & b \"é\">");
        assert!(run_in_folder_with_spaces(Interpreter::PowerShell, "throw 'no'").is_err());
        assert!(run_in_folder_with_spaces(Interpreter::PowerShell, "exit 3").is_err());
    }

    #[test]
    fn batch_files_run_from_a_path_with_spaces() {
        let out = run_in_folder_with_spaces(Interpreter::Cmd, "@echo off\necho works");
        assert_eq!(out.unwrap(), "works");
    }
}
