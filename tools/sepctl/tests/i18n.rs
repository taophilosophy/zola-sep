#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "集成测试直接以断言、索引与算式表达期望，失败即测试失败"
)]
//! `sepctl i18n` 的端到端测试：在临时仓库骨架里造词典与模板，断言输出数字。
//!
//! 三个数字是等价性的判据（ARCH §6.8）：键数、模板引用数、warn 条数。
//! 这里用合成语料而不是依赖仓库真实内容——真实内容会被 T08/T15 改动（新增
//! `breadcrumbs`、`search_loading` 等键），用它作断言会让本测试随主题演进失效。
//!
//! 3.2 起主题词典不再落 `static/sep-i18n/*.toml`，而是 `theme.toml` 的
//! `[extra.sep.i18n_defaults.<lang>]`（预设词典在 `preset_i18n_defaults`），
//! 所以合成语料写 theme.toml 而不是 static 下的 toml 文件。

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
                .map_or_default(|delta| delta.as_nanos())
        ));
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

    /// 把两份词典写进 `theme.toml` 的 `[extra.sep.i18n_defaults.*]`。
    fn theme_dicts(&self, zh_body: &str, en_body: &str) {
        self.write(
            "theme.toml",
            &format!(
                "[extra.sep.i18n_defaults.zh]\n{zh_body}\n[extra.sep.i18n_defaults.en]\n{en_body}\n"
            ),
        );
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
    scratch.theme_dicts(
        "skip = \"跳到正文\"\nextra_entries = \"首页\"\n",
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
    scratch.write(
        "theme.toml",
        "[extra.sep.i18n_defaults.zh]\nskip = \"跳到正文\"\nextra_entries = \"首页\"\n[extra.sep.i18n_defaults.en]\nskip = \"Skip\"\n",
    );
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: i18n_defaults.zh 有键 extra_entries，i18n_defaults.en 缺失"),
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
        stderr.contains("error: templates/base.html: 引用 i18n.nope, zh 词典缺失"),
        "{stderr}"
    );
    assert!(
        stderr.contains("error: templates/base.html: 引用 i18n.nope, en 词典缺失"),
        "{stderr}"
    );
}

#[test]
fn unreferenced_key_outside_allowlist_is_an_error() {
    let scratch = healthy("unreferenced");
    scratch.theme_dicts(
        "skip = \"跳到正文\"\nextra_entries = \"首页\"\nbrand_new = \"新键\"\n",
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
    scratch.theme_dicts(
        "skip = \"跳到正文\"\nextra_entries = \"首\\\\页\"\n",
        "skip = \"Skip\"\nextra_entries = \"Home\"\n",
    );
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("extra.sep.i18n_defaults.zh 的键 extra_entries 的值含双引号、反斜杠或换行"),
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
fn missing_theme_toml_is_reported_and_legacy_static_dict_is_not_read() {
    let scratch = Scratch::new("no-theme");
    scratch.write(
        "static/sep-i18n/zh.toml",
        "skip = \"旧位置的词典不再被当作主题词典\"\n",
    );
    scratch.write("templates/base.html", "{{ trans(key=\"i18n.skip\") }}");
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("error: 缺少 theme.toml（主题词典已迁入 [extra.sep.i18n_defaults.<lang>]"),
        "{stderr}"
    );
    // 旧 static/sep-i18n 不再被读取，因此两个语言的词典都报缺失引用。
    assert!(
        stderr.contains("templates/base.html: 引用 i18n.skip, zh 词典缺失"),
        "{stderr}"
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

/// 仓库真实内容也要能过（等价性基线：53 个键、61 个引用、0 warn）。
/// 计数随 T-15（新增 `authors_index`／`authors_summary`／`authors_empty`）、
/// T-16（删除 `alert_*` 五键）与阅读时长/字数功能（新增 `word_count`）变动；
/// 改词典或模板引用时两个数必须同步手改——这条断言的意义就是"键集变化必须被显式看见"。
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
        "i18n 校验通过：53 个核心键 + 12 个预设键，模板引用 61 个"
    );
}

#[test]
fn config_toml_fallback_is_validated_like_zola_toml() {
    let scratch = healthy("cfg-fallback");
    fs::remove_file(scratch.root.join("zola.toml")).expect("删 zola.toml");
    scratch.write("config.toml", "[translations]\nskip = \"bad\\\\value\"\n");
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(
        stderr.contains("config.toml [translations] 的键 skip 的值含双引号、反斜杠或换行"),
        "{stderr}"
    );
}

#[test]
fn unknown_official_translation_key_is_warning_only() {
    let scratch = healthy("official-unknown");
    scratch.write(
        "zola.toml",
        "[extra.sep.i18n.zh]\nskip = \"跳到主要内容\"\n\n[translations]\nsite_only_key = \"site own\"\n",
    );
    let (code, stdout, stderr) = scratch.run();
    assert_eq!(code, 0, "stderr={stderr}");
    let combined = format!("{stdout}{stderr}");
    assert!(
        combined.contains("site_only_key") && combined.contains("不在主题词典中"),
        "stdout={stdout} stderr={stderr}"
    );
}

#[test]
fn malformed_translations_table_is_an_error() {
    let scratch = healthy("bad-table");
    scratch.write(
        "zola.toml",
        "translations = \"not a table\"\n\n[extra.sep.i18n.zh]\nskip = \"跳到主要内容\"\n",
    );
    let (code, _, stderr) = scratch.run();
    assert_eq!(code, 1, "stderr={stderr}");
    assert!(stderr.contains("必须是表"), "{stderr}");
}

/// 路径解析不该被 `--root` 之外的噪声影响：给一个不存在的根，要报缺 theme.toml 而不是崩。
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
    assert!(stderr.contains("缺少 theme.toml"), "{stderr}");
}
