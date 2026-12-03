# 三宿主绘制契约问题与修改方案

> 版本：v1.0 · 日期：2026-12-04
> 来源：对 host-cpui / host-egui / host-gpui 三个宿主 canvas 翻译层与 cg-render 命令契约的一次交叉复核，
> 并核验了上游依赖源码（cpui-render 0.1.2、epaint 0.38、gpui-pre 0.3.10）。
> 结论先行：三级翻译架构（plan → `PaintCommand` → 宿主原语）成立，问题全部出在契约执行——
> 同一命令缓冲在三个宿主上渲染结果分叉，其中凹形填充与 gpui 自环不可见是面向用户的真缺陷；
> 环的二次控制点丢弃与 alpha 字节序歧义是内核侧需要修的编码问题。

## 问题清单

| # | 问题 | 严重度 | 证据 |
|---|------|--------|------|
| H1 | 凹形节点填充错误。内核形状含 `Star`/`Vee`（凹多边形，shapes.rs:81-90），`Polygon` 契约未限定凸。cpui 的 `Frame::polygon` 扫描线取最左/最右交点，仅支持凸（cpui-render canvas.rs:956-998）；epaint 0.38 填充走扇形三角化、假设凸（tessellator.rs:863）；gpui 用 lyon 细分、凹形安全。同一图在 cpui/egui 上凹口被填满。 | 真缺陷 | host-cpui canvas.rs:142-151、host-egui canvas.rs:142-155 |
| H2 | 自环在 gpui 宿主不可见。`emit_paint` 把环的 `loop_ctrls[0]` 放进 `ctrl_b` 且 `ctrl_a` 为空（commands.rs:151）；gpui `paint_curve` 的二次分支只检查 `ctrl_a`（canvas.rs:203-208），`(None, Some)` 落到直线分支，而环的 start==end，退化为零长度线。cpui/egui 把该形态当二次曲线处理，环可见。 | 真缺陷 | host-gpui canvas.rs:203-208 |
| H3 | 环第二控制点在发射时丢失，屏显≠导出。`loop_ctrls` 为两点（routing.rs:185-192），`emit_paint` 只用 `pair[0]`；导出光栅 `raster.rs:187-188` 用两点做 cubic。屏幕上环偏小，PNG 导出为完整三次环。 | 内核缺陷 | commands.rs:147-156 |
| H4 | 带控制点的曲线丢弃 `bends`。契约规定 bends 依序先于末段曲线绘制（commands.rs:58-60）；gpui 按契约实现（canvas.rs:199-208），cpui `flatten_curve`（canvas.rs:200-210）与 egui `paint_curve`（canvas.rs:209、220 的显式丢弃）在 ctrl 存在时丢掉 bends。当前内核不产生 ctrl+bends 组合（curved_edge bends 恒空、waypoint/manhattan 无 ctrl），属潜伏违规。 | 契约违规（暂不可达） | 见左 |
| H5 | 颜色 alpha 字节序歧义。文档规定 `0xRRGGBB` 或 `0xAARRGGBB`（commands.rs:6-7），但 `rubber_band_fill = 0x4a9eff22`（appearance.rs:344、363）按此约定读出 29% 透明酸绿，而 0x4a9eff 才是与 `rubber_band_stroke` 同系的蓝——值疑按 RRGGBBAA 书写。cpui/egui 按 ARGB 解析为半透明酸绿；gpui `rgb()` 只取低 24 位且 alpha 用命令级 opacity（gpui-pre color.rs:14-17）→ 不透明酸绿，选框盖住内容。host-gpui theme.rs:15"内核令牌无 alpha"的注释与 token 实际形态冲突。 | 编码不一致 | 见左 |
| H6 | 多行标签未落实契约。契约规定换行由宿主用 `split_label_lines` 处理（commands.rs:10-13）；gpui 逐行排版（canvas.rs:244-279），egui 由 galley 天然支持换行，cpui 的 `Frame::text` 是单基线原语（cpui-render frame.rs:680-728）且宿主 `paint_text` 未先行拆行（canvas.rs:215-239）→ 含显式换行的标签在 cpui 宿主基线与衬板尺寸均不正确。 | 宿主缺陷 | host-cpui canvas.rs:215-239 |
| H7 | 能力降级不对等。渐变仅 gpui 实现（canvas.rs:229-233），cpui/egui 取 start 纯色；节点 `image` 三宿主均无绘制路径且 `emit_paint` 亦无对应命令；`Triangles` 合批提示（commands.rs:71-75）只有 gpui 遵循。 | 已知取舍 | 见左 |
| H8 | gpui 主题接线断裂。`graph_view` 硬编码 `GraphTokens::light()`（canvas.rs:56），不接收 tokens；本 crate 的 `theme::from_kit` 无绘制路径调用；canvas.rs:51-54 的 labels 克隆自赋是无效代码（顺序由 `emit_paint` 天然保证）。暗色应用中 compound 容器与选框仍取浅色主题色。 | 宿主缺陷 | host-gpui canvas.rs:51-56 |

## 修改方案

### F1（H1）凹形分解下沉内核，三宿主共用

在 cg-render 增加"节点多边形 → 凸片列表"的分解工具（ear-clipping 或按形状手工给出凸片划分：星形 5 片、vee 2 片即可），`Polygon` 契约补充"顶点表可能为凹，宿主若填充原语仅支持凸须按凸片提交"。cpui/egui 用分解结果逐片填充，gpui 保持不变。分解结果随 `PaintedNode.points` 一起版本化缓存，避免每帧重复计算。导出光栅的填充路径需一并复核是否存在同样的凸假设。

### F2（H2+H3）先修内核发射，再修 gpui 兜底

`emit_paint` 对环改为发射 `(ctrl_a=Some(pair[0]), ctrl_b=Some(pair[1]))` 的 cubic，与 raster 导出对齐；三宿主的 double-ctrl 分支均已存在（cpui cubic 采样、egui `CubicBezierShape`、gpui `cubic_bezier_to`），无需新增能力。同时给 gpui `paint_curve` 补 `(None, Some)` 的二次兜底分支，保持与 cpui/egui 对称，防契约未来再分叉。

### F3（H4）按契约补 bends，或收窄契约

推荐按契约补齐：cpui 在 `flatten_curve` 贝塞尔分支先折 start→bends 再接曲线采样；egui 在 bezier 分支前对 bends 段补 `painter.line`。若判定"带途经点的贝塞尔"永远不可达，则改为在 commands.rs 契约注释中明令禁止该组合并加调试断言，二选一，不许维持现状的三宿主各画各的。

### F4（H5）统一为"24 位色 + opacity 字段"单约定

内核约定改为：`u32` 颜色恒为 `0xRRGGBB`，半透明一律走命令级 opacity。`rubber_band_fill` 改为 `0x4a9eff`，`emit_paint` 环发 Quad 时携带专用 token 级不透明度（`GraphTokens` 增 `rubber_band_alpha: f32`，默认 0x22/255）。cpui/egui 删除 `hex > 0xFFFFFF` 的 ARGB 分支及其测试用例，gpui 与 theme.rs 注释随新约定自洽。此项与 F2 同属内核契约修改，应同批落地并跑 gpui 宿主既有测试。

### F5（H6）cpui 宿主补多行文本

`paint_text` 先用 `split_label_lines` 拆行、按 `line_height` 逐行调 `Frame::text`，衬板取整块尺寸。补一条含 `\n` 的 plan→命令→宿主纯函数级测试（拆行数与逐行 y 偏移可断言，无需像素）。

### F6（H8）graph_view 接收 tokens、清理死代码

`graph_view` 增加 `tokens: &GraphTokens` 参数，demo 的 view_canvas 以 `theme::from_kit(cx.theme())` 结果传入；删除 canvas.rs:51-54 的无效克隆。属签名变更，项目无向后兼容负担，直接改。

### F7（H7）记录与排期

渐变降级与图片不绘制维持为已声明的宿主取舍，在 `cpui-host-painting.md` 已记录，不改；待内核为 `image` 增设命令后再开宿主分支。`Triangles` 合批列为低优先性能项，不入本轮。

## 实施批次

| 批次 | 内容 | 依赖 |
|---|---|---|
| 1 内核契约 | F2 环发射、F4 颜色单约定（同批改 commands.rs/appearance.rs/host theme） | 无 |
| 2 宿主缺陷 | F1 凹形分解（内核工具+cpui/egui 接入）、F5 cpui 多行、F6 gpui tokens、F2 的 gpui 兜底分支 | 批次 1 |
| 3 契约补齐 | F3 bends（或契约收窄） | 批次 1 |

## 验证

每批以 `cargo clippy --all-targets` 与 `cargo test -p compograph-render -p compograph-host-cpui -p compograph-host-egui -p compograph-host-gpui` 为准；H1/H2/H5 属视觉行为，另按 `manual-observation-checklist.md` 增补三项人工核对：星形/vee 节点三宿主截图比对、自环在 demo 中可见且与 PNG 导出一致、暗色主题下选框半透明且不遮挡节点。

## 关联文档

- 现状描述见 [`../architecture/cpui-host-painting.md`](../architecture/cpui-host-painting.md)（其中"有意简化"一节关于渐变的表述仍成立，关于 alpha 的表述以本方案 F4 为准）。
- 宿主可移植性总设计见 [`compograph-host-portable-core-design.md`](./compograph-host-portable-core-design.md)。
