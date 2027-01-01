//! 页面枚举与 视口 × 主题 矩阵（ARCH §4.7）。
//!
//! **页面清单必须从 `public/**/*.html` 枚举，不许硬编码**：硬编码的清单在增删页面时
//! 会静默漏测，而"漏测"正是这套浏览器测试最不能出的错。
//!
//! 路由映射：
//!   `public/index.html`            → `/`
//!   `public/demo/entry/index.html` → `/demo/entry/`
//!   `public/404.html`              → `/404.html`

use std::collections::BTreeSet;
use std::path::Path;
use walkdir::WalkDir;

/// 一个待测页面。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageRoute {
    /// 站点路由（以 `/` 开头，目录页以 `/` 结尾）。
    pub route: String,
    /// 相对 `public/` 的产物路径（posix）。
    pub artifact: String,
}

/// 枚举产物里的全部 HTML 页面。
#[must_use]
pub fn enumerate(root: &Path) -> Vec<PageRoute> {
    let mut routes: Vec<PageRoute> = Vec::new();
    for entry in WalkDir::new(root).sort_by_file_name() {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        if entry
            .path()
            .extension()
            .is_none_or(|extension| extension != "html")
        {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        routes.push(PageRoute {
            route: route_of(&relative),
            artifact: relative,
        });
    }
    routes.sort();
    routes
}

/// 产物相对路径 → 站点路由。
#[must_use]
pub fn route_of(artifact: &str) -> String {
    if artifact == "index.html" {
        return "/".to_string();
    }
    match artifact.strip_suffix("/index.html") {
        Some(directory) => format!("/{directory}/"),
        None => match artifact.strip_suffix("index.html") {
            // `en/index.html` 已经在上一支处理；这里只剩异常形态，保持 `/x/` 语义。
            Some(prefix) => format!("/{prefix}"),
            None => format!("/{artifact}"),
        },
    }
}

/// 主题。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Theme {
    /// 浅色。
    Light,
    /// 深色。
    Dark,
}

impl Theme {
    /// 字面量（写进 `data-theme`）。
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// 从命令行解析。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// 视口。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Viewport {
    /// 宽。
    pub width: u32,
    /// 高。
    pub height: u32,
}

impl Viewport {
    /// `375x667` 形式。
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (width, height) = text.split_once('x')?;
        Some(Self {
            width: width.trim().parse().ok()?,
            height: height.trim().parse().ok()?,
        })
    }
}

impl std::fmt::Display for Viewport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

/// 默认视口集：ARCH §4.7 的六个（31 页 × 6 × 2 主题 = 372，与 `DoD` #6 的口径一致）。
///
/// 375x667 是 iPhone SE、390x844 是 iPhone 12/13/14——两者都留，是因为最小两台手机的
/// 宽度只差 15 px，而断点常压在中间。1024x768 被去掉：它与 768x1024 同档平板，
/// 留着只让矩阵多 1/6 时长、没有新信息。
pub const DEFAULT_VIEWPORTS: &[Viewport] = &[
    Viewport {
        width: 375,
        height: 667,
    },
    Viewport {
        width: 390,
        height: 844,
    },
    Viewport {
        width: 768,
        height: 1024,
    },
    Viewport {
        width: 1280,
        height: 900,
    },
    Viewport {
        width: 1536,
        height: 864,
    },
    Viewport {
        width: 1920,
        height: 1080,
    },
];

/// 一次加载任务。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadTask {
    /// 页面。
    pub page: PageRoute,
    /// 视口。
    pub viewport: Viewport,
    /// 主题。
    pub theme: Theme,
    /// 是否属于性能采样阶段（串行执行、带节流、不跑 axe）。
    pub perf: bool,
}

impl LoadTask {
    /// 报告里的稳定 id。
    #[must_use]
    pub fn id(&self) -> String {
        format!(
            "{} {} {}",
            self.page.route,
            self.viewport,
            self.theme.as_str()
        )
    }
}

/// 展开 页面 × 视口 × 主题。
#[must_use]
pub fn expand(
    pages: &[PageRoute],
    viewports: &[Viewport],
    themes: &[Theme],
    only: Option<&str>,
) -> Vec<LoadTask> {
    let mut tasks = Vec::new();
    for page in pages {
        if let Some(filter) = only
            && !matches_only(&page.route, filter)
        {
            continue;
        }
        for viewport in viewports {
            for theme in themes {
                tasks.push(LoadTask {
                    page: page.clone(),
                    viewport: *viewport,
                    theme: *theme,
                    perf: false,
                });
            }
        }
    }
    tasks
}

/// 解析 `--viewport`：可重复传入，也接受逗号列表（`375x667,390x844`）。
///
/// 空输入 = 全部六档默认视口。重复项去重（同一档跑两次没有意义，只会让报告
/// 出现两行同名结果）。这条通路是 CI 分片的前提：一个进程只跑一片视口。
///
/// # Errors
///
/// 某项不是 `WxH` 格式，或过滤后没有任何视口时返回错误。
pub fn parse_viewports(values: &[String]) -> Result<Vec<Viewport>, String> {
    if values.is_empty() {
        return Ok(DEFAULT_VIEWPORTS.to_vec());
    }
    let mut parsed: Vec<Viewport> = Vec::new();
    for text in values {
        for piece in text.split(',') {
            let piece = piece.trim();
            if piece.is_empty() {
                continue;
            }
            match Viewport::parse(piece) {
                Some(viewport) => {
                    if !parsed.contains(&viewport) {
                        parsed.push(viewport);
                    }
                }
                None => {
                    return Err(format!("--viewport 需要 WxH，例如 375x667；收到 {piece:?}"));
                }
            }
        }
    }
    if parsed.is_empty() {
        return Err("--viewport 没有解析出任何视口".to_string());
    }
    Ok(parsed)
}

/// 设备画像：`(DPR, mobile)`（ARCH §4.7）。
///
/// 375/390 是 iPhone 的两档 → DPR 3；768 是 iPad 竖屏 → DPR 2；桌面 → 1。
/// `mobile: true` 不只是打标：它会切换 Chrome 的触摸事件与 `:hover` 语义，
/// 主题里 `@media (hover: hover)` 一类规则只在这条通路下才会被真正测到。
#[must_use]
pub fn device_profile(viewport: Viewport) -> (f64, bool) {
    match viewport.width {
        0..=390 => (3.0, true),
        391..=768 => (2.0, true),
        _ => (1.0, false),
    }
}

/// 性能采样阶段的视口（移动 390x844 与桌面 1440x900 各一档，共 10 条）。
///
/// 与 2026-12-10 线上火焰图报告口径一致（移动 390x844 4× 降速、桌面 1440x900），
/// 而不是默认矩阵里的 375/1280——性能抽样要有代表性，不是把六档再跑一遍。
pub const PERF_VIEWPORTS: &[Viewport] = &[
    Viewport {
        width: 390,
        height: 844,
    },
    Viewport {
        width: 1440,
        height: 900,
    },
];

/// 生成性能采样任务：均匀抽 `sample` 个页面 × 2 视口 × 浅色。
///
/// 均匀抽样而不是"取前 5 个"：产物按路径排序，前 5 个会全落在 `/`、`/404.html`
/// 与 `demo/` 这几个前缀里，测不到内容深处的长页（MathJax、代码高亮都靠后）。
/// 首页永远入选——它是用户实际的第一屏。
#[must_use]
pub fn perf_tasks(pages: &[PageRoute], sample: usize) -> Vec<LoadTask> {
    if sample == 0 || pages.is_empty() {
        return Vec::new();
    }
    let count = sample.min(pages.len());
    let page_count = pages.len();
    let mut chosen: Vec<&PageRoute> = Vec::new();
    for index in 0..count {
        // 四舍五入的等距取点：count == pages.len() 时恰好每个都取一次。
        // 用整数有理数运算实现 (index * page_count / count).round()，避免浮点精度与溢出。
        let numerator = u128::try_from(index)
            .unwrap_or_default()
            .saturating_mul(u128::try_from(page_count).unwrap_or_default())
            .saturating_mul(2)
            .saturating_add(u128::try_from(count).unwrap_or_default());
        let denominator = u128::try_from(count).unwrap_or_default().saturating_mul(2);
        let position = numerator
            .checked_div(denominator)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(usize::MAX);
        let last = page_count.saturating_sub(1);
        let Some(page) = pages.get(position.min(last)) else {
            continue;
        };
        if !chosen.iter().any(|existing| existing.route == page.route) {
            chosen.push(page);
        }
    }
    if let Some(home) = pages.iter().find(|page| page.route == "/")
        && !chosen.iter().any(|existing| existing.route == "/")
    {
        chosen.insert(0, home);
    }
    let mut tasks = Vec::new();
    for page in chosen {
        for viewport in PERF_VIEWPORTS {
            tasks.push(LoadTask {
                page: page.clone(),
                viewport: *viewport,
                theme: Theme::Light,
                perf: true,
            });
        }
    }
    tasks
}

/// `--only` 匹配：精确路由、前缀（`/demo/`）、或以 `/` 结尾时按目录前缀。
#[must_use]
pub fn matches_only(route: &str, filter: &str) -> bool {
    if route == filter {
        return true;
    }
    // "/" 是首页的精确路由，不能当目录前缀用（否则 `--only /` 会匹配全站）。
    if filter == "/" {
        return false;
    }
    if filter.ends_with('/') {
        return route.starts_with(filter);
    }
    route.starts_with(&format!("{filter}/"))
}

/// 规范化线上目标 `base_url：只接受` http/https，去掉查询与片段，确保路径以 `/` 结尾。
///
/// # Errors
///
/// 不是合法绝对 URL，或 scheme 不是 http/https 时返回错误。
pub fn normalize_base_url(input: &str) -> Result<String, String> {
    let mut parsed = url::Url::parse(input.trim())
        .map_err(|error| format!("base_url 不是合法 URL：{input:?}（{error}）"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(format!(
            "base_url 只支持 http/https，收到 {:?}",
            parsed.scheme()
        ));
    }
    parsed.set_query(None);
    parsed.set_fragment(None);
    let path = parsed.path().to_string();
    if !path.ends_with('/') {
        parsed.set_path(&format!("{path}/"));
    }
    Ok(parsed.to_string())
}

/// 取 `base_url` 的 authority（`host[:port]`，不含默认端口），用于同源范围判定。
///
/// # Errors
///
/// URL 缺 host 时返回错误。
pub fn authority_of(base_url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(base_url)
        .map_err(|error| format!("base_url 非法：{base_url:?}（{error}）"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| format!("base_url 缺 host：{base_url:?}"))?;
    Ok(match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

/// 解析线上页面清单：`sitemap.xml`（含 `<loc>`）或每行一个 URL/路径。
///
/// - 支持绝对 URL（必须与 `base_url` 同源，否则报错——跨站页面会让"全量测试"悄悄跑偏）；
/// - 支持站内相对路径（`/a/x/` 或 `a/x/`）；
/// - 去重并按 route 排序，保证 `--perf-sample` 均匀抽样的可复现；
/// - 空清单、非法 URL、跨源均显式报错，不静默跳过。
///
/// # Errors
///
/// `base_url` 非法、清单为空、条目不是合法 URL 或跨源时返回错误。
pub fn parse_urls(text: &str, base_url: &str) -> Result<Vec<PageRoute>, String> {
    let base = url::Url::parse(base_url)
        .map_err(|error| format!("base_url 不是合法 URL：{base_url:?}（{error}）"))?;
    if base.scheme() != "http" && base.scheme() != "https" {
        return Err(format!("base_url 只支持 http/https：{base_url:?}"));
    }
    let base_host = base
        .host_str()
        .ok_or_else(|| format!("base_url 缺 host：{base_url:?}"))?
        .to_string();
    let base_port = base.port_or_known_default();
    let mut raw: Vec<String> = Vec::new();
    if text.contains("<loc>") {
        for segment in text.split("<loc>").skip(1) {
            let Some(end) = segment.find("</loc>") else {
                continue;
            };
            raw.push(xml_unescape(segment[..end].trim()));
        }
    } else {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            raw.push(line.to_string());
        }
    }
    if raw.is_empty() {
        return Err("URL 清单为空（既不是 sitemap 也没有 URL 行）".to_string());
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut pages: Vec<PageRoute> = Vec::new();
    // 站点部署在子路径（如 https://host/zola-sep/）时，sitemap 里的绝对 URL 都带该前缀；
    // 而加载时会再拼 base_url，因此路由必须先剥掉 base 路径前缀，否则会变成
    // /zola-sep/zola-sep/… 的 404（实测线上全量扫描 444/444 假失败）。
    let base_path = base.path().trim_end_matches('/').to_string();
    let base_prefix = format!("{base_path}/");
    for item in raw {
        let mut route = if item.starts_with("http://") || item.starts_with("https://") {
            let parsed = url::Url::parse(&item)
                .map_err(|error| format!("清单里的 URL 非法：{item:?}（{error}）"))?;
            let host = parsed.host_str().unwrap_or_default();
            if host != base_host || parsed.port_or_known_default() != base_port {
                return Err(format!(
                    "清单里的 URL 与 base_url 不同源：{item:?}（base 为 {base_url:?}）"
                ));
            }
            let path = parsed.path();
            let path = if path.is_empty() { "/" } else { path };
            if base_path.is_empty() || path == base_path {
                if path == base_path && !base_path.is_empty() {
                    "/".to_string()
                } else {
                    path.to_string()
                }
            } else if let Some(rest) = path.strip_prefix(&base_prefix) {
                format!("/{rest}")
            } else {
                return Err(format!(
                    "清单里的 URL 不在 base_url 路径前缀 {base_prefix} 下：{item:?}"
                ));
            }
        } else if item.starts_with("//") {
            return Err(format!(
                "不支持协议相对 URL：{item:?}，请写成站内路径或完整 URL"
            ));
        } else if item.starts_with('/') {
            item
        } else {
            format!("/{item}")
        };
        // 站内路径（非绝对 URL）本身就是相对 base_url 的路由；只有绝对 URL 才做前缀剥离。
        if route.is_empty() {
            route = "/".to_string();
        }
        if route.contains('?') || route.contains('#') {
            return Err(format!("站内路径不应带查询或片段：{route:?}"));
        }
        if seen.insert(route.clone()) {
            pages.push(PageRoute {
                artifact: route.trim_start_matches('/').to_string(),
                route,
            });
        }
    }
    if pages.is_empty() {
        return Err("URL 清单解析后没有任何页面".to_string());
    }
    pages.sort_by(|left, right| left.route.cmp(&right.route));
    Ok(pages)
}

/// 最小 XML 实体反转义（sitemap 的 `<loc>` 只会出现这几类）。
fn xml_unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_follow_the_documented_mapping() {
        assert_eq!(route_of("index.html"), "/");
        assert_eq!(route_of("404.html"), "/404.html");
        assert_eq!(route_of("demo/entry/index.html"), "/demo/entry/");
        assert_eq!(route_of("en/index.html"), "/en/");
        assert_eq!(route_of("demo/code/index.html"), "/demo/code/");
    }

    #[test]
    fn enumeration_is_sorted_and_complete() {
        let dir = scratch("enumerate");
        std::fs::create_dir_all(dir.join("demo/entry")).expect("建目录");
        std::fs::write(dir.join("index.html"), b"x").expect("写");
        std::fs::write(dir.join("404.html"), b"x").expect("写");
        std::fs::write(dir.join("demo/entry/index.html"), b"x").expect("写");
        std::fs::write(dir.join("demo/nope.txt"), b"x").expect("写");
        let routes = enumerate(&dir);
        let listed: Vec<&str> = routes.iter().map(|route| route.route.as_str()).collect();
        assert_eq!(listed, vec!["/", "/404.html", "/demo/entry/"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn viewport_parsing() {
        assert_eq!(
            Viewport::parse("375x667"),
            Some(Viewport {
                width: 375,
                height: 667
            })
        );
        assert_eq!(Viewport::parse("375X667"), None);
        assert_eq!(Viewport::parse("nope"), None);
        assert_eq!(DEFAULT_VIEWPORTS.len(), 6);
        let widths: Vec<u32> = DEFAULT_VIEWPORTS.iter().map(|v| v.width).collect();
        assert_eq!(widths, vec![375, 390, 768, 1280, 1536, 1920]);
    }

    #[test]
    fn only_filter_semantics() {
        assert!(matches_only("/", "/"));
        assert!(matches_only("/demo/entry/", "/demo/entry/"));
        assert!(matches_only("/demo/entry/", "/demo/"));
        assert!(matches_only("/demo/entry/", "/demo/entry"));
        assert!(!matches_only("/demo/code/", "/demo/entry/"));
    }

    #[test]
    fn expand_multiplies_pages_viewports_themes() {
        let pages = vec![
            PageRoute {
                route: "/".to_string(),
                artifact: "index.html".to_string(),
            },
            PageRoute {
                route: "/demo/entry/".to_string(),
                artifact: "demo/entry/index.html".to_string(),
            },
        ];
        let tasks = expand(
            &pages,
            DEFAULT_VIEWPORTS,
            &[Theme::Light, Theme::Dark],
            None,
        );
        assert_eq!(tasks.len(), 2 * 6 * 2);
        let filtered = expand(
            &pages,
            &[Viewport {
                width: 375,
                height: 667,
            }],
            &[Theme::Dark],
            Some("/demo/entry/"),
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id(), "/demo/entry/ 375x667 dark");
        assert!(tasks.iter().all(|task| !task.perf));
    }

    #[test]
    fn perf_tasks_sample_evenly_and_include_home() {
        let pages: Vec<PageRoute> = (0..10)
            .map(|index| PageRoute {
                route: if index == 0 {
                    "/".to_string()
                } else {
                    format!("/p{index}/")
                },
                artifact: format!("p{index}/index.html"),
            })
            .collect();
        let tasks = perf_tasks(&pages, 5);
        // 5 页 × 2 视口。
        assert_eq!(tasks.len(), 10);
        assert!(tasks.iter().all(|task| task.perf));
        assert!(tasks.iter().any(|task| task.page.route == "/"));
        // 视口就是两档性能口径，主题固定浅色。
        let viewports: Vec<String> = tasks.iter().map(|task| task.viewport.to_string()).collect();
        assert!(viewports.contains(&"390x844".to_string()));
        assert!(viewports.contains(&"1440x900".to_string()));
        assert!(tasks.iter().all(|task| task.theme == Theme::Light));
        assert_eq!(perf_tasks(&pages, 0), Vec::<LoadTask>::new());
    }

    #[test]
    fn viewport_lists_are_repeatable_and_comma_friendly() {
        assert_eq!(
            parse_viewports(&[]).expect("空输入取默认").len(),
            DEFAULT_VIEWPORTS.len()
        );
        let repeated =
            parse_viewports(&["375x667".to_string(), "768x1024".to_string()]).expect("重复旗标");
        assert_eq!(repeated.len(), 2);
        let comma = parse_viewports(&["375x667,390x844".to_string()]).expect("逗号列表");
        assert_eq!(comma.len(), 2);
        // 去重：同一档给两次只跑一次。
        let deduped =
            parse_viewports(&["375x667".to_string(), "375x667,375x667".to_string()]).expect("去重");
        assert_eq!(deduped.len(), 1);
        // 坏输入必须报错，不能静默忽略。
        assert!(parse_viewports(&["375".to_string()]).is_err());
        assert!(parse_viewports(&[",".to_string()]).is_err());
    }

    #[test]
    fn device_profile_matches_arch() {
        let profile = |width: u32| device_profile(Viewport { width, height: 800 });
        assert_eq!(profile(375), (3.0, true));
        assert_eq!(profile(390), (3.0, true));
        assert_eq!(profile(768), (2.0, true));
        assert_eq!(profile(1280), (1.0, false));
        assert_eq!(profile(1920), (1.0, false));
    }

    #[test]
    fn parse_sitemap_xml_extracts_and_dedupes_routes() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
<url><loc>https://example.org/a/abduction/</loc></url>
<url><loc> https://example.org/ </loc></url>
<url><loc>https://example.org/a/abduction/</loc></url>
<url><loc>https://example.org/a/b/?x=1&amp;y=2</loc></url>
</urlset>"#;
        let pages = parse_urls(xml, "https://example.org/").expect("解析 sitemap");
        let routes: Vec<&str> = pages.iter().map(|page| page.route.as_str()).collect();
        assert_eq!(routes, vec!["/", "/a/abduction/", "/a/b/"]);
        assert_eq!(pages[1].artifact, "a/abduction/");
    }

    #[test]
    fn parse_sitemap_strips_subpath_base_prefix() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset>
<url><loc>https://example.org/zola-sep/</loc></url>
<url><loc>https://example.org/zola-sep/a/</loc></url>
</urlset>"#;
        let pages = parse_urls(xml, "https://example.org/zola-sep/").expect("子路径 sitemap");
        let routes: Vec<&str> = pages.iter().map(|page| page.route.as_str()).collect();
        assert_eq!(routes, vec!["/", "/a/"]);
        // 纯路径清单本来就相对 base_url，带不带前缀都以路由原样使用。
        let lines = parse_urls("/a/\nb/\n", "https://example.org/zola-sep/").expect("路径行");
        let routes: Vec<&str> = lines.iter().map(|page| page.route.as_str()).collect();
        assert_eq!(routes, vec!["/a/", "/b/"]);
        // 绝对 URL 落在 base_url 路径之外必须报错，而不是变成错误路由。
        assert!(
            parse_urls(
                "https://example.org/other/",
                "https://example.org/zola-sep/"
            )
            .is_err()
        );
    }

    #[test]
    fn parse_url_lines_accepts_paths_and_rejects_cross_host() {
        let text = "\n# comment\n/a/one/\nb/two\nhttps://example.org/en/c/\n";
        let pages = parse_urls(text, "https://example.org/").expect("解析行");
        let routes: Vec<&str> = pages.iter().map(|page| page.route.as_str()).collect();
        assert_eq!(routes, vec!["/a/one/", "/b/two", "/en/c/"]);
        let cross = parse_urls("https://other.example/x/", "https://example.org/");
        assert!(cross.is_err(), "跨源 URL 必须报错");
        let empty = parse_urls("  \n# only comments\n", "https://example.org/");
        assert!(empty.is_err(), "空清单必须报错");
    }

    #[test]
    fn normalize_base_url_adds_slash_and_drops_query() {
        assert_eq!(
            normalize_base_url("https://example.org").expect("补斜杠"),
            "https://example.org/"
        );
        assert_eq!(
            normalize_base_url("https://example.org/en?x=1#f").expect("去查询片段"),
            "https://example.org/en/"
        );
        assert!(normalize_base_url("ftp://example.org/").is_err());
        assert_eq!(
            authority_of("https://example.org/").expect("authority"),
            "example.org"
        );
        assert_eq!(
            authority_of("http://127.0.0.1:8899/").expect("authority"),
            "127.0.0.1:8899"
        );
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-matrix-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }
}
