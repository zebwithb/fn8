//! Command-line flags of `fn8-update.exe`.

use std::path::PathBuf;

/// The usage text that `fn8-update --help` prints.
pub const USAGE: &str = "\
fn8-update: installs fn8 and replaces it with a newer package from the local update folder.

Usage:
  fn8-update --check
  fn8-update --pack <folder> --version <x.y.z> --sha <commit> [--notes-file <file>]
  fn8-update --install <package folder>
  fn8-update --update <package folder> [--pipe <name>] [--recorder-arg <flag>]...

Jobs:
  --check             Print one JSON line: the installed version and the newest complete
                      newer package in the update folder (the app runs this).
  --pack <folder>     Write manifest.json for the files in <folder> (scripts/publish.ps1).
                      --notes-file: one note on each line.
  --install <package> Copy the package into the install folder and make the fn8 shortcut on
                      the Desktop and in the Start menu. fn8 must not run.
  --update <package>  Stop the recorder and the app, replace the files, start the new
                      version, and roll back when the new recorder does not answer.

Flags:
  --pipe <name>       The recorder pipe (tests). Default: fn8-<user name>.
  --recorder-arg <flag>
                      One flag for the started recorder (tests). Use it again for more flags.
  --console           Print the log on the console (stderr) instead of the log file.
  --help              Show this text.

Folders (environment variables override them for tests):
  install root  %LOCALAPPDATA%\\Programs\\fn8   (FN8_INSTALL_ROOT)
  updates       %LOCALAPPDATA%\\fn8\\updates     (FN8_UPDATES_DIR)
  logs          %LOCALAPPDATA%\\fn8\\logs        (FN8_LOG_DIR)
  shortcuts     Desktop and Start menu         (FN8_SHORTCUT_DIRS, separated by ;)

Exit codes: 0 done, 1 error, 2 bad flags, 3 rolled back, 4 fn8 did not exit (no change).";

/// The job of one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    /// `--help`.
    Help,
    /// `--check`.
    Check,
    /// `--pack`.
    Pack {
        /// The package folder.
        dir: PathBuf,
        /// `--version`.
        version: String,
        /// `--sha`.
        sha: String,
        /// `--notes-file`.
        notes_file: Option<PathBuf>,
    },
    /// `--install`.
    Install {
        /// The package folder.
        package: PathBuf,
    },
    /// `--update`.
    Update {
        /// The package folder.
        package: PathBuf,
        /// `--pipe`.
        pipe: Option<String>,
        /// `--recorder-arg`, in order.
        recorder_args: Vec<String>,
    },
}

/// The parsed flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// The job.
    pub job: Job,
    /// `--console`.
    pub console: bool,
}

/// Parses the flags after the program name. Returns the message to print for bad flags.
pub fn parse_args<I>(args: I) -> Result<Args, String>
where
    I: IntoIterator<Item = String>,
{
    let mut job: Option<&'static str> = None;
    let mut folder = None;
    let (mut version, mut sha, mut notes_file, mut pipe) = (None, None, None, None);
    let mut recorder_args = Vec::new();
    let mut console = false;
    let mut help = false;
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        let mut set_job = |name: &'static str| match job.replace(name) {
            Some(other) => Err(format!("{name} and {other} cannot run together")),
            None => Ok(()),
        };
        match arg.as_str() {
            "--check" => set_job("--check")?,
            "--pack" | "--install" | "--update" => {
                let name = match arg.as_str() {
                    "--pack" => "--pack",
                    "--install" => "--install",
                    _ => "--update",
                };
                set_job(name)?;
                folder = Some(PathBuf::from(value(name)?));
            }
            "--version" => version = Some(value("--version")?),
            "--sha" => sha = Some(value("--sha")?),
            "--notes-file" => notes_file = Some(PathBuf::from(value("--notes-file")?)),
            "--pipe" => pipe = Some(value("--pipe")?),
            "--recorder-arg" => recorder_args.push(value("--recorder-arg")?),
            "--console" => console = true,
            "--help" | "-h" | "/?" => help = true,
            other => return Err(format!("unknown flag {other}. Run fn8-update --help")),
        }
    }
    let only = |flag: &str, set: bool, job_name: &str| {
        if set && job != Some(job_name) {
            Err(format!("{flag} works only with {job_name}"))
        } else {
            Ok(())
        }
    };
    only("--version", version.is_some(), "--pack")?;
    only("--sha", sha.is_some(), "--pack")?;
    only("--notes-file", notes_file.is_some(), "--pack")?;
    only("--pipe", pipe.is_some(), "--update")?;
    only("--recorder-arg", !recorder_args.is_empty(), "--update")?;
    let job = match (help, job) {
        (true, _) => Job::Help,
        (false, None) => return Err("choose a job: --check, --pack, --install or --update".into()),
        (false, Some("--check")) => Job::Check,
        (false, Some("--pack")) => Job::Pack {
            dir: folder.unwrap_or_default(),
            version: version.ok_or("--pack needs --version")?,
            sha: sha.ok_or("--pack needs --sha")?,
            notes_file,
        },
        (false, Some("--install")) => Job::Install {
            package: folder.unwrap_or_default(),
        },
        (false, Some(_)) => Job::Update {
            package: folder.unwrap_or_default(),
            pipe,
            recorder_args,
        },
    };
    Ok(Args { job, console })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args, String> {
        parse_args(line.split_whitespace().map(String::from))
    }

    #[test]
    fn each_job_parses() {
        assert_eq!(parse("--check").unwrap().job, Job::Check);
        assert_eq!(
            parse("--pack C:\\p --version 0.1.5 --sha abc1234 --notes-file n.txt --console")
                .unwrap(),
            Args {
                job: Job::Pack {
                    dir: PathBuf::from("C:\\p"),
                    version: "0.1.5".into(),
                    sha: "abc1234".into(),
                    notes_file: Some(PathBuf::from("n.txt")),
                },
                console: true,
            }
        );
        assert_eq!(
            parse("--install C:\\p").unwrap().job,
            Job::Install {
                package: PathBuf::from("C:\\p")
            }
        );
        assert_eq!(
            parse("--update C:\\p --pipe t1 --recorder-arg --synthetic --recorder-arg --console")
                .unwrap()
                .job,
            Job::Update {
                package: PathBuf::from("C:\\p"),
                pipe: Some("t1".into()),
                recorder_args: vec!["--synthetic".into(), "--console".into()],
            }
        );
        assert_eq!(parse("--help").unwrap().job, Job::Help);
    }

    #[test]
    fn bad_flags_are_refused() {
        for line in [
            "",
            "--check --install C:\\p",
            "--install",
            "--pack C:\\p --version 0.1.5",
            "--check --pipe x",
            "--install C:\\p --recorder-arg --synthetic",
            "--update C:\\p --sha abc",
            "--fast",
        ] {
            assert!(parse(line).is_err(), "{line:?} was accepted");
        }
    }
}
