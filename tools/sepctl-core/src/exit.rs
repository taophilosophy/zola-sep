//! 退出码常量与 `Error → 退出码` 映射（ARCH §2.1）。
//!
//! 退出码语义被 CI 与文档引用，改动等于破坏契约：
//!   0  通过
//!   1  门禁失败（有 Findings）
//!   2  用法/参数错误（含"该 feature 未编进来"——那是配置错误，不是环境缺失）
//!   3  显式跳过（环境缺失且已落盘原因）
//!   4  内部错误（IO / 解析 / 子进程异常）
//!
//! `2 = 用法错误` 沿用原 `tools/audit` 的既成事实，避免用户升级后看到语义漂移。

use std::fmt;
use std::path::Path;

/// 通过。
pub const EXIT_OK: u8 = 0;
/// 门禁失败：有至少一条 error 级 Finding。
pub const EXIT_FAIL: u8 = 1;
/// 用法/参数错误，或"此构建未编入所需 feature"。
pub const EXIT_USAGE: u8 = 2;
/// 显式跳过：环境缺失（例如没有 Chrome），且已把原因落盘。
pub const EXIT_SKIPPED: u8 = 3;
/// 内部错误：IO、TOML 解析、子进程异常等"工具自己坏了"的情形。
pub const EXIT_INTERNAL: u8 = 4;

/// 把 u8 退出码转成 `std::process::ExitCode`。
///
/// 单独抽出来是为了让 `main` 只写一次 `.into()`，子命令只需返回 u8。
pub fn to_exit_code(code: u8) -> std::process::ExitCode {
    std::process::ExitCode::from(code)
}

/// sepctl 的内部错误。
///
/// 只表示"工具无法完成工作"，不承载门禁结论——门禁结论一律走 `format::Finding`，
/// 否则"某条规则不通过"会被误报成内部错误（退出码 4），CI 会看不出是内容问题。
#[derive(Debug)]
pub enum Error {
    /// 文件系统错误，附带被操作路径，便于在报告里直接指位。
    Io {
        /// 被操作的路径。
        path: String,
        /// 底层错误描述。
        message: String,
    },
    /// 解析错误（TOML、正则、URL、日期串等）。
    Parse {
        /// 出错位置或对象。
        what: String,
        /// 底层错误描述。
        message: String,
    },
    /// 子进程失败或超时。
    Process {
        /// 被调用的命令行。
        command: String,
        /// 失败原因（退出码 / stderr 尾部 / 超时）。
        message: String,
    },
    /// 其它无法归类但必须中止的情形。
    Other(String),
}

impl Error {
    /// 构造 IO 错误，自动带上路径。
    pub fn io(path: impl AsRef<Path>, message: impl fmt::Display) -> Self {
        Self::Io {
            path: path.as_ref().display().to_string(),
            message: message.to_string(),
        }
    }

    /// 构造解析错误。
    pub fn parse(what: impl fmt::Display, message: impl fmt::Display) -> Self {
        Self::Parse {
            what: what.to_string(),
            message: message.to_string(),
        }
    }

    /// 构造子进程错误。
    pub fn process(command: impl Into<String>, message: impl fmt::Display) -> Self {
        Self::Process {
            command: command.into(),
            message: message.to_string(),
        }
    }

    /// 内部错误一律映射到 `EXIT_INTERNAL`；未来若出现"可跳过"的子类在此分支。
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        EXIT_INTERNAL
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "IO 错误（{path}）：{message}"),
            Self::Parse { what, message } => write!(f, "解析失败（{what}）：{message}"),
            Self::Process { command, message } => write!(f, "子进程失败（{command}）：{message}"),
            Self::Other(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Self::Other(format!("IO 错误：{value}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_match_contract() {
        assert_eq!(EXIT_OK, 0);
        assert_eq!(EXIT_FAIL, 1);
        assert_eq!(EXIT_USAGE, 2);
        assert_eq!(EXIT_SKIPPED, 3);
        assert_eq!(EXIT_INTERNAL, 4);
    }

    #[test]
    fn internal_error_exits_with_four() {
        let error = Error::parse("sep-site.toml", "意外的 TOML");
        assert_eq!(error.exit_code(), EXIT_INTERNAL);
        assert!(error.to_string().contains("sep-site.toml"));
    }

    #[test]
    fn io_constructor_keeps_path() {
        let error = Error::io("tests/x.toml", "拒绝访问");
        assert!(error.to_string().contains("tests/x.toml"));
        assert!(error.to_string().contains("拒绝访问"));
    }
}
