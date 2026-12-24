//! `tools/gates.toml` 的解析、腿比对与自检（ARCH §5.1）。
//!
//! 为什么把门禁清单写成数据文件：PRD P0-04 要求"三条腿跑同一份清单"。
//! 复制 YAML 片段做不到"同一份"，只有让 CI 从 `sepctl gates --leg <leg> --format json`
//! 取动态 matrix，才真的只有一份真源。
//!
//! 安全边界：`gates.toml` 与 workflow 同属 PR 可控文件，动态 matrix **不构成**新的
//! 攻击面（PR 本来就能改 workflow）。所以这里不做签名/白名单校验那一套，
//! 只做两条有实际价值的自检：`run[0]` 必须在允许集内（防有人偷偷塞 `python3`/`bash`），
//! 以及每条必须有 `timeout_min`（防某条 gate 静默挂死一小时）。

use crate::format::Finding;
use crate::Error;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

/// CI 腿。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Leg {
    /// 主腿：全部 gate（含浏览器）。
    Linux,
    /// Windows 腿：除浏览器外的全部 gate。
    Windows,
    /// canary 腿：Zola latest，只跑文本门禁。
    Canary,
}

impl Leg {
    /// 全部腿（顺序即报告顺序）。
    pub const ALL: &'static [Leg] = &[Leg::Linux, Leg::Windows, Leg::Canary];

    /// TOML 里的字面量。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Canary => "canary",
        }
    }

    /// 从命令行字面量解析。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "linux" => Some(Self::Linux),
            "windows" => Some(Self::Windows),
            "canary" => Some(Self::Canary),
            _ => None,
        }
    }

    /// 该腿的 runner 表达式（`gates.yml` 用来决定 `runs-on`）。
    #[must_use]
    pub fn runner(self) -> &'static str {
        match self {
            Self::Windows => "windows-latest",
            Self::Linux | Self::Canary => "ubuntu-latest",
        }
    }
}

/// 一条门禁。
#[derive(Debug, Clone, Deserialize)]
pub struct Gate {
    /// 唯一 id；也用作 matrix 的显示名。
    pub id: String,
    /// 可执行命令数组；首元素必须是允许集内的可执行文件名。
    pub run: Vec<String>,
    /// 该 gate 归属的腿。
    pub legs: Vec<Leg>,
    /// 超时（分钟）。必填，缺失会被 `--verify` 拦下。
    #[serde(default)]
    pub timeout_min: Option<u32>,
    /// 人读说明。
    #[serde(default)]
    pub desc: Option<String>,
    /// 需要哪种产物（`none` / `public` / `pagefind`）。
    #[serde(default)]
    pub needs_artifact: Option<String>,
    /// 该 gate 运行前必须执行的一步（见 ARCH §8-4：pagefind 索引）。
    #[serde(default)]
    pub post_build: Option<Vec<String>>,
}

/// `gates.toml` 的顶层结构。
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    /// 全部 gate，顺序即执行顺序。
    #[serde(default)]
    pub gate: Vec<Gate>,
}

/// 当前预期的 gate 条数。
///
/// 14 → 15 是 T-PF 加的 `vendor-pins`（钉值守卫）；16 是 T19 加的 `no-legacy-scripts`；
/// 17 是加的 `clippy`（Rust lint 门禁，三腿同跑）。
/// 增减门禁时这条常量与 `tools/gates.toml` 头部注释必须一起改，`gates --verify` 会守。
pub const EXPECTED_GATE_COUNT: usize = 17;

/// 允许作为 `run[0]` 的可执行文件。
///
/// `rustup` 在 ARCH §5.1.2 的允许集里（某些腿需要 `rustup component add`），
/// 本轮没有 gate 用到它，但白名单必须覆盖到，否则未来加一条就要改代码。
pub const ALLOWED_EXECUTABLES: &[&str] = &["cargo", "zola", "pagefind", "git", "rustup"];

/// 任何位置都不得出现的可执行文件。
///
/// 这不是白名单的冗余：白名单只查 `run[0]`，而 `bash -c "python3 …"` 这种写法
/// `run[0]` 是 `bash`（会被白名单拦下），但 `cargo run -- shell python3` 之类的
/// 间接调用只能靠"任何位置出现即失败"来兜底。
pub const FORBIDDEN_EXECUTABLES: &[&str] = &[
    "python", "python3", "bash", "sh", "node", "nodejs", "bun", "npx", "npm", "yarn", "deno",
];

/// 腿之间**允许**存在的差异集合（ARCH §5.1 约束 1）。
///
/// 允许的差异**只有一项**：`browser`（linux 独有，理由见 gates.toml）。
/// 任何新增差异都必须显式登记在这里，否则 `--diff-legs` 会红——这是有意的：
/// 让"三腿跑同一份清单"这条不变量不可能被悄悄破坏。
pub const EXPECTED_LEG_DIFF: &[&str] = &["browser"];

impl Manifest {
    /// 读取并解析 `gates.toml`。
    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|error| Error::io(path, error))?;
        let manifest: Manifest =
            toml::from_str(&text).map_err(|error| Error::parse(path.display(), error))?;
        Ok(manifest)
    }

    /// 该腿要跑的全部 gate（保持文件里的顺序）。
    #[must_use]
    pub fn for_leg(&self, leg: Leg) -> Vec<&Gate> {
        self.gate
            .iter()
            .filter(|gate| gate.legs.contains(&leg))
            .collect()
    }

    /// 该腿要跑的全部 gate id。
    #[must_use]
    pub fn gate_ids(&self, leg: Leg) -> BTreeSet<String> {
        self.for_leg(leg)
            .into_iter()
            .map(|gate| gate.id.clone())
            .collect()
    }

    /// 自检：条数、超时、可执行文件白名单、id 唯一、腿非空。
    #[must_use]
    pub fn verify(&self) -> Vec<Finding> {
        let mut findings: Vec<Finding> = Vec::new();
        if self.gate.len() != EXPECTED_GATE_COUNT {
            findings.push(Finding::error(
                "gates/count",
                format!("门禁条数为 {}，应为 {EXPECTED_GATE_COUNT}", self.gate.len()),
            ));
        }

        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for gate in &self.gate {
            if !seen.insert(gate.id.as_str()) {
                findings.push(Finding::error(
                    format!("gates/duplicate-id:{}", gate.id),
                    format!("门禁 id 重复：{}", gate.id),
                ));
            }
            if gate.legs.is_empty() {
                findings.push(Finding::error(
                    format!("gates/empty-legs:{}", gate.id),
                    format!("{} 的 legs 为空，这条门禁永远不会跑", gate.id),
                ));
            }
            match gate.timeout_min {
                None => findings.push(Finding::error(
                    format!("gates/missing-timeout:{}", gate.id),
                    format!("{} 缺少 timeout_min", gate.id),
                )),
                Some(0) => findings.push(Finding::error(
                    format!("gates/zero-timeout:{}", gate.id),
                    format!("{} 的 timeout_min 为 0（无限等待）", gate.id),
                )),
                Some(_) => {}
            }
            if gate.run.is_empty() {
                findings.push(Finding::error(
                    format!("gates/empty-run:{}", gate.id),
                    format!("{} 的 run 为空", gate.id),
                ));
                continue;
            }
            let head = gate.run[0].as_str();
            if !ALLOWED_EXECUTABLES.contains(&head) {
                findings.push(Finding::error(
                    format!("gates/run-head:{}", gate.id),
                    format!(
                        "{} 的首个可执行文件 {head} 不在允许集 {{{}}} 内",
                        gate.id,
                        ALLOWED_EXECUTABLES.join(", ")
                    ),
                ));
            }
            for token in &gate.run {
                let bare = std::path::Path::new(token)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_else(|| token.clone());
                if FORBIDDEN_EXECUTABLES.contains(&bare.as_str())
                    || FORBIDDEN_EXECUTABLES.contains(&token.as_str())
                {
                    findings.push(Finding::error(
                        format!("gates/forbidden:{}", gate.id),
                        format!("{} 的 run 含被禁可执行文件 {token}", gate.id),
                    ));
                }
            }
        }
        findings
    }

    /// 腿之间的差异（有序对的差集）。
    #[must_use]
    pub fn diff_legs(&self) -> Vec<LegDiff> {
        let mut diffs = Vec::new();
        // 只输出无序对：差集是对称信息（only_in_left / only_in_right 各存一份），
        // 有序对会把同一组差异打印两遍，读的人会以为有两处不一致。
        for (index, left) in Leg::ALL.iter().enumerate() {
            for right in Leg::ALL.iter().skip(index + 1) {
                let left_ids = self.gate_ids(*left);
                let right_ids = self.gate_ids(*right);
                diffs.push(LegDiff {
                    left: *left,
                    right: *right,
                    only_in_left: left_ids.difference(&right_ids).cloned().collect(),
                    only_in_right: right_ids.difference(&left_ids).cloned().collect(),
                });
            }
        }
        diffs
    }

    /// 差异是否超出预期（超出即 `--diff-legs` 失败）。
    #[must_use]
    pub fn unexpected_diffs(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for diff in self.diff_legs() {
            for id in diff.only_in_left.iter().chain(diff.only_in_right.iter()) {
                if EXPECTED_LEG_DIFF.contains(&id.as_str()) {
                    continue;
                }
                findings.push(Finding::error(
                    format!("gates/unexpected-diff:{}:{}", diff.left.as_str(), id),
                    format!(
                        "{} 与 {} 的门禁差异出现非预期条目：{id}",
                        diff.left.as_str(),
                        diff.right.as_str()
                    ),
                ));
            }
        }
        findings
    }

    /// `--leg <L> --format json` 的输出体：`[{"id","run","timeout_min"}]`。
    ///
    /// 刻意只带这三个键：`gates.yml` 把它们直接喂给 `fromJSON` 当 matrix，
    /// 多余的键会让 matrix 展开多出无用列。
    #[must_use]
    pub fn matrix_json(&self, leg: Leg) -> serde_json::Value {
        serde_json::Value::Array(
            self.for_leg(leg)
                .into_iter()
                .map(|gate| {
                    serde_json::json!({
                        "id": gate.id,
                        "run": gate.run,
                        "timeout_min": gate.timeout_min,
                    })
                })
                .collect(),
        )
    }

    /// 人类可读的整份清单（`--leg` 不带 json 时输出）。
    #[must_use]
    pub fn describe(&self, leg: Leg) -> String {
        let mut lines = Vec::new();
        for (index, gate) in self.for_leg(leg).into_iter().enumerate() {
            let timeout = gate
                .timeout_min
                .map_or_else(|| "?".to_string(), |value| value.to_string());
            lines.push(format!(
                "{:>2}. {:<16} {} min  {}",
                index + 1,
                gate.id,
                timeout,
                gate.run.join(" ")
            ));
        }
        lines.join("\n")
    }

    /// Markdown 表格，供 `$GITHUB_STEP_SUMMARY`。
    #[must_use]
    pub fn summary_markdown(&self, leg: Leg) -> String {
        let mut lines = vec![
            format!("### 门禁清单（leg = {}）", leg.as_str()),
            String::new(),
            "| # | id | 超时 | 命令 |".to_string(),
            "| --- | --- | --- | --- |".to_string(),
        ];
        for (index, gate) in self.for_leg(leg).into_iter().enumerate() {
            let timeout = gate
                .timeout_min
                .map_or_else(|| "?".to_string(), |value| format!("{value} min"));
            lines.push(format!(
                "| {} | `{}` | {} | `{}` |",
                index + 1,
                gate.id,
                timeout,
                gate.run.join(" ")
            ));
        }
        lines.join("\n")
    }
}

/// 一条腿对的差异。
#[derive(Debug, Clone)]
pub struct LegDiff {
    /// 左腿。
    pub left: Leg,
    /// 右腿。
    pub right: Leg,
    /// 只在左腿出现的 gate id。
    pub only_in_left: Vec<String>,
    /// 只在右腿出现的 gate id。
    pub only_in_right: Vec<String>,
}

impl LegDiff {
    /// 人类可读的一行。
    #[must_use]
    pub fn describe(&self) -> String {
        let left = if self.only_in_left.is_empty() {
            "{}".to_string()
        } else {
            format!("{{{}}}", self.only_in_left.join(", "))
        };
        let right = if self.only_in_right.is_empty() {
            "{}".to_string()
        } else {
            format!("{{{}}}", self.only_in_right.join(", "))
        };
        format!(
            "{} - {} = {left}    {} - {} = {right}",
            self.left.as_str(),
            self.right.as_str(),
            self.right.as_str(),
            self.left.as_str()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Manifest {
        toml::from_str(text).expect("测试用 gates.toml 必须能解析")
    }

    const TWO: &str = r#"
[[gate]]
id = "build"
run = ["zola", "build"]
legs = ["linux", "windows", "canary"]
timeout_min = 2

[[gate]]
id = "browser"
run = ["cargo", "run", "--locked", "p", "sepctl", "--", "browser"]
legs = ["linux"]
timeout_min = 8
"#;

    #[test]
    fn for_leg_filters_and_keeps_order() {
        let manifest = parse(TWO);
        assert_eq!(manifest.for_leg(Leg::Linux).len(), 2);
        assert_eq!(manifest.for_leg(Leg::Windows).len(), 1);
        assert_eq!(manifest.for_leg(Leg::Canary)[0].id, "build");
    }

    #[test]
    fn matrix_json_has_exactly_three_keys() {
        let manifest = parse(TWO);
        let value = manifest.matrix_json(Leg::Windows);
        let first = &value[0];
        assert_eq!(first["id"], serde_json::json!("build"));
        assert_eq!(first["timeout_min"], serde_json::json!(2));
        assert_eq!(first.as_object().map_or(0, serde_json::Map::len), 3);
    }

    #[test]
    fn diff_legs_reports_browser_only() {
        let manifest = parse(TWO);
        let linux_windows = manifest
            .diff_legs()
            .into_iter()
            .find(|diff| diff.left == Leg::Linux && diff.right == Leg::Windows)
            .expect("必须存在 linux→windows");
        assert_eq!(linux_windows.only_in_left, vec!["browser".to_string()]);
        assert!(linux_windows.only_in_right.is_empty());
        assert!(manifest.unexpected_diffs().is_empty());
    }

    #[test]
    fn verify_flags_missing_timeout_and_bad_executable() {
        let manifest = parse(
            r#"
[[gate]]
id = "bad-timeout"
run = ["zola", "build"]
legs = ["linux"]

[[gate]]
id = "uses-python"
run = ["python3", "scripts/check-site.py"]
legs = ["linux"]
timeout_min = 1
"#,
        );
        let findings = manifest.verify();
        let messages: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
        assert!(
            messages
                .iter()
                .any(|m| m.contains("bad-timeout 缺少 timeout_min")),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("uses-python 的首个可执行文件 python3 不在允许集")),
            "{messages:?}"
        );
        // 条数不等于 17 也必须报出来。
        assert!(messages.iter().any(|m| m.contains("门禁条数为 2，应为 17")));
    }

    #[test]
    fn verify_flags_forbidden_token_anywhere_in_run() {
        let manifest = parse(
            r#"
[[gate]]
id = "sneaky"
run = ["cargo", "run", "--", "bash", "scripts/x.sh"]
legs = ["linux"]
timeout_min = 1
"#,
        );
        let findings = manifest.verify();
        assert!(findings
            .iter()
            .any(|f| f.message.contains("sneaky 的 run 含被禁可执行文件 bash")));
    }

    #[test]
    fn verify_flags_duplicate_id_and_empty_legs() {
        let manifest = parse(
            r#"
[[gate]]
id = "dup"
run = ["zola", "build"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "dup"
run = ["zola", "check"]
legs = []
timeout_min = 1
"#,
        );
        let findings = manifest.verify();
        assert!(findings
            .iter()
            .any(|f| f.message.contains("门禁 id 重复：dup")));
        assert!(findings
            .iter()
            .any(|f| f.message.contains("dup 的 legs 为空")));
    }

    #[test]
    fn leg_roundtrip() {
        for leg in Leg::ALL {
            assert_eq!(Leg::parse(leg.as_str()), Some(*leg));
        }
        assert_eq!(Leg::parse("macos"), None);
        assert_eq!(Leg::Windows.runner(), "windows-latest");
    }
}
