# 响应式图片 POC（Zola `resize_image`，2027-01-01）

对应决策 D8：先做约 100 张 PNG 图谱的 POC，评估收益、构建时间与磁盘，再决定是否由构建器离线生成 `srcset`/WebP。
环境：Zola 0.23.6，本机 Windows x64（Git Bash）。POC 临时站点在仓库 `reports/poc-responsive/`（gitignored）；构建耗时为**单次运行**观测值（未预热、未取多次中位数），仅作量级比较。

## 样本

- 从生产站点构建产物 `static/` 的 732 张 PNG（合计 44,426,666 B）中按体积升序排序后均匀取样：取索引 `int((i + 0.5) * 732 / 100) + 1`（i = 0..99），共 **100 张**（合计 6,049,291 B），复制为 `static/src/001.png…100.png`。
- 模板循环调用 `get_image_metadata` + `resize_image(path, width=w, op="fit_width", format="webp", quality=75)`，档位 `[480, 960, 1440]`，仅在原图宽度大于档位时生成（与主题 `image`／`figure` 组件的宽度跳过逻辑一致）。
- 对照：同一站点、同一批图、不调用 `resize_image` 的基线构建（模板只输出 `<img width height loading=lazy decoding=async>`）。

## 结果

| 指标 | 基线（不缩放） | 缩放（WebP，quality=75） |
| ---- | ---- | ---- |
| 构建耗时（单次，含 100 张复制与渲染） | 296 ms | 1,661 ms（+1.37 s） |
| `public/` 总字节 | 6,060,307 B | 6,833,276 B（+772,969 B） |
| 产物文件数 | 103 | 163（+60 个 WebP） |
| 生成 WebP 文件数/字节 | — | 60 个 / 764,718 B |

- 100 张样本中 **6 张被 Zola 跳过/无法编码**：5 张 `8-bit gray+alpha` + 1 张 `8-bit grayscale` PNG 调用 `resize_image(format="webp")` 直接让构建失败：
  `ERROR Failed to process image: … Reason: Unable to load this kind of image with webp`。
  其余 `RGB`/`RGBA`/`colormap` 类型正常。
- 94 张可处理样本（5,020,400 B）中：
  - 57 张原图宽度 ≤ 480px，未产生任何变体；
  - 37 张产生了 60 个 WebP 变体（宽度 480/960/1440 中 ≤ 原宽者）。这 37 张原图合计 **4,252,741 B**，其最大档 WebP 合计 **561,092 B**（中位比例 **20.3%**，范围 1.25%–70.2%）；全部 60 个变体合计 764,718 B。
- Zola 把处理结果写到 `static/processed_images/`（持久化到源目录）并在构建时复制到 `public/processed_images/`，同一批变体在磁盘上出现两份（POC 实测 60 个文件在两处各一份）。

## 结论与建议

1. **收益成立**：大图（几十万到 >1 MB 的 PNG 图谱）转 WebP 后体积降到原图约 1%–70%（中位 ~20%），构建期 `resize_image` 在本机约 +1.4 s / 94 张（按此比例外推 732 张 PNG 约 +10–15 s，属估算，未在全量集上实测）。
2. **不能直接在生产启用**：
   - 生产正文 1,956 个文件引用图片（约 1,806 处 Markdown 图片 + 7,592 个 raw `<img>`），且 `skip_content_templating = ["**/*.md"]` 使内容级 Tera 组件（`image`／`figure`）不可用；
   - `resize_image` 对 SVG 与远端 URL 会直接构建失败（已知），POC 新增实测：**gray / gray+alpha PNG 的 WebP 编码失败**；
   - `static/processed_images/` 会持久化并被复制，需纳入清理/缓存预算。
3. **最佳落地路径（另立实现项）**：由 SEP-CN 构建器在暂存阶段离线处理——白名单位图（PNG/JPEG）先统一归一化为 RGBA，再生成 WebP 多尺寸 `srcset` 并在 Markdown 里输出 `<picture>`；SVG/远端/不支持类型保持原图；产出写到站点静态目录并纳入预算与清洁检查。主题现有 `resize_image` 组件分支保留给通用小站与演示站。
