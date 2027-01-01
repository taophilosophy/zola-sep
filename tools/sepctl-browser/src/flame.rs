//! CDP CPU Profile（火焰图）采集后的聚合与 SVG 输出。
//!
//! 设计取舍：
//! 1. **纯函数解析**：输入是 `Profiler.stop` 返回的 Profile JSON（可序列化为
//!    `serde_json::Value`），便于脱离浏览器单测；
//! 2. **忙时口径**：排除 `(idle)` 叶子后的样本算 busy；`(program)`（原生解析／布局／
//!    绘制）保留为独立帧，因为它是浏览器内部工作，不是可删的 JS；
//! 3. **折叠栈用微秒**：CDP `timeDeltas` 是微秒，保留整数微秒，避免采样间隔换算误差；
//! 4. **聚合输出**：每页 folded / SVG、按视口的聚合 folded / SVG，以及 `flame-summary.json`。

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// 一次性能采样加载的火焰图输入。
#[derive(Debug, Clone)]
pub struct FlameInput {
    /// 稳定 id（`<route> <viewport> <theme>`）。
    pub id: String,
    /// 路由。
    pub route: String,
    /// 视口（`WxH`）。
    pub viewport: String,
    /// 主题。
    pub theme: String,
    /// 节流条件（`slow4g+cpu4x` / `none`）。
    pub throttle: String,
    /// 加载耗时（毫秒；含就绪与采样窗口）。
    pub elapsed_ms: u64,
    /// `Profiler.stop` 返回的原始 Profile JSON。
    pub profile: Value,
}

/// 单帧定位。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    function: String,
    file: String,
    line: u32,
}

impl Frame {
    fn label(&self) -> String {
        if self.file.is_empty() {
            self.function.clone()
        } else if self.line > 0 {
            format!("{} @ {}:{}", self.function, self.file, self.line)
        } else {
            format!("{} @ {}", self.function, self.file)
        }
    }
}

#[derive(Debug, Clone)]
struct NodeInfo {
    frame: Frame,
    children: Vec<i64>,
}

/// 解析后的单个 Profile。
#[derive(Debug, Clone, Default)]
pub struct ParsedProfile {
    /// 全部采样微秒（含 idle）。
    pub total_us: u64,
    /// `(idle)` 采样微秒。
    pub idle_us: u64,
    /// 忙时微秒（`total_us - idle_us`）。
    pub busy_us: u64,
    /// `(program)` 自耗时微秒。
    pub program_us: u64,
    /// 样本数。
    pub samples: usize,
    /// 节点数。
    pub nodes: usize,
    /// 折叠栈：`root>…>leaf` → 微秒（忙时；已排除 `(root)`／`(idle)`）。
    pub folded: BTreeMap<String, u64>,
    /// 叶子自耗时：`(function, file, line)` → 微秒。
    pub self_by_leaf: BTreeMap<(String, String, u32), u64>,
}

/// 解析单个调用树节点。
fn parse_node(node: &Value) -> Result<(i64, NodeInfo), String> {
    let id = node
        .get("id")
        .and_then(Value::as_i64)
        .ok_or_else(|| "Profile 节点缺 id".to_string())?;
    let call_frame = node
        .get("callFrame")
        .ok_or_else(|| format!("节点 {id} 缺 callFrame"))?;
    let raw_function = call_frame
        .get("functionName")
        .and_then(Value::as_str)
        .unwrap_or("");
    let function = if raw_function.is_empty() {
        "(anonymous)".to_string()
    } else {
        raw_function.to_string()
    };
    let raw_url = call_frame.get("url").and_then(Value::as_str).unwrap_or("");
    let raw_line = call_frame
        .get("lineNumber")
        .and_then(Value::as_i64)
        .unwrap_or(-1);
    let line = if raw_line >= 0 {
        raw_line
            .checked_add(1)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(u32::MAX)
    } else {
        0
    };
    let frame = Frame {
        function,
        file: short_file(raw_url),
        line,
    };
    let children = node
        .get("children")
        .and_then(Value::as_array)
        .map_or_default(|items| items.iter().filter_map(Value::as_i64).collect());
    Ok((id, NodeInfo { frame, children }))
}

/// 解析一份 Profile JSON。
///
/// # Errors
///
/// 缺 `nodes`／节点缺 `id` 或 `callFrame` 时返回错误；`samples`／`timeDeltas`
/// 缺失按空处理（空 profile 不报错，但 busy 为 0）。
pub fn parse_profile(profile: &Value) -> Result<ParsedProfile, String> {
    let nodes_value = profile
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| "Profile 缺 nodes 数组".to_string())?;
    let mut nodes: BTreeMap<i64, NodeInfo> = BTreeMap::new();
    for node in nodes_value {
        let (id, info) = parse_node(node)?;
        nodes.insert(id, info);
    }
    let mut parent: BTreeMap<i64, i64> = BTreeMap::new();
    for (id, info) in &nodes {
        for child in &info.children {
            parent.insert(*child, *id);
        }
    }
    let samples = profile
        .get("samples")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let deltas = profile
        .get("timeDeltas")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut parsed = ParsedProfile {
        samples: samples.len(),
        nodes: nodes.len(),
        ..ParsedProfile::default()
    };
    let mut self_by_node: BTreeMap<i64, u64> = BTreeMap::new();
    for (index, sample) in samples.iter().enumerate() {
        let Some(node_id) = sample.as_i64() else {
            continue;
        };
        let delta = deltas.get(index).and_then(Value::as_i64).unwrap_or(0);
        if delta <= 0 {
            continue;
        }
        let delta = u64::try_from(delta).unwrap_or(0);
        parsed.total_us = parsed.total_us.saturating_add(delta);
        let frames = stack_of(node_id, &nodes, &parent);
        let idle = frames
            .last()
            .is_some_and(|frame| frame.function == "(idle)");
        if idle {
            parsed.idle_us = parsed.idle_us.saturating_add(delta);
            continue;
        }
        parsed.busy_us = parsed.busy_us.saturating_add(delta);
        if let Some(entry) = self_by_node.get_mut(&node_id) {
            *entry = entry.saturating_add(delta);
        } else {
            self_by_node.insert(node_id, delta);
        }
    }

    for (node_id, us) in self_by_node {
        let frames = stack_of(node_id, &nodes, &parent);
        let Some(leaf) = frames.last() else {
            continue;
        };
        let labels: Vec<String> = frames.iter().map(Frame::label).collect();
        let stack = labels.join(";");
        let folded = parsed.folded.entry(stack).or_insert(0);
        *folded = folded.saturating_add(us);
        if leaf.function == "(program)" {
            parsed.program_us = parsed.program_us.saturating_add(us);
        } else {
            let key = (leaf.function.clone(), leaf.file.clone(), leaf.line);
            let leaf_us = parsed.self_by_leaf.entry(key).or_insert(0);
            *leaf_us = leaf_us.saturating_add(us);
        }
    }
    Ok(parsed)
}

/// 文件短名：去查询串/锚点，取最后一段路径。
fn short_file(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let trimmed = url.split(['?', '#']).next().unwrap_or(url);
    trimmed.rsplit('/').next().unwrap_or(trimmed).to_string()
}

/// 从节点沿 parent 链收集帧（根 → 叶），去除 `(root)` 占位帧。
fn stack_of(
    node_id: i64,
    nodes: &BTreeMap<i64, NodeInfo>,
    parent: &BTreeMap<i64, i64>,
) -> Vec<Frame> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut current = Some(node_id);
    let mut guard = 0usize;
    while let Some(id) = current {
        let Some(info) = nodes.get(&id) else {
            break;
        };
        if !(info.frame.function == "(root)" && info.frame.file.is_empty()) {
            frames.push(info.frame.clone());
        }
        current = parent.get(&id).copied();
        guard = guard.saturating_add(1);
        if guard > 512 {
            break;
        }
    }
    frames.reverse();
    frames
}

/// 火焰树节点。
#[derive(Debug, Clone, Default)]
struct FlameNode {
    name: String,
    self_us: u64,
    total_us: u64,
    children: BTreeMap<String, FlameNode>,
}

impl FlameNode {
    fn insert(&mut self, frames: &[&str], self_us: u64) {
        let Some((head, rest)) = frames.split_first() else {
            self.self_us = self.self_us.saturating_add(self_us);
            return;
        };
        let node = self
            .children
            .entry((*head).to_string())
            .or_insert_with(|| FlameNode {
                name: (*head).to_string(),
                ..FlameNode::default()
            });
        if rest.is_empty() {
            node.self_us = node.self_us.saturating_add(self_us);
        } else {
            node.insert(rest, self_us);
        }
    }

    fn finalize(&mut self) -> u64 {
        let mut total = self.self_us;
        let keys: Vec<String> = self.children.keys().cloned().collect();
        for key in keys {
            if let Some(child) = self.children.get_mut(&key) {
                total = total.saturating_add(child.finalize());
                if child.total_us == 0 {
                    self.children.remove(&key);
                }
            }
        }
        self.total_us = total;
        total
    }

    fn max_depth(&self) -> usize {
        let deepest = self
            .children
            .values()
            .map(FlameNode::max_depth)
            .max()
            .unwrap_or(0);
        deepest.saturating_add(1)
    }
}

fn build_tree(folded: &BTreeMap<String, u64>) -> FlameNode {
    let mut root = FlameNode {
        name: "(root)".to_string(),
        ..FlameNode::default()
    };
    for (stack, us) in folded {
        let frames: Vec<&str> = stack.split(';').collect();
        root.insert(&frames, *us);
    }
    let _ = root.finalize();
    root
}

/// 折叠栈转 SVG 火焰图（单页或按视口聚合）。
#[must_use]
pub fn render_svg(folded: &BTreeMap<String, u64>, title: &str, subtitle: &str) -> String {
    let root = build_tree(folded);
    let total = root.total_us.max(1);
    let width = 1320.0_f64;
    let row_h = 16.0_f64;
    let top = 46.0_f64;
    let depth = root.max_depth();
    let height = top + crate::usize_as_f64(depth) * row_h + 10.0;
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" font-family="Consolas, monospace">"#
    );
    let _ = writeln!(
        out,
        r##"<rect width="{width:.0}" height="{height:.0}" fill="#faf6f3"/>"##
    );
    let _ = writeln!(
        out,
        r##"<text x="6" y="16" font-size="12" fill="#222">{}</text>"##,
        escape_xml(title)
    );
    let _ = writeln!(
        out,
        r##"<text x="6" y="32" font-size="11" fill="#555">{}</text>"##,
        escape_xml(subtitle)
    );
    let mut frames: Vec<(f64, f64, f64, &FlameNode)> = Vec::new();
    layout(
        &root,
        0.0,
        0.0,
        width - 12.0,
        crate::u64_as_f64(total),
        top,
        row_h,
        &mut frames,
    );
    for (x, y, w, node) in frames {
        let share = crate::u64_as_f64(node.total_us) / crate::u64_as_f64(total) * 100.0;
        let title_text = format!(
            "{} — 总计 {:.1} ms（{:.1}%），自耗 {:.1} ms",
            node.name,
            crate::u64_as_f64(node.total_us) / 1000.0,
            share,
            crate::u64_as_f64(node.self_us) / 1000.0
        );
        let _ = writeln!(
            out,
            r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="{}" stroke="#faf6f3" stroke-width="0.5"><title>{}</title></rect>"##,
            x + 6.0,
            y,
            (w - 0.6).max(0.5),
            row_h - 1.0,
            color_for(&node.name),
            escape_xml(&title_text)
        );
        if w > 46.0 {
            let keep = crate::f64_to_usize(w / 6.4).max(3);
            let chars: Vec<char> = node.name.chars().collect();
            let shown: String = if chars.len() <= keep {
                node.name.clone()
            } else {
                let mut text: String = chars.into_iter().take(keep.saturating_sub(1)).collect();
                text.push('…');
                text
            };
            let _ = writeln!(
                out,
                r##"<text x="{:.1}" y="{:.1}" font-size="10" fill="#1b1b1b" pointer-events="none">{}</text>"##,
                x + 8.0,
                y + 11.0,
                escape_xml(&shown)
            );
        }
    }
    out.push_str("</svg>\n");
    out
}

#[allow(
    clippy::too_many_arguments,
    reason = "递归布局需要同时传递坐标系、行高与输出缓冲，参数已尽量最小化"
)]
fn layout<'a>(
    node: &'a FlameNode,
    x: f64,
    depth: f64,
    width: f64,
    root_total: f64,
    base_y: f64,
    row_h: f64,
    frames: &mut Vec<(f64, f64, f64, &'a FlameNode)>,
) {
    let w = crate::u64_as_f64(node.total_us) / root_total.max(1.0) * width;
    if node.total_us > 0 && node.name != "(root)" {
        frames.push((x, base_y + depth * row_h, w, node));
    }
    let mut children: Vec<&FlameNode> = node.children.values().collect();
    children.sort_by(|left, right| {
        right
            .total_us
            .cmp(&left.total_us)
            .then_with(|| left.name.cmp(&right.name))
    });
    let mut cursor = x;
    for child in children {
        let child_w = crate::u64_as_f64(child.total_us) / root_total.max(1.0) * width;
        if child_w >= 0.6 {
            layout(
                child,
                cursor,
                depth + 1.0,
                width,
                root_total,
                base_y,
                row_h,
                frames,
            );
        }
        cursor += child_w;
    }
}

fn color_for(name: &str) -> String {
    let mut hash: u32 = 0;
    for byte in name.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(u32::from(byte));
    }
    let hue = hash % 360;
    format!("hsl({hue} 65% 62%)")
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// 汇总里的一条自耗时。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfEntry {
    /// 函数名。
    pub function: String,
    /// 短文件名（空＝内联/原生）。
    pub file: String,
    /// 行号（1 基；0＝未知）。
    pub line: u32,
    /// 自耗微秒。
    pub self_us: u64,
    /// 出现页数（按运行去重）。
    pub runs: usize,
}

impl SelfEntry {
    fn to_json(&self) -> Value {
        json!({
            "function": self.function,
            "file": self.file,
            "line": self.line,
            "self_ms": crate::u64_as_f64(self.self_us) / 1000.0,
            "runs": self.runs,
        })
    }
}

/// 单次运行的汇总。
#[derive(Debug, Clone)]
pub struct RunSummary {
    /// 稳定 id。
    pub id: String,
    /// 路由。
    pub route: String,
    /// 视口。
    pub viewport: String,
    /// 主题。
    pub theme: String,
    /// 节流条件。
    pub throttle: String,
    /// 加载耗时毫秒。
    pub elapsed_ms: u64,
    /// 采样总数。
    pub samples: usize,
    /// 总时长微秒。
    pub total_us: u64,
    /// 忙时微秒。
    pub busy_us: u64,
    /// 空闲微秒。
    pub idle_us: u64,
    /// `(program)` 微秒。
    pub program_us: u64,
    /// 自耗时排行。
    pub top_self: Vec<SelfEntry>,
}

impl RunSummary {
    fn to_json(&self, svg_file: &str, folded_file: &str) -> Value {
        json!({
            "id": self.id,
            "route": self.route,
            "viewport": self.viewport,
            "theme": self.theme,
            "throttle": self.throttle,
            "elapsed_ms": self.elapsed_ms,
            "samples": self.samples,
            "total_ms": crate::u64_as_f64(self.total_us) / 1000.0,
            "busy_ms": crate::u64_as_f64(self.busy_us) / 1000.0,
            "idle_ms": crate::u64_as_f64(self.idle_us) / 1000.0,
            "program_ms": crate::u64_as_f64(self.program_us) / 1000.0,
            "top_self": self.top_self.iter().map(SelfEntry::to_json).collect::<Vec<_>>(),
            "svg": svg_file,
            "folded": folded_file,
        })
    }
}

/// 按视口聚合的汇总。
#[derive(Debug, Clone)]
pub struct ViewportSummary {
    /// 视口。
    pub viewport: String,
    /// 运行次数。
    pub runs: usize,
    /// 忙时微秒合计。
    pub busy_us: u64,
    /// 空闲微秒合计。
    pub idle_us: u64,
    /// `(program)` 微秒合计。
    pub program_us: u64,
    /// 自耗时排行（跨运行聚合）。
    pub top_self: Vec<SelfEntry>,
    /// 最忙的页面（按 `busy_us` 降序）。
    pub top_pages: Vec<(String, String, u64)>,
}

impl ViewportSummary {
    fn to_json(&self, svg_file: &str, folded_file: &str) -> Value {
        json!({
            "viewport": self.viewport,
            "runs": self.runs,
            "busy_ms": crate::u64_as_f64(self.busy_us) / 1000.0,
            "idle_ms": crate::u64_as_f64(self.idle_us) / 1000.0,
            "program_ms": crate::u64_as_f64(self.program_us) / 1000.0,
            "top_self": self.top_self.iter().map(SelfEntry::to_json).collect::<Vec<_>>(),
            "top_pages": self.top_pages.iter().map(|(route, viewport, us)| json!({
                "route": route, "viewport": viewport, "busy_ms": crate::u64_as_f64(*us) / 1000.0,
            })).collect::<Vec<_>>(),
            "svg": svg_file,
            "folded": folded_file,
        })
    }
}

/// 火焰图 bundle 的汇总（写进 `flame-summary.json`）。
#[derive(Debug, Clone)]
pub struct FlameSummary {
    /// 单次运行汇总。
    pub runs: Vec<RunSummary>,
    /// 按视口聚合。
    pub by_viewport: Vec<ViewportSummary>,
}

impl FlameSummary {
    /// 序列化为 JSON。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "schema": "sepctl-flame/1",
            "runs": self.runs.iter().map(|run| {
                let prefix = format!("flame-{}-{}", run.viewport, slugify(&run.route));
                run.to_json(&format!("{prefix}.svg"), &format!("{prefix}.folded"))
            }).collect::<Vec<_>>(),
            "by_viewport": self.by_viewport.iter().map(|summary| {
                let prefix = format!("flame-{}-all", summary.viewport);
                summary.to_json(&format!("{prefix}.svg"), &format!("{prefix}.folded"))
            }).collect::<Vec<_>>(),
        })
    }
}

fn slugify(route: &str) -> String {
    let trimmed = route.trim_matches('/');
    if trimmed.is_empty() {
        return "home".to_string();
    }
    let mut slug: String = trimmed
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "page".to_string()
    } else if slug.len() > 96 {
        slug[..96].trim_end_matches('-').to_string()
    } else {
        slug
    }
}

fn top_entries(self_by_leaf: &BTreeMap<(String, String, u32), u64>) -> Vec<SelfEntry> {
    let mut entries: Vec<SelfEntry> = self_by_leaf
        .iter()
        .map(|((function, file, line), us)| SelfEntry {
            function: function.clone(),
            file: file.clone(),
            line: *line,
            self_us: *us,
            runs: 1,
        })
        .collect();
    entries.sort_by(|left, right| {
        right
            .self_us
            .cmp(&left.self_us)
            .then_with(|| left.function.cmp(&right.function))
            .then_with(|| left.file.cmp(&right.file))
            .then_with(|| left.line.cmp(&right.line))
    });
    entries.truncate(25);
    entries
}

/// 把折叠栈写成 `.folded` 文本（`frame;frame μs`，按栈字典序）。
fn folded_text(folded: &BTreeMap<String, u64>) -> String {
    let mut out = String::new();
    for (stack, us) in folded {
        let _ = writeln!(out, "{stack} {us}");
    }
    out
}

/// 按视口聚合用的累加器。
#[derive(Default)]
struct Agg {
    folded: BTreeMap<String, u64>,
    self_by_leaf: BTreeMap<(String, String, u32), u64>,
    runs_by_leaf: BTreeMap<(String, String, u32), usize>,
}

/// 写出整套火焰图产物并返回汇总。
///
/// 目录布局：
/// - `profiles/<viewport>-<slug>.cpuprofile.json` 原始 Profile；
/// - `flame-<viewport>-<slug>.folded` / `.svg` 单页；
/// - `flame-<viewport>-all.folded` / `.svg` 按视口聚合；
/// - `flame-summary.json` 汇总。
///
/// # Errors
///
/// 输入为空、Profile 解析失败或写文件失败时返回错误。
#[allow(
    clippy::too_many_lines,
    reason = "单次调用需顺序写出单页产物、按视口聚合产物与总汇总，拆分需传递大量中间结果"
)]
pub fn write_bundle(dir: &Path, inputs: &[FlameInput]) -> Result<FlameSummary, String> {
    if inputs.is_empty() {
        return Err("没有任何可写出的 CPU Profile（所有性能采样页都未采集成功）".to_string());
    }
    std::fs::create_dir_all(dir.join("profiles"))
        .map_err(|error| format!("建火焰图目录 {} 失败：{error}", dir.display()))?;

    let mut summaries: Vec<RunSummary> = Vec::new();
    let mut aggregates: BTreeMap<String, Agg> = BTreeMap::new();

    for input in inputs {
        let parsed = parse_profile(&input.profile)?;
        let prefix = format!("flame-{}-{}", input.viewport, slugify(&input.route));
        let profile_name = format!(
            "profiles/{}-{}.cpuprofile.json",
            input.viewport,
            slugify(&input.route)
        );
        std::fs::write(
            dir.join(&profile_name),
            serde_json::to_string(&input.profile).unwrap_or_else(|_| "{}".to_string()),
        )
        .map_err(|error| format!("写 {profile_name} 失败：{error}"))?;
        let folded_file = format!("{prefix}.folded");
        std::fs::write(dir.join(&folded_file), folded_text(&parsed.folded))
            .map_err(|error| format!("写 {folded_file} 失败：{error}"))?;
        let svg_file = format!("{prefix}.svg");
        let title = format!("{} · {} · {}", input.route, input.viewport, input.theme);
        let subtitle = format!(
            "busy {:.1} ms（idle {:.1} ms / program {:.1} ms）· throttle {} · elapsed {} ms · samples {}",
            crate::u64_as_f64(parsed.busy_us) / 1000.0,
            crate::u64_as_f64(parsed.idle_us) / 1000.0,
            crate::u64_as_f64(parsed.program_us) / 1000.0,
            input.throttle,
            input.elapsed_ms,
            parsed.samples
        );
        std::fs::write(
            dir.join(&svg_file),
            render_svg(&parsed.folded, &title, &subtitle),
        )
        .map_err(|error| format!("写 {svg_file} 失败：{error}"))?;
        summaries.push(RunSummary {
            id: input.id.clone(),
            route: input.route.clone(),
            viewport: input.viewport.clone(),
            theme: input.theme.clone(),
            throttle: input.throttle.clone(),
            elapsed_ms: input.elapsed_ms,
            samples: parsed.samples,
            total_us: parsed.total_us,
            busy_us: parsed.busy_us,
            idle_us: parsed.idle_us,
            program_us: parsed.program_us,
            top_self: top_entries(&parsed.self_by_leaf),
        });

        let aggregate = aggregates.entry(input.viewport.clone()).or_default();
        for (stack, us) in &parsed.folded {
            let entry = aggregate.folded.entry(stack.clone()).or_insert(0);
            *entry = entry.saturating_add(*us);
        }
        for (key, us) in &parsed.self_by_leaf {
            let entry = aggregate.self_by_leaf.entry(key.clone()).or_insert(0);
            *entry = entry.saturating_add(*us);
            if *us > 0 {
                let runs = aggregate.runs_by_leaf.entry(key.clone()).or_insert(0);
                *runs = runs.saturating_add(1);
            }
        }
    }

    let mut by_viewport: Vec<ViewportSummary> = Vec::new();
    for (viewport, aggregate) in &aggregates {
        let prefix = format!("flame-{viewport}-all");
        let folded_file = format!("{prefix}.folded");
        std::fs::write(dir.join(&folded_file), folded_text(&aggregate.folded))
            .map_err(|error| format!("写 {folded_file} 失败：{error}"))?;
        let svg_file = format!("{prefix}.svg");
        let run_count = summaries
            .iter()
            .filter(|run| &run.viewport == viewport)
            .count();
        let busy_us: u64 = summaries
            .iter()
            .filter(|run| &run.viewport == viewport)
            .map(|run| run.busy_us)
            .sum();
        let idle_us: u64 = summaries
            .iter()
            .filter(|run| &run.viewport == viewport)
            .map(|run| run.idle_us)
            .sum();
        let program_us: u64 = summaries
            .iter()
            .filter(|run| &run.viewport == viewport)
            .map(|run| run.program_us)
            .sum();
        let title = format!("聚合火焰图 · {viewport} · {run_count} 次采样");
        let subtitle = format!(
            "busy {:.1} ms（idle {:.1} ms / program {:.1} ms）",
            crate::u64_as_f64(busy_us) / 1000.0,
            crate::u64_as_f64(idle_us) / 1000.0,
            crate::u64_as_f64(program_us) / 1000.0
        );
        std::fs::write(
            dir.join(&svg_file),
            render_svg(&aggregate.folded, &title, &subtitle),
        )
        .map_err(|error| format!("写 {svg_file} 失败：{error}"))?;
        let mut top_self: Vec<SelfEntry> = aggregate
            .self_by_leaf
            .iter()
            .map(|((function, file, line), us)| SelfEntry {
                function: function.clone(),
                file: file.clone(),
                line: *line,
                self_us: *us,
                runs: aggregate
                    .runs_by_leaf
                    .get(&(function.clone(), file.clone(), *line))
                    .copied()
                    .unwrap_or(0),
            })
            .collect();
        top_self.sort_by(|left, right| {
            right
                .self_us
                .cmp(&left.self_us)
                .then_with(|| left.function.cmp(&right.function))
        });
        top_self.truncate(40);
        let mut top_pages: Vec<(String, String, u64)> = summaries
            .iter()
            .filter(|run| &run.viewport == viewport)
            .map(|run| (run.route.clone(), run.viewport.clone(), run.busy_us))
            .collect();
        top_pages.sort_by_key(|run| std::cmp::Reverse(run.2));
        top_pages.truncate(15);
        by_viewport.push(ViewportSummary {
            viewport: viewport.clone(),
            runs: run_count,
            busy_us,
            idle_us,
            program_us,
            top_self,
            top_pages,
        });
    }
    by_viewport.sort_by(|left, right| left.viewport.cmp(&right.viewport));

    let summary = FlameSummary {
        runs: summaries,
        by_viewport,
    };
    std::fs::write(
        dir.join("flame-summary.json"),
        serde_json::to_string_pretty(&summary.to_json()).unwrap_or_else(|_| "{}".to_string()),
    )
    .map_err(|error| format!("写 flame-summary.json 失败：{error}"))?;
    Ok(summary)
}

/// 火焰图分析前的滚动脚本：从顶部滚到底部（步长 0.8 视口），再回顶，
/// 让 `toc.js` / `theme.js` 的滚动处理与懒加载进入采样窗口。
#[must_use]
pub fn scroll_script() -> &'static str {
    r"(async () => {
  const step = Math.max(400, Math.round(window.innerHeight * 0.8));
  const doc = document.documentElement;
  const body = document.body;
  const max = Math.max(doc ? doc.scrollHeight : 0, body ? body.scrollHeight : 0);
  for (let y = 0; y <= max; y += step) {
    window.scrollTo(0, y);
    await new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve, 30)));
  }
  window.scrollTo(0, 0);
  await new Promise((resolve) => setTimeout(resolve, 60));
  return true;
})()"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_profile() -> Value {
        json!({
            "nodes": [
                {
                    "id": 1,
                    "callFrame": { "functionName": "(root)", "url": "", "lineNumber": -1, "columnNumber": -1 },
                    "children": [2, 4]
                },
                {
                    "id": 2,
                    "callFrame": { "functionName": "updateTopState", "url": "https://example.org/js/theme.js?h=abc", "lineNumber": 53, "columnNumber": 0 },
                    "children": [3]
                },
                {
                    "id": 3,
                    "callFrame": { "functionName": "trigger", "url": "https://example.org/js/theme.js?h=abc", "lineNumber": 10, "columnNumber": 0 },
                    "children": []
                },
                {
                    "id": 4,
                    "callFrame": { "functionName": "(idle)", "url": "", "lineNumber": -1, "columnNumber": -1 },
                    "children": []
                },
                {
                    "id": 5,
                    "callFrame": { "functionName": "(program)", "url": "", "lineNumber": -1, "columnNumber": -1 },
                    "children": []
                }
            ],
            "samples": [2, 3, 4, 5, 2],
            "timeDeltas": [1000, 500, 2000, 700, 300]
        })
    }

    #[test]
    fn parse_sums_self_and_excludes_idle() {
        let parsed = parse_profile(&sample_profile()).expect("解析");
        assert_eq!(parsed.total_us, 4500);
        assert_eq!(parsed.idle_us, 2000);
        assert_eq!(parsed.busy_us, 2500);
        assert_eq!(parsed.program_us, 700);
        assert_eq!(parsed.samples, 5);
        assert_eq!(
            parsed
                .self_by_leaf
                .get(&("updateTopState".to_string(), "theme.js".to_string(), 54)),
            Some(&1300)
        );
        assert_eq!(
            parsed
                .self_by_leaf
                .get(&("trigger".to_string(), "theme.js".to_string(), 11)),
            Some(&500)
        );
        assert!(
            parsed
                .folded
                .contains_key("updateTopState @ theme.js:54;trigger @ theme.js:11")
        );
    }

    #[test]
    fn folded_svg_contains_hover_titles_and_frame_labels() {
        let parsed = parse_profile(&sample_profile()).expect("解析");
        let svg = render_svg(&parsed.folded, "测试页", "subtitle");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("测试页"));
        assert!(svg.contains("updateTopState"));
        assert!(svg.contains("<title>"));
        assert!(svg.contains("theme.js"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn bundle_writes_all_artifacts_and_aggregates() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-flame-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        let inputs = vec![
            FlameInput {
                id: "/a/ 390x844 light".to_string(),
                route: "/a/".to_string(),
                viewport: "390x844".to_string(),
                theme: "light".to_string(),
                throttle: "slow4g+cpu4x".to_string(),
                elapsed_ms: 1234,
                profile: sample_profile(),
            },
            FlameInput {
                id: "/ 390x844 light".to_string(),
                route: "/".to_string(),
                viewport: "390x844".to_string(),
                theme: "light".to_string(),
                throttle: "slow4g+cpu4x".to_string(),
                elapsed_ms: 999,
                profile: sample_profile(),
            },
        ];
        let summary = write_bundle(&dir, &inputs).expect("写 bundle");
        assert_eq!(summary.runs.len(), 2);
        assert_eq!(summary.by_viewport.len(), 1);
        assert_eq!(summary.by_viewport[0].runs, 2);
        assert_eq!(summary.by_viewport[0].busy_us, 5000);
        for name in [
            "flame-390x844-a.folded",
            "flame-390x844-a.svg",
            "flame-390x844-home.svg",
            "flame-390x844-all.folded",
            "flame-390x844-all.svg",
            "flame-summary.json",
            "profiles/390x844-a.cpuprofile.json",
        ] {
            assert!(dir.join(name).exists(), "缺 {name}");
        }
        let summary_json: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("flame-summary.json")).expect("读"),
        )
        .expect("JSON");
        assert_eq!(summary_json["schema"], "sepctl-flame/1");
        assert_eq!(summary_json["runs"].as_array().map(Vec::len), Some(2));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(write_bundle(&dir, &[]).is_err());
    }

    #[test]
    fn slug_and_scroll_script_are_stable() {
        assert_eq!(slugify("/"), "home");
        assert_eq!(slugify("/en/a/abduction/"), "en-a-abduction");
        assert_eq!(slugify("/a/---b/"), "a-b");
        let script = scroll_script();
        assert!(script.contains("window.scrollTo"));
        assert!(script.contains("requestAnimationFrame"));
    }
}
