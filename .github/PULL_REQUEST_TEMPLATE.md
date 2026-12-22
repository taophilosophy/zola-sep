## 改动说明

<!-- 改了什么、为什么改；关联 issue 用 Closes #N -->

## 自检

- [ ] `cargo test --locked --manifest-path tools/Cargo.toml --workspace`
- [ ] `cargo fmt --manifest-path tools/Cargo.toml --all --check` 与 `clippy -D warnings`
- [ ] `sepctl gates --leg linux --run --except browser`
- [ ] 改了模板/CSS/JS 时：`sepctl browser --target local --build --fail-on serious`
- [ ] 改了主题选项/组件/文案时同步 `theme.toml`、`CHANGELOG.md` 与 `content/docs/`
- [ ] 涉及部署链时说明对 `deploy-pages.yml` / `release.yml` 的影响
