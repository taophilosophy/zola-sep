//! `tools/gates.toml` 的解析、腿比对与自检（ARCH §5.1）。
//!
//! 为什么把门禁清单写成数据文件：PRD P0-04 要求"三条腿跑同一份清单"。
//! 复制 YAML 片段做不到"同一份"，只有让 CI 从 `sepctl gates --leg <leg> --format json`
//! 取动态 matrix，才真的只有一份真源。
//!
//! 安全边界：`gates.toml` 与 workflow 同属 PR 可控文件，但清单里的命令字符串
//! 绝不进入 shell 文本：workflow 的 matrix 只带 `id` / `timeout_min`，执行固定调用
//! `sepctl gates --run --leg <leg> --only <id>`，`leg` 与 `id` 经 step `env:` 传入，
//! 由 Rust `Command` 参数数组直跑（SEC-084-02）。
//! 清单层自检由 `--verify` 执行：条数等于 `EXPECTED_GATE_COUNT`、每条必须有
//! `timeout_min`（防静默挂死一小时）、`run[0]` 在允许集内、任何位置无被禁可执行文件、
//! gate id 仅 `[a-z0-9-]+`、`run` token 不含 shell 元字符。

use crate::Error;
use crate::format::Finding;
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
            Self::Linux | Self::Canary => "ubuntu-26.04",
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

impl Gate {
    /// 与命令执行安全相关的自检：id 形态 + `run` token 不得含 shell 元字符。
    ///
    /// `Manifest::verify` 与 `execute` 共用这一份判定，避免两处口径漂移。
    #[must_use]
    pub fn safety_violations(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        if !is_valid_gate_id(&self.id) {
            findings.push(Finding::error(
                format!("gates/invalid-id:{}", self.id),
                format!("门禁 id {:?} 非法：只允许 {GATE_ID_PATTERN}", self.id),
            ));
        }
        for (index, token) in self.run.iter().enumerate() {
            if let Some(bad) = shell_metacharacter(token) {
                findings.push(Finding::error(
                    format!("gates/shell-meta:{}:{}", self.id, index),
                    format!(
                        "{} 的 run[{index}] 含 shell 元字符 {bad:?}（token：{token:?}）；gates.toml 的 run 由 Command 参数数组直跑，禁止可能被 shell 解释的字符",
                        self.id
                    ),
                ));
            }
        }
        findings
    }
}

/// 当前预期的 gate 条数。
///
/// 14 → 15 是 T-PF 加的 `vendor-pins`（钉值守卫）；16 是 T19 加的 `no-legacy-scripts`；
/// 17 是加的 `clippy`（Rust lint 门禁，三腿同跑）；18 是 specs/086 T-27 加的
/// `assets-sync`（模板／CSS 引用的静态资源存在性）；19 是 T-32 加的 `gallery-check`
/// （官方画廊收录条件）；20 是 `root-dir`；21 是 `fmt`（`cargo fmt --check`）；22 是
/// 本轮新增的 `test`（`cargo test --workspace`，与 clippy 同扩到全 workspace）；
/// 23 是 `sitemap-budget`（30k URL 拆分阈值预警）；24 是 `doc`（`cargo doc --no-deps`，
/// 三腿同跑，配合 `rustdocflags = ["-D", "warnings"]`）。
/// 增减门禁时这条常量与 `tools/gates.toml` 头部注释必须一起改，`gates --verify` 会守。
pub const EXPECTED_GATE_COUNT: usize = 24;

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

/// gate id 允许的字符集（用于错误消息与实现口径）。
pub const GATE_ID_PATTERN: &str = "[a-z0-9-]+";

/// gate id 是否合法：非空且仅含小写 ASCII 字母、数字、连字符。
///
/// id 会出现在 matrix、作业名与 `--only` 参数里；收窄字符集避免异常 id
/// 污染 workflow 表达式、日志或命令行。
#[must_use]
pub fn is_valid_gate_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// 返回 token 中第一个 shell 元字符/控制字符；全部安全时为 `None`。
///
/// 由 `Command` 参数数组执行时这些字符不会被 shell 解释，但 `gates.toml` 是
/// PR 可控文件，且历史 workflow 曾把 `run` 数组拼接后插值进 shell（SEC-084-02）。
/// 这里在清单层直接拒绝 ``; & | ` $ ( ) < > " '`` 与控制字符（含换行/回车/NUL），
/// 防止任何调用方再把 token 交给 shell。
#[must_use]
pub fn shell_metacharacter(token: &str) -> Option<char> {
    token.chars().find(|ch| {
        ch.is_control()
            || matches!(
                ch,
                ';' | '&' | '|' | '`' | '$' | '(' | ')' | '<' | '>' | '"' | '\''
            )
    })
}

/// 腿之间**允许**存在的差异集合（ARCH §5.1 约束 1）。
///
/// 允许的差异**只有一项**：`browser`（linux 独有，理由见 gates.toml）。
/// 任何新增差异都必须显式登记在这里，否则 `--diff-legs` 会红——这是有意的：
/// 让"三腿跑同一份清单"这条不变量不可能被悄悄破坏。
pub const EXPECTED_LEG_DIFF: &[&str] = &["browser"];

impl Manifest {
    /// 读取并解析 `gates.toml`。
    ///
    /// # Errors
    ///
    /// 文件不可读或 TOML 解析失败时返回错误。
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

    /// 自检：条数、超时、可执行文件白名单、id 合法且唯一、run 无 shell 元字符、腿非空。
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
            findings.extend(gate.safety_violations());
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
            let Some(first_token) = gate.run.first() else {
                findings.push(Finding::error(
                    format!("gates/empty-run:{}", gate.id),
                    format!("{} 的 run 为空", gate.id),
                ));
                continue;
            };
            let head = first_token.as_str();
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
                    .map_or_else(|| token.clone(), |stem| stem.to_string_lossy().into_owned());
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
            for right in Leg::ALL.iter().skip(index.saturating_add(1)) {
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

    /// `--run` 的门禁选择：先按 `only` 收敛到指定 id，再应用 `except`。
    ///
    /// 语义：
    ///   * `only = Some(id)` 必须命中该腿上的某条 gate；写错、不在该腿、id 非法都报错；
    ///   * `only` 命中的 gate 又被 `except` 排除也报错（避免"指定了却静默跑 0 条"）；
    ///   * 未给 `only` 时只应用 `except`。
    ///
    /// # Errors
    ///
    /// `--only` 形状非法、不在该腿或已被 `--except` 排除时返回错误文本。
    pub fn select_for_run(
        &self,
        leg: Leg,
        except: &[String],
        only: Option<&str>,
    ) -> Result<Vec<&Gate>, String> {
        if let Some(id) = only
            && !is_valid_gate_id(id)
        {
            return Err(format!(
                "--only {id:?} 不是合法 gate id（只允许 {GATE_ID_PATTERN}）"
            ));
        }
        let mut selected: Vec<&Gate> = self.for_leg(leg);
        if let Some(id) = only {
            selected.retain(|gate| gate.id == id);
            if selected.is_empty() {
                return Err(format!(
                    "--only {id:?} 不在腿 {} 上，或不存在",
                    leg.as_str()
                ));
            }
            selected.retain(|gate| !except.iter().any(|skip| skip == &gate.id));
            if selected.is_empty() {
                return Err(format!("--only {id:?} 被 --except 排除，没有可执行的门禁"));
            }
        } else {
            selected.retain(|gate| !except.iter().any(|skip| skip == &gate.id));
        }
        Ok(selected)
    }

    /// `--leg <L> --format json` 的输出体：`[{"id","timeout_min"}]`。
    ///
    /// 刻意只带这两个键：`gates.yml` 把它们直接喂给 `fromJSON` 当 matrix。
    /// `run` 命令数组不再进入 workflow 表达式上下文（SEC-084-02）——执行层只拿
    /// `id` 调 `sepctl gates --run --only <id>`，由 Rust 以参数数组直跑。
    #[must_use]
    pub fn matrix_json(&self, leg: Leg) -> serde_json::Value {
        serde_json::Value::Array(
            self.for_leg(leg)
                .into_iter()
                .map(|gate| {
                    serde_json::json!({
                        "id": gate.id,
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
                index.saturating_add(1),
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
                index.saturating_add(1),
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
    fn matrix_json_has_exactly_needed_keys() {
        let manifest = parse(TWO);
        let value = manifest.matrix_json(Leg::Windows);
        let first = &value[0];
        assert_eq!(first["id"], serde_json::json!("build"));
        assert_eq!(first["timeout_min"], serde_json::json!(2));
        assert_eq!(first.as_object().map_or(0, serde_json::Map::len), 2);
        assert!(
            first.get("run").is_none(),
            "matrix 不得携带 run 数组（SEC-084-02）"
        );
    }

    #[test]
    fn select_for_run_only_and_except_semantics() {
        let manifest = parse(TWO);
        let only = manifest
            .select_for_run(Leg::Linux, &[], Some("browser"))
            .expect("browser 在 linux 腿上必须命中");
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].id, "browser");

        let except = manifest
            .select_for_run(Leg::Linux, &["browser".to_string()], None)
            .expect("排除 browser 后应剩 build");
        assert_eq!(
            except
                .iter()
                .map(|gate| gate.id.as_str())
                .collect::<Vec<_>>(),
            vec!["build"]
        );

        assert!(
            manifest
                .select_for_run(Leg::Windows, &[], Some("browser"))
                .is_err(),
            "browser 不在 windows 腿上，必须报错而不是静默 0 条"
        );
        assert!(
            manifest
                .select_for_run(Leg::Linux, &[], Some("missing"))
                .is_err()
        );
        assert!(
            manifest
                .select_for_run(Leg::Linux, &["build".to_string()], Some("build"))
                .is_err()
        );
        assert!(
            manifest
                .select_for_run(Leg::Linux, &[], Some("bad_id"))
                .is_err()
        );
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
        assert_eq!(linux_windows.only_in_right, Vec::<String>::new());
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
        // 条数不等于 EXPECTED_GATE_COUNT 也必须报出来（不写死数字：门禁会增删）。
        let expected = format!("门禁条数为 2，应为 {EXPECTED_GATE_COUNT}");
        assert!(
            messages.iter().any(|m| m.contains(&expected)),
            "{messages:?}"
        );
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
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("sneaky 的 run 含被禁可执行文件 bash"))
        );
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
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("门禁 id 重复：dup"))
        );
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("dup 的 legs 为空"))
        );
    }

    #[test]
    fn verify_rejects_shell_metacharacters_in_run_tokens() {
        let manifest = parse(
            r#"
[[gate]]
id = "semi"
run = ["zola", "build; id"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "andand"
run = ["zola", "build && id"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "oror"
run = ["zola", "build || id"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "pipe"
run = ["zola", "build | id"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "backtick"
run = ["zola", "`id`"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "subst"
run = ["zola", "$(id)"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "redirect-out"
run = ["zola", "build > out"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "redirect-in"
run = ["zola", "build < in"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "newline"
run = ["zola", "build\nid"]
legs = ["linux"]
timeout_min = 1
"#,
        );
        let findings = manifest.verify();
        let meta: Vec<&Finding> = findings
            .iter()
            .filter(|finding| finding.code.starts_with("gates/shell-meta"))
            .collect();
        assert_eq!(meta.len(), 9, "{findings:?}");
        for id in [
            "semi",
            "andand",
            "oror",
            "pipe",
            "backtick",
            "subst",
            "redirect-out",
            "redirect-in",
            "newline",
        ] {
            assert!(
                meta.iter().any(|finding| finding
                    .message
                    .starts_with(&format!("{id} 的 run[1] 含 shell 元字符"))),
                "缺少 {id} 的元字符告警：{meta:?}"
            );
        }
        // 干净清单不应触发元字符告警。
        assert!(
            parse(TWO)
                .verify()
                .iter()
                .all(|finding| !finding.code.starts_with("gates/shell-meta"))
        );
    }

    #[test]
    fn verify_rejects_invalid_gate_ids() {
        let manifest = parse(
            r#"
[[gate]]
id = "Upper"
run = ["zola", "build"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "bad_id"
run = ["zola", "build"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = "bad id"
run = ["zola", "build"]
legs = ["linux"]
timeout_min = 1

[[gate]]
id = ""
run = ["zola", "build"]
legs = ["linux"]
timeout_min = 1
"#,
        );
        let findings = manifest.verify();
        let invalid: Vec<&Finding> = findings
            .iter()
            .filter(|finding| finding.code.starts_with("gates/invalid-id"))
            .collect();
        assert_eq!(invalid.len(), 4, "{findings:?}");
        for finding in invalid {
            assert!(
                finding.message.contains("非法") && finding.message.contains(GATE_ID_PATTERN),
                "{}",
                finding.message
            );
        }
    }

    fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
    }

    #[test]
    fn repo_manifest_passes_verify() {
        let manifest = Manifest::load(&repo_root().join("tools").join("gates.toml"))
            .expect("本仓 tools/gates.toml 必须可读且可解析");
        let findings = manifest.verify();
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(manifest.gate.len(), EXPECTED_GATE_COUNT);
    }

    #[test]
    fn gates_workflow_does_not_interpolate_run_array_into_shell() {
        let workflow = std::fs::read_to_string(
            repo_root()
                .join(".github")
                .join("workflows")
                .join("gates.yml"),
        )
        .expect("读取 gates.yml");
        assert!(
            !workflow.contains("join(matrix.run"),
            "gates.yml 不得把 matrix.run 拼进 shell（SEC-084-02）"
        );
        assert!(
            !workflow.contains("matrix.run"),
            "matrix 不应再携带 run 字段"
        );
        assert!(
            !workflow.contains("run: ${{"),
            "不得把 Actions 表达式直接内联到 run: 后面，改用 step env"
        );
        assert!(
            workflow.contains("--run --leg \"$LEG\" --only \"$GATE_ID\""),
            "执行门禁必须走固定命令 sepctl gates --run --leg \"$LEG\" --only \"$GATE_ID\""
        );
        assert!(workflow.contains("GATE_ID: ${{ matrix.id }}"));
        assert!(workflow.contains("LEG: ${{ inputs.leg }}"));
    }

    #[test]
    fn leg_roundtrip() {
        for leg in Leg::ALL {
            assert_eq!(Leg::parse(leg.as_str()), Some(*leg));
        }
        assert_eq!(Leg::parse("macos"), None);
        assert_eq!(Leg::Linux.runner(), "ubuntu-26.04");
        assert_eq!(Leg::Windows.runner(), "windows-latest");
        assert_eq!(Leg::Canary.runner(), "ubuntu-26.04");
    }
}
