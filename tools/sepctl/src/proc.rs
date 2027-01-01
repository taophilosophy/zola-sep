//! 子进程调用：`zola` / `git` / `pagefind` 的统一入口。
//!
//! 三条约束来自 ARCH §2.1 与 §5.5：
//!   * 一律显式工作目录（fixture 站点在临时目录里跑 `zola build`）；
//!   * 必须有超时；超时按 `4` 退出并在 stderr 说明，**不允许**无限等待；
//!   * 需要时能给出"净化过的 PATH"——T07 的 `install-check` 必须证明
//!     "不装 Node 也能构建"，做法是从 PATH 里剔掉 `node`/`npm`/`bun`/`python*`。
//!
//! 实现上用"两条读线程 + 轮询 `try_wait`"而不是 `Command::wait_with_output()`：
//! 后者无法超时，而前台 `output()` 在子进程写满管道缓冲区时会与轮询死锁。

use sepctl_core::exit::Error;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 子进程的完整结果。
#[derive(Debug, Clone)]
pub struct Output {
    /// 退出码；被信号杀死时为 `None`。
    pub code: Option<i32>,
    /// stdout（UTF-8 有损解码）。
    pub stdout: String,
    /// stderr（UTF-8 有损解码）。
    pub stderr: String,
    /// 是否因超时被强杀。
    pub timed_out: bool,
}

impl Output {
    /// 是否成功（退出码 0 且未超时）。
    #[must_use]
    pub fn success(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }

    /// 供错误消息使用的 stderr 尾部（最多 20 行）。
    #[must_use]
    pub fn stderr_tail(&self) -> String {
        let lines: Vec<&str> = self.stderr.lines().collect();
        let start = lines.len().saturating_sub(20);
        lines
            .get(start..)
            .map_or_else(String::new, |tail| tail.join("\n"))
    }
}

/// 在当前目录运行一个命令，不设超时。
pub fn run(program: &str, args: &[String]) -> Result<Output, Error> {
    run_in(None, program, args, None)
}

/// 在 `dir` 里运行一个命令，不设超时。
pub fn run_in_dir(dir: &Path, program: &str, args: &[String]) -> Result<Output, Error> {
    run_in(Some(dir), program, args, None)
}

/// 在 `dir` 里运行一个命令，带超时。
pub fn run_with_timeout(
    dir: &Path,
    program: &str,
    args: &[String],
    timeout: Duration,
) -> Result<Output, Error> {
    run_in(Some(dir), program, args, Some(timeout))
}

/// 通用入口。
pub fn run_in(
    dir: Option<&Path>,
    program: &str,
    args: &[String],
    timeout: Option<Duration>,
) -> Result<Output, Error> {
    run_with(dir, program, args, &[], timeout)
}

/// 通用入口 + 环境变量覆盖。
///
/// 需要 env 覆盖的唯一场景是 `install-check` 的 PATH 净化：把 `node`/`npm`/`bun`/
/// `python*` 所在的目录从子进程 PATH 里剔掉，证明"安装侧不需要它们"。
/// 用 `env_remove` 再 `env` 只能整体替换，所以这里直接传整条 PATH。
pub fn run_with(
    dir: Option<&Path>,
    program: &str,
    args: &[String],
    envs: &[(&str, std::ffi::OsString)],
    timeout: Option<Duration>,
) -> Result<Output, Error> {
    let label = command_label(program, args);
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    for (key, value) in envs {
        command.env(key, value);
    }

    let mut child = command
        .spawn()
        .map_err(|error| Error::process(&label, format!("无法启动：{error}")))?;

    let stdout_reader = child.stdout.take().map(spawn_reader);
    let stderr_reader = child.stderr.take().map(spawn_reader);

    let mut timed_out = false;
    let status = match timeout {
        None => child
            .wait()
            .map_err(|error| Error::process(&label, format!("等待失败：{error}")))?,
        Some(limit) => {
            let started = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status,
                    Ok(None) => {
                        if started.elapsed() >= limit {
                            let _ = child.kill();
                            timed_out = true;
                            // `wait()` 在 `kill()` 之后一定会返回被信号杀死/被终止的状态。
                            break child.wait().map_err(|error| {
                                Error::process(&label, format!("等待失败：{error}"))
                            })?;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => {
                        return Err(Error::process(&label, format!("等待失败：{error}")));
                    }
                }
            }
        }
    };

    let stdout = collect(stdout_reader);
    let stderr = collect(stderr_reader);

    let output = Output {
        code: status.code(),
        stdout,
        stderr,
        timed_out,
    };
    if timed_out {
        return Err(Error::process(
            &label,
            format!(
                "超时（{} ms）已终止；stderr 尾部：{}",
                timeout.map_or(0, |value| value.as_millis()),
                output.stderr_tail()
            ),
        ));
    }
    Ok(output)
}

/// 读线程句柄。
type Reader = std::thread::JoinHandle<Vec<u8>>;

/// 起一条读线程，避免子进程写满管道后与轮询互锁。
fn spawn_reader(mut pipe: impl Read + Send + 'static) -> Reader {
    std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = pipe.read_to_end(&mut buffer);
        buffer
    })
}

/// 收线程输出。
fn collect(handle: Option<Reader>) -> String {
    match handle {
        None => String::new(),
        Some(handle) => handle
            .join()
            .map_or_default(|bytes| String::from_utf8_lossy(&bytes).into_owned()),
    }
}

/// 命令行标签（用于错误消息）。
fn command_label(program: &str, args: &[String]) -> String {
    if args.is_empty() {
        program.to_string()
    } else {
        format!("{program} {}", args.join(" "))
    }
}

/// 净化后的 PATH：剔除 `node`/`npm`/`bun`/`python*`/`npx` 所在的目录。
///
/// 这是 T07 `install-check` 的核心断言手段：净化后仍能 `zola build`，
/// 才能证明"安装侧不需要 Node/Python"。
#[must_use]
pub fn sanitized_path() -> OsString {
    const FORBIDDEN: &[&str] = &["node", "npm", "npx", "bun", "python", "python3", "deno"];
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut kept: Vec<PathBuf> = Vec::new();
    for entry in std::env::split_paths(&current) {
        if dir_contains_forbidden(&entry, FORBIDDEN) {
            continue;
        }
        kept.push(entry);
    }
    std::env::join_paths(kept).unwrap_or(current)
}

/// 目录里是否有被禁可执行文件。
fn dir_contains_forbidden(dir: &Path, forbidden: &[&str]) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let stem = name
            .strip_suffix(".exe")
            .or_else(|| name.strip_suffix(".cmd"))
            .or_else(|| name.strip_suffix(".bat"))
            .unwrap_or(&name)
            .to_string();
        if forbidden.iter().any(|forbidden| {
            stem == *forbidden
                || (forbidden.ends_with("python") && stem.starts_with(forbidden))
                || stem.starts_with(&format!("{forbidden}."))
        }) {
            return true;
        }
    }
    false
}

/// 在 PATH 里找一个可执行文件。
#[must_use]
pub fn which(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let candidate = dir.join(format!("{program}.exe"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 跨平台的一个"立即成功"的命令。
    fn success_program() -> (&'static str, Vec<String>) {
        #[cfg(unix)]
        {
            ("true", Vec::new())
        }
        #[cfg(windows)]
        {
            ("cmd", vec!["/C".to_string(), "exit 0".to_string()])
        }
    }

    #[test]
    fn run_success_reports_zero() {
        let (program, args) = success_program();
        let output = run(program, &args).expect("应能启动");
        assert!(output.success());
        assert_eq!(output.code, Some(0));
        assert!(!output.timed_out);
    }

    #[test]
    fn run_failure_is_not_success() {
        #[cfg(unix)]
        let (program, args) = ("false", Vec::new());
        #[cfg(windows)]
        let (program, args) = ("cmd", vec!["/C".to_string(), "exit 3".to_string()]);
        let output = run(program, &args).expect("应能启动");
        assert!(!output.success());
        assert_ne!(output.code, Some(0));
    }

    #[test]
    fn missing_program_is_an_error() {
        let error = run("sepctl-definitely-not-on-path", &[]).expect_err("必须失败");
        assert_eq!(error.exit_code(), sepctl_core::exit::EXIT_INTERNAL);
        assert!(error.to_string().contains("无法启动"));
    }

    #[test]
    fn timeout_kills_and_reports() {
        #[cfg(unix)]
        {
            let error = run_in(
                None,
                "sleep",
                &["5".to_string()],
                Some(Duration::from_millis(120)),
            )
            .expect_err("必须超时");
            assert!(error.to_string().contains("超时"));
        }
        #[cfg(windows)]
        {
            let error = run_in(
                None,
                "cmd",
                &["/C".to_string(), "ping -n 10 127.0.0.1 > nul".to_string()],
                Some(Duration::from_millis(120)),
            )
            .expect_err("必须超时");
            assert!(error.to_string().contains("超时"));
        }
    }

    #[test]
    fn sanitized_path_keeps_something() {
        // 只断言"不会返回空串"，具体目录随机器而变。
        assert!(!sanitized_path().is_empty());
    }

    #[test]
    fn which_finds_a_known_program() {
        #[cfg(unix)]
        let program = "sh";
        #[cfg(windows)]
        let program = "cmd";
        assert!(which(program).is_some());
        assert!(which("sepctl-definitely-not-on-path").is_none());
    }
}
