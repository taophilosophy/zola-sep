//! Chrome 的解析、预检与启动（ARCH §4.1）。
//!
//! 两个决定值得说明：
//!
//! 1. **不用 chromiumoxide 的 fetcher**。`chromiumoxide_fetcher` 走 GitHub Releases，
//!    CI/沙箱里经常不可达；本机实测 `curl` 到 releases 直接挂死。我们只解析"用户已经
//!    装好的 Chrome/Chromium"，解析不到就 **退出 3**（显式跳过）并打印可操作提示。
//! 2. **`--disable-background-networking` 是必需项**，不是可选优化：不加的话 Chrome 自身
//!    的 component/update 请求会进 `Network.*` 事件，把"网络失败"报告灌满假红。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// 解析结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chrome {
    /// 可执行文件路径。
    pub path: PathBuf,
    /// 版本串（能读到就给）。
    pub version: String,
    /// 来源（给人看：`--chrome-path` / `SEPCTL_CHROME` / 常见路径）。
    pub source: &'static str,
}

/// 预检结果。
#[derive(Debug, Clone)]
pub struct Preflight {
    /// 找到了什么。
    pub chrome: Option<Chrome>,
    /// 尝试过的位置（没找到时把这些打给用户，让他知道该装哪儿）。
    pub tried: Vec<String>,
}

impl Preflight {
    /// 是否可用。
    #[must_use]
    pub fn ok(&self) -> bool {
        self.chrome.is_some()
    }

    /// 供 `--preflight` 输出的人读提示。
    #[must_use]
    pub fn hint(&self) -> String {
        if self.ok() {
            return String::new();
        }
        let mut text = String::from(
            "找不到 Chrome/Chromium。三种办法任选其一：\n\
             1) 用 --chrome-path 指向可执行文件；\n\
             2) 设环境变量 SEPCTL_CHROME；\n\
             3) 按下面的清单装一份。已尝试：\n",
        );
        for entry in &self.tried {
            text.push_str("   - ");
            text.push_str(entry);
            text.push('\n');
        }
        text
    }
}

/// 按 ARCH §4.1 的顺序解析 Chrome。
///
/// 顺序：① `--chrome-path` ② `SEPCTL_CHROME` ③ 常见路径清单。
/// 第 ③ 步不用 chromiumoxide 内置探测：它的探测包含注册表访问，在受限环境会拖慢启动，
/// 而我们要的行为只是"找到就用、找不到就说清楚"。
#[must_use]
pub fn resolve(explicit: Option<&Path>) -> Preflight {
    let mut tried: Vec<String> = Vec::new();

    if let Some(path) = explicit {
        tried.push(format!("--chrome-path {}", path.display()));
        if path.is_file() {
            return Preflight {
                chrome: Some(describe(path.to_path_buf(), "--chrome-path")),
                tried,
            };
        }
    }

    if let Some(value) = std::env::var_os("SEPCTL_CHROME") {
        let path = PathBuf::from(&value);
        tried.push(format!("SEPCTL_CHROME={}", path.display()));
        if path.is_file() {
            return Preflight {
                chrome: Some(describe(path, "SEPCTL_CHROME")),
                tried,
            };
        }
    }

    for candidate in common_paths() {
        tried.push(candidate.display().to_string());
        if candidate.is_file() {
            return Preflight {
                chrome: Some(describe(candidate, "常见路径")),
                tried,
            };
        }
    }

    Preflight {
        chrome: None,
        tried,
    }
}

/// 各平台的常见安装位置。
#[must_use]
pub fn common_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        for root in [
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files\Chromium\Application\chrome.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ] {
            paths.push(PathBuf::from(root));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            paths.push(PathBuf::from(&local).join("Google/Chrome/Application/chrome.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        for root in [
            "/usr/bin/google-chrome-stable",
            "/usr/bin/google-chrome",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/opt/google/chrome/chrome",
            "/snap/bin/chromium",
        ] {
            paths.push(PathBuf::from(root));
        }
    }
    paths
}

/// 读版本串（失败不影响可用性，只是报告里少一项）。
fn describe(path: PathBuf, source: &'static str) -> Chrome {
    Chrome {
        version: version_of(&path).unwrap_or_default(),
        path,
        source,
    }
}

/// 跑 `chrome --version`。
#[must_use]
pub fn version_of(path: &Path) -> Option<String> {
    let output = Command::new(path).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return if stderr.is_empty() {
            None
        } else {
            Some(stderr)
        };
    }
    Some(text)
}

/// ARCH §4.1 的启动参数（本地、不含 CI 专属项）。
#[must_use]
pub fn launch_args(user_data_dir: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-sync",
        // 必需：否则 Chrome 自身的 component/update 请求会进 Network.* 事件。
        "--disable-background-networking",
        "--disable-component-update",
        "--metrics-recording-only",
        "--mute-audio",
        "--disable-crash-reporter",
        "--disable-features=Translate,BackForwardCache,OptimizationHints",
        // 并行开多个 target 时，后台标签页会被渲染器降级、rAF 被挂起；
        // 观测器与 L3 就绪判定依赖 requestAnimationFrame，必须保持活跃。
        "--disable-background-timer-throttling",
        "--disable-backgrounding-occluded-windows",
        "--disable-renderer-backgrounding",
    ]
    .iter()
    .map(|flag| (*flag).to_string())
    .collect();
    args.push(format!("--user-data-dir={}", user_data_dir.display()));
    // CI 专属：托管 runner 的 /dev/shm 只有 64 MB，且容器/受限 namespace 需要 no-sandbox。
    // 本地不加 —— 保留 sandbox 才有意义。
    if std::env::var("CI").is_ok() {
        args.push("--no-sandbox".to_string());
        args.push("--disable-dev-shm-usage".to_string());
    }
    args
}

/// 单页加载总上限（ARCH §4.1：30 s）。
pub const PAGE_TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_path_wins_and_is_reported() {
        let me = std::env::current_exe().expect("当前可执行文件");
        let preflight = resolve(Some(&me));
        assert!(preflight.ok());
        assert_eq!(preflight.hint(), String::new());
        let chrome = preflight.chrome.expect("必须有");
        assert_eq!(chrome.source, "--chrome-path");
        assert_eq!(chrome.path, me);
    }

    #[test]
    fn missing_explicit_path_falls_back_and_explains() {
        let preflight = resolve(Some(Path::new("/definitely/not/chrome")));
        // 无论机器上有没有 Chrome，提示里都必须包含我们试过的那个路径。
        assert!(
            preflight
                .tried
                .iter()
                .any(|entry| entry.contains("/definitely/not/chrome"))
        );
        if !preflight.ok() {
            let hint = preflight.hint();
            assert!(hint.contains("--chrome-path"));
            assert!(hint.contains("SEPCTL_CHROME"));
            assert!(hint.contains("已尝试"));
        }
    }

    #[test]
    fn launch_args_cover_the_required_flags() {
        let args = launch_args(Path::new("/tmp/profile"));
        for required in [
            "--headless=new",
            "--disable-gpu",
            "--disable-background-networking",
            "--disable-features=Translate,BackForwardCache,OptimizationHints",
        ] {
            assert!(args.iter().any(|arg| arg == required), "缺 {required}");
        }
        assert!(args.iter().any(|arg| arg.starts_with("--user-data-dir=")));
        // `--no-sandbox` 只在 CI 下加（本地保留 sandbox）。断言必须跟着环境走：
        // 开发机上常导出 CI=true（本轮实测即如此），写死"不该有"会在这种机器上假红。
        let expect_no_sandbox = std::env::var("CI").is_ok();
        assert_eq!(
            args.iter().any(|arg| arg == "--no-sandbox"),
            expect_no_sandbox,
            "CI={:?} 时 --no-sandbox 的存在性不符：{args:?}",
            std::env::var("CI").ok()
        );
    }

    #[test]
    fn version_of_a_non_browser_binary_is_none_or_text() {
        // 用一个肯定存在的、不认识 --version 的程序也只会返回 None，不该 panic。
        let result = version_of(Path::new("/definitely/not/here"));
        assert!(result.is_none());
    }
}
