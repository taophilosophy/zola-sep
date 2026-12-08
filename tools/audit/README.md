# tools/audit

zola-sep 的产物审计器（Rust，维护侧工具；主题使用者不需要 Rust）。

检查 `public/`：

- 脚本与样式等主题资源不得指向站外（显式配置的 Google Analytics 域名除外）；
- 正文图片的站外引用只告警；
- 引用的本地文件必须真实存在；
- `img` 必须有 `alt`；
- 每页恰好一个 `h1`（404 页面按语言列出多个区块，豁免）；
- `id` 不重复，页内锚点必须能落到目标元素；
- `--expect-integrity` 时本地样式表与脚本必须带 `integrity`。

```sh
zola build
cargo run --manifest-path tools/audit/Cargo.toml -- public --expect-integrity
```

`base_url` 默认从站点根 `zola.toml` 读取，也可用 `--base-url https://example.com/` 指定。
CI 在 zola job 的构建之后运行本工具。
