#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "集成测试直接以断言、索引与算式表达期望，失败即测试失败"
)]
//! `sepctl check-site` 的端到端测试（起真进程，断言退出码与**逐字**输出）。
//!
//! 为什么用集成测试而不是只在 core 里写单测：等价性的判据是
//! "旧脚本与新命令对同一批输入的**判定与退出码**一致"（ARCH §6.8），
//! 判定发生在 core、退出码发生在 main，只有整进程跑一遍才覆盖得到。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 二进制路径（cargo 为集成测试注入）。
const BIN: &str = env!("CARGO_BIN_EXE_sepctl");

struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-itest-site-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        fs::create_dir_all(&dir).expect("建临时目录");
        Self { dir }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.dir.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("建父目录");
        }
        fs::write(&path, text).expect("写文件");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// 跑一次 `sepctl check-site <file>`，返回（退出码，stdout，stderr）。
fn run(file: &Path) -> (i32, String, String) {
    let output = Command::new(BIN)
        .arg("check-site")
        .arg(file)
        .output()
        .expect("sepctl 应能启动");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// 仓库里真实的站点身份（`zola.toml` 的 `[extra.sep.site]`）：必须通过，且末行文案与旧脚本一致。
#[test]
fn accepts_repository_site_file() {
    // 集成测试的 cwd 是 package 目录（tools/sepctl），仓库根要往上两级；
    // `check_file` 会拒绝任何含 `..` 的路径（对齐旧脚本），所以先规范化。
    let file = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../zola.toml"))
        .expect("zola.toml 必须存在");
    let (code, stdout, stderr) = run(&file);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(
        stdout
            .trim_end()
            .ends_with("zola.toml 校验通过：4 个顶层导航项"),
        "{stdout}"
    );
}

/// F7 夹具：`github` 与 `[[nav]].url` 都是 `javascript:`。
#[test]
fn rejects_javascript_scheme_like_f7() {
    let scratch = Scratch::new("f7");
    let file = scratch.write(
        "bad.toml",
        "github = \"javascript:alert(document.domain)\"\n\n[[nav]]\ntext = \"坏链\"\nurl = \"javascript:alert(1)\"\n",
    );
    let (code, _, stderr) = run(&file);
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains(
            "error: github 只允许 http/https/mailto/tel scheme 或相对路径，拒绝 javascript:"
        ),
        "{stderr}"
    );
    assert!(
        stderr.contains(
            "error: nav[0].url 只允许 http/https/mailto/tel scheme 或相对路径，拒绝 javascript:"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("校验失败：2 项"), "{stderr}");
}

/// 类型错文件：`license` 是整数、`[[nav]]` 不是数组。
#[test]
fn rejects_type_errors() {
    let scratch = Scratch::new("types");
    let file = scratch.write("types.toml", "license = 1\nnav = \"nope\"\n");
    let (code, _, stderr) = run(&file);
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: license 必须是非空字符串"),
        "{stderr}"
    );
    assert!(stderr.contains("error: nav 必须是数组"), "{stderr}");
}

/// 缺文件：`error: 找不到 …` + 1。
#[test]
fn rejects_missing_file() {
    let (code, _, stderr) = run(Path::new("definitely-missing-sep-site.toml"));
    assert_eq!(code, 1);
    assert!(stderr.starts_with("error: 找不到 "), "{stderr}");
}

/// 后缀非 toml：`error: 只接受 .toml: …` + 1。
#[test]
fn rejects_non_toml_suffix() {
    let scratch = Scratch::new("suffix");
    let file = scratch.write("site.yaml", "github = \"https://example.com/\"\n");
    let (code, _, stderr) = run(&file);
    assert_eq!(code, 1);
    assert!(stderr.starts_with("error: 只接受 .toml: "), "{stderr}");
}

/// 含 `..` 的路径：`error: 路径不允许包含 ..: …` + 1。
#[test]
fn rejects_parent_dir_path() {
    let (code, _, stderr) = run(Path::new("../sep-site.toml"));
    assert_eq!(code, 1);
    assert!(stderr.starts_with("error: 路径不允许包含 ..: "), "{stderr}");
}

/// json 模式：stdout 只有一个对象，诊断在对象里而不是 stderr 上。
#[test]
fn json_mode_emits_single_object() {
    let scratch = Scratch::new("json");
    let file = scratch.write("bad.toml", "zoo = 1\n");
    let output = Command::new(BIN)
        .arg("--format")
        .arg("json")
        .arg("check-site")
        .arg(&file)
        .output()
        .expect("sepctl 应能启动");
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("stdout 必须是合法 JSON");
    assert_eq!(value["status"], serde_json::json!("fail"));
    assert_eq!(value["error_count"], serde_json::json!(1));
    assert_eq!(
        value["findings"][0]["message"],
        serde_json::json!("未知顶层键：zoo")
    );
}

/// sitemap-budget 的 JSON 错误路径：出现 `sitemap1.xml` 拆分态时 stdout 仍只有一个合法
/// JSON 对象，诊断在对象里、stderr 为空、退出码为 1，`findings[0]` 给出 `sitemap/split`。
#[test]
fn sitemap_budget_json_error_emits_single_object() {
    use std::process::Command as Process;
    let scratch = Scratch::new("sitemap-json");
    scratch.write("public/sitemap.xml", "<urlset></urlset>");
    scratch.write("public/sitemap1.xml", "<urlset></urlset>");
    let output = Process::new(BIN)
        .current_dir(&scratch.dir)
        .args(["--format", "json", "sitemap-budget", "public"])
        .output()
        .expect("sepctl 应能启动");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        output.stderr.is_empty(),
        "json 模式不应写 stderr：{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout 必须是单一合法 JSON 对象");
    assert_eq!(value["status"], serde_json::json!("fail"));
    assert_eq!(value["error_count"], serde_json::json!(1));
    assert_eq!(
        value["findings"][0]["code"],
        serde_json::json!("sitemap/split")
    );
    assert_eq!(value["findings"][0]["level"], serde_json::json!("error"));
}

/// analytics 的大小写有意放宽（ARCH §9-10）：`Google` 必须通过。
#[test]
fn analytics_service_is_case_insensitive() {
    let scratch = Scratch::new("analytics");
    let file = scratch.write(
        "analytics.toml",
        "[analytics]\nservice = \"Google\"\nid = \"G-TEST123456\"\nrespect_dnt = true\nsend_page_view = false\n",
    );
    let (code, stdout, stderr) = run(&file);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(stdout.contains("校验通过：0 个顶层导航项"), "{stdout}");
}
