//! SEC-084-01 回归：GitBook 暂存拒绝含反斜杠文件名，禁止写出 content/ 之外。
#![cfg(unix)]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "集成测试中允许直接使用断言与固定偏移"
)]

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_root(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "sep-gitbook-sec084-{name}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("建临时目录");
    root
}

#[test]
fn rejects_backslash_path_that_would_escape_content_root() {
    let root = temp_root("backslash");
    let source = root.join("book");
    fs::create_dir_all(&source).expect("建源目录");
    // Unix 普通文件名里的反斜杠在暂存时会被解释成路径分隔符：
    // `x\..\..\escaped` → `x/../../escaped`，旧实现会写出 content/ 之外。
    let evil_dir = source.join("x\\..\\..\\escaped");
    fs::create_dir_all(&evil_dir).expect("建反斜杠目录");
    fs::write(evil_dir.join("page.md"), "# Escaped\n").expect("写恶意页");
    fs::write(source.join("README.md"), "# Home\n").expect("写首页");
    let out = root.join("content");
    let static_dir = root.join("static");
    let error = sepctl_site::gitbook::stage_gitbook(&source, &out, &static_dir)
        .expect_err("含反斜杠文件名必须被拒绝");
    assert!(
        error.contains("反斜杠") || error.contains("控制字符") || error.contains("非法组件"),
        "{error}"
    );
    assert!(!root.join("escaped").exists(), "不得写出 content/ 之外");
    assert!(!root.join("escaped").join("page.md").exists());
    assert!(!out.exists(), "校验失败不得清理或创建输出目录");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_backslash_markdown_filename() {
    let root = temp_root("backslash-file");
    let source = root.join("book");
    fs::create_dir_all(&source).expect("建源目录");
    // 普通文件名中的反斜杠同样会被转成路径分隔符：`x\..\..\escaped.md`
    // → `x/../../escaped.md`，旧实现可直接写到 content/ 的父目录。
    fs::write(source.join("x\\..\\..\\escaped.md"), "# Escaped\n").expect("写恶意文件");
    fs::write(source.join("README.md"), "# Home\n").expect("写首页");
    let out = root.join("content");
    let static_dir = root.join("static");
    let error = sepctl_site::gitbook::stage_gitbook(&source, &out, &static_dir)
        .expect_err("含反斜杠文件名必须被拒绝");
    assert!(
        error.contains("反斜杠") || error.contains("控制字符") || error.contains("非法组件"),
        "{error}"
    );
    assert!(!root.join("escaped.md").exists(), "不得写出 content/ 之外");
    assert!(!out.exists(), "校验失败不得清理或创建输出目录");
    let _ = fs::remove_dir_all(&root);
}
