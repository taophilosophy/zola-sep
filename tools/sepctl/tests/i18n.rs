//! `sepctl i18n` 的端到端测试：在临时仓库骨架里造词典与模板，断言输出数字。
//!
//! 三个数字是等价性的判据（ARCH §6.8）：键数、模板引用数、warn 条数。
//! 这里用合成语料而不是依赖仓库真实内容——真实内容会被 T08/T15 改动（新增
//! `breadcrumbs`、`search_loading` 等键），用它作断言会让本测试随主题演进失效。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_sepctl");

struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "sepctl-itest-i18n-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|delta| delta.as_nanos())
                .unwrap_or_default()
        ));
        fs::create_dir_all(root.join("static/sep-i18n")).expect("建词典目录");
        fs::create_dir_all(root.join("templates")).expect("建模板目录");
        Self { root }
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("建父目录");
        }
        fs::write(path, text).expect("写文件");
    }

    fn run(&self) -> (i32, String, String) {
        self.run_with(&[])
    }

    fn run_with(&self, extra: &[&str]) -> (i32, String, String) {
        let output = Command::new(BIN)
            .arg("i18n")
            .arg("--root")
            .arg(&self.root)
            .args(extra)
            .output()
            .expect("sepctl 应能启动");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// 一份自洽的最小语料：2 个键、1 个被引用、1 个在白名单里。
fn healthy(tag: &str) -> Scratch {
    let scratch = Scratch::new(tag);
    scratch.write(
        "static/sep-i18n/zh.toml",
        "skip = \"跳到正文\"\nextra_entries = \"首页\"\n",
    );
    scratch.write(
        "static/sep-i18n/en.toml",
        "skip = \"Skip\"\nextra_entries = \"Home\"\n",
    );
    scratch.write("templates/base.html", "{{ trans(key=\"i18n.skip\") }}");
    // 造一个真实的 zola.toml 交叉校验输入：键必须在词典里。
    scratch.write(
        "zola.toml",
        "[extra.sep.i18n.zh]\nskip = \"跳到主要内容\"\n",
    );
    scratch
}

#[test]
fn reports_key_and_reference_counts() {
    let scratch = healthy("ok");
    let (code, stdout, stderr) = scratch.run();
    assert_eq!(code, 0, "stderr={stderr}");
    // 2 个核心键；只引用了 skip；extra_entries 在 UNREFERENCED_ALLOW 里，因此 0 条 warn。
    assert_eq!(
        stdout.trim_end(),
        "i18n 校验通过：2 个核心键 + 0 个预设键，模板引用 1 个"
    );
    assert!(stderr.is_empty(), "白名单命中的键不该产生 warn：{stderr}");
}

#[test]
fn missing_key_in_en_fails_with_matching_wording() {
    let scratch = healthy("missing-en");
    // extra_entries 在 UNREFERENCED_ALLOW 里，因此本条只会产生"en 缺失"一个错误。
    scratch.write("static/sep-i18n/en.toml", "skip = \"Skip\"\n");
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: zh.toml 有键 extra_entries，en.toml 缺失"),
        "{stderr}"
    );
    assert!(stderr.contains("i18n 校验失败：1 项"), "{stderr}");
}

#[test]
fn missing_reference_in_dictionary_fails() {
    let scratch = healthy("missing-ref");
    scratch.write("templates/base.html", "{{ trans(key=\"i18n.nope\") }}");
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: templates/base.html: 引用 i18n.nope, zh.toml 缺失"),
        "{stderr}"
    );
    assert!(
        stderr.contains("error: templates/base.html: 引用 i18n.nope, en.toml 缺失"),
        "{stderr}"
    );
}

#[test]
fn unreferenced_key_outside_allowlist_is_an_error() {
    let scratch = healthy("unreferenced");
    scratch.write(
        "static/sep-i18n/zh.toml",
        "skip = \"跳到正文\"\nextra_entries = \"首页\"\nbrand_new = \"新键\"\n",
    );
    scratch.write(
        "static/sep-i18n/en.toml",
        "skip = \"Skip\"\nextra_entries = \"Home\"\nbrand_new = \"New\"\n",
    );
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: 键 brand_new 未被模板直接引用"),
        "{stderr}"
    );
}

#[test]
fn value_with_backslash_breaks_css_injection_and_fails() {
    let scratch = healthy("bad-value");
    scratch.write(
        "static/sep-i18n/zh.toml",
        "skip = \"跳到正文\"\nextra_entries = \"首\\页\"\n",
    );
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("zh.toml: 键 extra_entries 的值含双引号、反斜杠或换行"),
        "{stderr}"
    );
}

#[test]
fn zola_config_key_must_exist_in_dictionary() {
    let scratch = healthy("cfg-key");
    scratch.write(
        "zola.toml",
        "[extra.sep.i18n.zh]\nskip = \"跳到主要内容\"\nunknown_key = \"未知\"\n",
    );
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: zola.toml [extra.sep.i18n.*] 的键 unknown_key 不在主题词典中"),
        "{stderr}"
    );
}

#[test]
fn crlf_dictionaries_are_accepted() {
    let scratch = Scratch::new("crlf");
    scratch.write(
        "static/sep-i18n/zh.toml",
        "skip = \"跳到正文\"\r\nextra_entries = \"首页\"\r\n",
    );
    scratch.write(
        "static/sep-i18n/en.toml",
        "skip = \"Skip\"\r\nextra_entries = \"Home\"\r\n",
    );
    scratch.write("templates/base.html", "{{ trans(key=\"i18n.skip\") }}");
    let (code, stdout, stderr) = scratch.run();
    assert_eq!(code, 0, "stderr={stderr}");
    assert_eq!(
        stdout.trim_end(),
        "i18n 校验通过：2 个核心键 + 0 个预设键，模板引用 1 个"
    );
}

#[test]
fn json_mode_reports_numbers() {
    let scratch = healthy("json");
    let output = Command::new(BIN)
        .arg("--format")
        .arg("json")
        .arg("i18n")
        .arg("--root")
        .arg(&scratch.root)
        .output()
        .expect("sepctl 应能启动");
    assert_eq!(output.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&output.stdout))
        .expect("stdout 必须是合法 JSON");
    assert_eq!(value["status"], serde_json::json!("ok"));
    assert_eq!(value["keys"], serde_json::json!(2));
    assert_eq!(value["preset_keys"], serde_json::json!(0));
    assert_eq!(value["referenced"], serde_json::json!(1));
    assert_eq!(value["warnings"], serde_json::json!(0));
}

/// 仓库真实内容也要能过（等价性基线：52 个键、60 个引用、0 warn）。
/// 计数随 T-15（新增 `authors_index`／`authors_summary`／`authors_empty`）与
/// T-16（删除 `alert_*` 五键）变动；改词典或模板引用时两个数必须同步手改——
/// 这条断言的意义就是"键集变化必须被显式看见"。
#[test]
fn repository_corpus_passes() {
    // 集成测试的 cwd 是 package 目录（tools/sepctl），仓库根要往上两级。
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(BIN)
        .arg("i18n")
        .arg("--root")
        .arg(&repo_root)
        .output()
        .expect("sepctl 应能启动");
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim_end(),
        "i18n 校验通过：52 个核心键 + 10 个预设键，模板引用 60 个"
    );
}

/// 路径解析不该被 `--root` 之外的噪声影响：给一个不存在的根，要报缺词典而不是崩。
#[test]
fn missing_root_reports_missing_dictionaries() {
    let (code, _, stderr) = {
        let output = Command::new(BIN)
            .arg("i18n")
            .arg("--root")
            .arg(Path::new("definitely-missing-root"))
            .output()
            .expect("sepctl 应能启动");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    assert_eq!(code, 1);
    assert!(stderr.contains("缺少 static/sep-i18n/zh.toml"), "{stderr}");
    assert!(stderr.contains("缺少 static/sep-i18n/en.toml"), "{stderr}");
}
