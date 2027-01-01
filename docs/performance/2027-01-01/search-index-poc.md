# 内置搜索索引 vs Pagefind POC（2027-01-01）

对应决策 D11：用同一批页面比较 Zola 内置搜索索引与 Pagefind 的体积、构建耗时、中文支持与加载模式，再决定是否替换。
环境：Zola 0.23.6（官方预编译二进制）、Pagefind 1.6.0 CLI、本机 Windows（Git Bash）；POC 临时站点在仓库 `reports/poc-search-*`（gitignored）。以下耗时均为**单次运行**观测值，未预热、未取多次中位数，仅作量级比较。

## 样本

- 从生产暂存内容按路径排序均匀抽样：
  - 100 个 zh 页面（2,644,006 B）+ 复制全部 59 个 `_index*.md`（合计 2,655,807 B）；
  - 100 个 en 页面（11,272,922 B）+ 同样 59 个 `_index*.md`。
- 内容模板最小化：`page.html` 输出 `<html lang>` + `<h1>` + `data-pagefind-body` 正文；`skip_content_templating = ["**/*.md"]`（与生产一致）；`link_checker.internal_level = "warn"`（样本只含部分页面，缺省 @/ 目标按 warn 放行）。
- 复现配置（英文样本）：

```toml
base_url = "https://example.com/"
default_language = "zh"
build_search_index = false
skip_content_templating = ["**/*.md"]

[search]
index_format = "elasticlunr_json" # 对照时换为 "fuse_json"

[languages.en]
build_search_index = true

[link_checker]
internal_level = "warn"
```

## 内置索引：中文直接不可用

对 100 个 zh 页面开启 `build_search_index = true`（默认语言 zh）：

```
ERROR Failed to build the site
ERROR Tried to build search index for language zh which is not supported
```

官方 `zola@0.23.6` 预编译二进制未编入 `indexing-zh` 特性（需自行 `cargo build --features indexing-zh`，二进制约 +5 MB；部署链目前钉官方二进制）。因此中文站点的“内置索引”在现口径下无法启用。

## 内置索引：英文样本（production-like 配置）

配置同上；Zola 只为 `[languages.en]` 建索引。100 个 en 页面 + 其中 28 个 en section 共计 **128 个文档**（默认语言 31 个 section 未开启索引，不收录）：

| 指标 | elasticlunr_json | fuse_json |
| ---- | ---- | ---- |
| 构建耗时（单次） | 2,886 ms（另一次 5,075 ms） | 1,358 ms（另一次 2,498 ms） |
| 无索引基线构建耗时（单次） | 758 ms（另一次 1,442 ms） | 同左 |
| 索引文件（`search_index.en.json`） | 27,227,614 B | 10,171,666 B |
| 索引 gzip -9 | 4,330,337 B | 3,180,338 B |
| 索引文档数 | 128 | 128 |
| 附带运行时 | `elasticlunr.min.js` 18,062 B | 无（未附 fuse.js） |
| documentStore | 10,186,889 B | — |

- 两份索引产物已保存在本机 `reports/poc-search-elastic.json` 与 `reports/poc-search-fuse.json`（gitignored，可重跑 `zola build` 复算）。
- 该索引是**单体文件**：使用时必须整份下载（gzip 后仍 3.2–4.3 MB），且 Zola 不提供查询 UI；中文需自编译 Zola。
- elasticlunr 比 fuse 大致 2.7× 原始体积、1.36× gzip 体积（按上表实测值计算）。

## Pagefind 同一样本

`pagefind --site public --output-subdir pagefind`（Pagefind 1.6.0，100 en 页面，87,043 词，单次运行）：

| 指标 | 值 |
| ---- | ---- |
| 运行耗时 | 5,806 ms |
| bundle 总字节 / 文件数 | 7,908,361 B / 209 |
| `index/`（96 文件） | 3,913,299 B |
| `fragment/`（100 文件） | 3,353,721 B |
| JS + wasm 运行时等 | ~640 KB（其中 `pagefind-ui.js` 310 KB；主题使用自研 `search.js`，不加载 UI 包） |
| gzip 后总量（逐文件 -9） | 7,515,388 B（Pagefind 文件已为压缩态，几乎不可再压） |

Pagefind 按查询按需加载索引与片段（单片 ~60–126 KB），不会让客户端一次下载全部索引；其中文测试（两页 `lang="zh"` HTML）确认生成 `zh_*.pf_index` / `zh_*.pf_fragment`（本地二进制 21.9 MB，部署链固定 extended 1.6.0 并带 SHA-256 校验）。

## 生产全量 Pagefind（参考）

对真实生产构建（`reports/prod-link-test/public`，主题新版本构建）单次运行：

- 索引 2 个语言、2,463 个页面、841,673 词；耗时 223.2 s（进程总 381.8 s，本机 Windows）。
- 输出 160,659,134 B / 3,952 文件；其中 `index/` + `fragment/` 159,979,361 B。
- 语言文件：en 2,426 fragments / 1,387 index；zh 37 fragments / 88 index（zh 多为 stub 页，被主题 `noindex`/Pagefind 跳过）。
- 产物体积预算仍通过（站点构建前 `public_mb=587.9`，加 Pagefind 后约 748 MB < 900 MB 预算）。

## 结论

- 保持 **Pagefind**：Zola 官方二进制无法为中文建索引；即使只索引英文，100 页样本的内置单体索引（gzip 3.2–4.3 MB）也显著大于 Pagefind 的按需片段；内置索引无 UI、无按块加载、无 CJK 分词。
- 不建议改用内置索引，也不建议为此自编译 Zola（+5 MB 二进制、CI/部署链换钉版成本高）。后续如需优化 Pagefind 体积/耗时，可评估 `--max-fragments`、限制索引正文范围（`data-pagefind-ignore`）等 Pagefind 侧手段。
