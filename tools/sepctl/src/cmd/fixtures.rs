//! `fixtures`：主题契约夹具（F1–F13）与 `jsonld`（F14）的共同驱动。
//!
//! 判定逻辑全在 `sepctl_core::fixtures`；这里只负责：起 `zola build`、把各 case 的
//! 诊断汇总、按 ARCH §3.1 打末行。这样单测不需要启动 zola。

use crate::proc;
use sepctl_core::exit::{EXIT_INTERNAL, EXIT_SKIPPED, EXIT_USAGE};
use sepctl_core::fixtures::{self, Assert, CaseOutcome, CaseSpec, Suite};
use sepctl_core::format::{Finding, OutputFormat, Reporter};
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;

/// 单次 `zola build` 的上限。演示站约 0.6 s；夹具站点更小，60 s 足够暴露挂死。
const BUILD_TIMEOUT: Duration = Duration::from_secs(60);

/// 打印用例表（`fixtures --list-cases` 的投影，就是 `CASES` 常量本身）。
#[must_use]
pub fn list_cases(suite: Suite, format: OutputFormat) -> u8 {
    let cases = fixtures::cases_of(suite);
    let assertions = fixtures::assertion_total(suite);
    let builds: usize = cases.iter().map(|case| case.build_count()).sum();
    if format == OutputFormat::Json {
        println!(
            "{}",
            json!({
                "suite": suite_name(suite),
                "cases": cases.iter().map(|case| json!({
                    "id": case.id,
                    "name": case.name,
                    "assertion_count": case.assertion_count(),
                    "build_count": case.build_count(),
                })).collect::<Vec<_>>(),
                "case_count": cases.len(),
                "assertion_count": assertions,
                "build_count": builds,
            })
        );
        return sepctl_core::exit::EXIT_OK;
    }
    println!("{:<5} {:<20} {:>4} {:>4}", "id", "name", "断言", "构建");
    for case in &cases {
        println!(
            "{:<5} {:<20} {:>4} {:>4}",
            case.id,
            case.name,
            case.assertion_count(),
            case.build_count()
        );
    }
    println!(
        "\n合计：{} 个用例 / {} 条断言 / {} 次 zola build",
        cases.len(),
        assertions,
        builds
    );
    sepctl_core::exit::EXIT_OK
}

/// 跑一个 suite。
#[allow(
    clippy::too_many_lines,
    reason = "夹具运行流程按准备、执行、汇总顺序线性展开，拆分会割裂阶段上下文"
)]
pub fn run_suite(
    suite: Suite,
    only: Option<&str>,
    keep: bool,
    zola: Option<PathBuf>,
    root: Option<PathBuf>,
    format: OutputFormat,
) -> u8 {
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    if !root.join("templates").is_dir() || !root.join("theme.toml").is_file() {
        eprintln!(
            "error: {} 下没有 templates/ 与 theme.toml；fixtures 必须在仓库根执行（或用 --root 指定）",
            root.display()
        );
        return EXIT_USAGE;
    }
    let zola = zola.map_or_else(|| "zola".to_string(), |path| path.display().to_string());
    if proc::which(&zola).is_none() {
        // 环境缺失（没有 zola）→ 显式跳过（3），不伪装成内部错误；
        // stderr 已写明原因，CI 上能一眼看出是环境问题而不是主题坏了。
        eprintln!("error: 找不到 zola 可执行文件（{zola}）；用 --zola 指定或把 zola 放进 PATH");
        return EXIT_SKIPPED;
    }

    let selected: Vec<&'static CaseSpec> = fixtures::cases_of(suite)
        .into_iter()
        .filter(|case| match only {
            None => true,
            Some(needle) => case.id == needle || case.name == needle,
        })
        .collect();
    if selected.is_empty() {
        eprintln!("error: --only {only:?} 没有匹配任何一个 case");
        return EXIT_USAGE;
    }
    let planned_assertions: usize = selected.iter().map(|case| case.assertion_count()).sum();
    let planned_builds: usize = selected.iter().map(|case| case.build_count()).sum();

    let tmp = match fixtures::scratch_dir() {
        Ok(tmp) => tmp,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };
    let theme = match fixtures::materialize_theme(&root, tmp.path()) {
        Ok(theme) => theme,
        Err(error) => {
            eprintln!("error: {error}");
            return error.exit_code();
        }
    };

    let mut outcomes: Vec<CaseOutcome> = Vec::new();
    for case in selected {
        let case_site = match fixtures::provision_site(tmp.path(), &theme, case) {
            Ok(case_site) => case_site,
            Err(error) => {
                eprintln!("error: {error}");
                return error.exit_code();
            }
        };
        let mut findings: Vec<Finding> = Vec::new();
        for phase in case.phases {
            if let Err(error) = fixtures::apply_phase(&case_site, phase) {
                eprintln!("error: {error}");
                return error.exit_code();
            }
            let tolerable = phase.assertions.iter().any(|assertion| {
                matches!(
                    assertion.check,
                    Assert::BuildFailsOrTreeClean(_) | Assert::BuildFailsWith(_)
                )
            });
            let mut build_failed = false;
            let mut build_stderr = String::new();
            if phase.build {
                match proc::run_with_timeout(
                    &case_site,
                    &zola,
                    &["build".to_string()],
                    BUILD_TIMEOUT,
                ) {
                    Ok(output) if !output.success() => {
                        build_failed = true;
                        build_stderr.clone_from(&output.stderr);
                        if !tolerable {
                            findings.push(Finding::error(
                                format!("fixtures/{}-build", case.id),
                                format!(
                                    "{}-build：zola build 失败（退出码 {:?}）：{}",
                                    case.id,
                                    output.code,
                                    output.stderr_tail()
                                ),
                            ));
                            // 构建挂了，后续断言只会刷一屏"缺少产物"，没有信息量。
                            continue;
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        eprintln!("error: {error}");
                        return error.exit_code();
                    }
                }
            }
            findings.extend(
                fixtures::evaluate_with_output(&case_site, phase, build_failed, &build_stderr)
                    .findings,
            );
        }
        outcomes.push(CaseOutcome {
            id: case.id,
            name: case.name,
            findings,
        });
    }

    let passed = outcomes.iter().filter(|outcome| outcome.passed()).count();
    let mut reporter = Reporter::new(format);
    for outcome in &outcomes {
        reporter.extend(outcome.findings.clone());
    }

    if keep {
        // `keep()` 交出所有权：临时目录不再被 Drop 删除，便于事后排查。
        let kept = tmp.keep();
        eprintln!("保留夹具目录：{}", kept.display());
    }

    let payload = json!({
        "suite": suite_name(suite),
        "cases": outcomes.iter().map(|outcome| json!({
            "id": outcome.id,
            "name": outcome.name,
            "status": if outcome.passed() { "pass" } else { "fail" },
        })).collect::<Vec<_>>(),
        "case_count": outcomes.len(),
        "passed": passed,
        "assertion_count": planned_assertions,
        "build_count": planned_builds,
    });

    match suite {
        Suite::Fixtures => reporter.finish(
            "fixture 构建通过",
            &format!("\nfixture 构建失败：{} 项", reporter.error_count()),
            Some(payload),
        ),
        Suite::Jsonld => reporter.finish(
            "JSON-LD 转义 fixture 通过",
            &format!("\nJSON-LD 转义 fixture 失败：{} 项", reporter.error_count()),
            Some(payload),
        ),
    }
}

/// 供 `jsonld` 子命令使用的便捷入口。
pub fn run_jsonld(
    keep: bool,
    zola: Option<PathBuf>,
    root: Option<PathBuf>,
    format: OutputFormat,
) -> u8 {
    run_suite(Suite::Jsonld, None, keep, zola, root, format)
}

/// suite 的名字（报告用）。
fn suite_name(suite: Suite) -> &'static str {
    match suite {
        Suite::Fixtures => "fixtures",
        Suite::Jsonld => "jsonld",
    }
}

const _: () = {
    // 编译期提醒：期望值与 core 必须同源，改一处忘另一处会在这里红。
    assert!(fixtures::FIXTURES_CASE_COUNT == 32);
    assert!(fixtures::FIXTURES_ASSERTION_COUNT == 195);
    assert!(fixtures::JSONLD_ASSERTION_COUNT == 4);
    assert!(EXIT_SKIPPED == 3 && EXIT_INTERNAL == 4);
};
