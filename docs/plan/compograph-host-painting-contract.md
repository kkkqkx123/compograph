# 三宿主绘制契约问题与修改方案

> 版本：v2.0 · 日期：2026-12-04（v1.0 复核结论成立，本版仅修正实施方向）
> 核验范围：host-cpui / host-egui / host-gpui 三宿主 canvas 翻译层与 cg-render 命令契约交叉复核，
> 并核验上游依赖源码（cpui-render 0.1.2、`epaint` 0.38、gpui-pre 0.3.14）。
> 结论先行：三级翻译架构（plan → `PaintCommand` → 宿主原语）成立，问题全部出在契约执行——
> 同一命令缓冲在三个宿主上渲染结果分叉，其中凹形填充与 gpui 自环不可见是面向用户的真缺陷；
> 环的二次控制点丢弃与 alpha 字节序歧义是内核侧需修的编码问题。
> v1.0 的证据链经逐项复验成立；本版对 F1/F3/F4 的实施方向做了收敛（详见“相对 v1.0 的方向修正”）。

## 设计合理性总评

原档把“同一缓冲三处分叉”定位为契约执行问题而非架构问题，判断准确：plan 与宿主之间已有
`PaintCommand` 做框架无关缓冲，复用同一顶点表做绘制/导出/命中的思路也成立。
H1–H8 的证据均可在当前源码与上游源码中找到对应：

- cpui 上游 `canvas.rs` 的 `polygon` 明确注释只填凸多边形，逐行只取最左/最右交点；
  `epaint` 0.38 填充走扇形三角化（`triangulate_convex_path`），调用方是 `convex_polygon`；
  gpui 走 lyon 细分，凹形安全。三宿主对同一凹顶点的处理必然分叉，H1 成立。
- `emit_paint` 对环只发 `pair[0]`、gpui 二次分支只看 `ctrl_a`、光栅用两点做三次，
  三处代码互相印证，H2/H3 成立。
- cpui/egui 在有控制点时丢 `bends`、gpui 按“先 bends 后曲线”实现、光栅走“有 bends
  则忽略控制点”的三方分叉存在，但当前路由构造器从不产生该组合（`curved_edge` 的
  bends 恒空，manhattan/waypoint 的 ctrl 恒空，环的 bends 恒空），H4“暂不可达”成立。
- `0x4a9eff22` 按 ARGB 解析是半透明酸绿、按 RRGGBBAA 解析是半透明蓝，
  与同系 `rubber_band_stroke` 的蓝色只在后一种解读下自洽；gpui `rgb()` 只取低 24 位，
  高字节直接丢弃；三个宿主 theme 注释写“无 alpha”而令牌仍是 8 位，
  光栅 `tint_to_rgb` 已是纯 RGB，H5 编码不一致成立。
- cpui `Frame::text` 是单基线原语而宿主未先拆行，gpui 已逐行排版，H6 成立。
- 渐变/图片/合批的取舍现状与 H7 描述一致；gpui `graph_view` 硬编码浅色令牌、
  labels 无效克隆与 H8 描述一致。

因此原档“修契约执行、不动三级架构”的总方向合理，无需推翻。下面只收敛三处实施方向，
避免引入不必要的 API 与未经验证的分支。

## 相对 v1.0 的方向修正

| 原方案 | 修正 | 理由 |
|---|---|---|
| F1 要求 Polygon 契约写“可能为凹，宿主按凸片提交”，分解结果随 plan 版本化缓存 | 改为：`Polygon` 仍发单个凹顶点表（ Босс `emit_paint` 不拆）；内核新增纯函数 `convex_fill_pieces`，cpui/egui 在填充时逐片提交，gpui 保持单路径不变；不做版本化缓存 | Star 按中心扇形拆 10 个三角形、Vee 按对角线拆 2 个三角形即可，每次填充的计算量可忽略，缓存反而增加失效负担；gpui 若改收多片会把单个线性渐变拆成逐片渐变，出现接缝。保持单命令 + 宿主侧拆分，既修凸假设又保住 gpui 渐变。 |
| F3 推荐“按契约补齐 bends+曲线” | 改为收窄契约：明令 bends 与控制点互斥，加 `debug_assert`，宿主与光栅不动 | 该组合无生产者、无测试、无 UI 入口；补齐要在三宿主一光栅补四处未经验证的拼接语义，违背最小改动。互斥断言下现有分支已正确（有控则 bends 为空，无控才走折线），光栅“有 bends 忽略控制点”与宿主“有控忽略 bends”在互斥前提下等价。 |
| F4 新增 `GraphTokens::rubber_band_alpha` 令牌字段 | 改为常量不透明度：令牌恒为 `0xRRGGBB`，选框 Quad 的不透明度由 `emit_paint` 填常量 `0x22/255` | 深浅两套令牌的 alpha 相同、无主题化需求；加字段是多余 API。常量随命令下发，宿主现有“颜色 × 命令级 opacity”路径直接生效，主题映射继续只产 RGB。 |

## 问题清单

| # | 问题 | 严重度 | 证据 |
|---|------|--------|------|
| H1 | 凹形节点填充错误。内核形状含 `Star`/`Vee`（凹多边形，shapes.rs:81-90），`Polygon` 契约未限定凸。cpui 的 `Frame::polygon` 扫描线取最左/最右交点，仅支持凸（cpui-render canvas.rs 凸注释与实现）；epaint 0.38 填充走扇形三角化、假设凸（`triangulate_convex_path`）；gpui 用 lyon 细分、凹形安全。同一图在 cpui/egui 上凹口被填满。 | 真缺陷 | host-cpui canvas.rs:142-151、host-egui canvas.rs:142-155 |
| H2 | 自环在 gpui 宿主不可见。`emit_paint` 把环的 `loop_ctrls[0]` 放进 `ctrl_b` 且 `ctrl_a` 为空（commands.rs:151）；gpui `paint_curve` 的二次分支只检查 `ctrl_a`（canvas.rs:203-208），`(None, Some)` 落到直线分支，而环的 start==end，退化为零长度线。cpui/egui 把该形态当二次曲线处理，环可见。 | 真缺陷 | host-gpui canvas.rs:203-208 |
| H3 | 环第二控制点在发射时丢失，屏显≠导出。`loop_ctrls` 为两点（routing.rs:185-192），`emit_paint` 只用 `pair[0]`；导出光栅 `raster.rs:187-188` 用两点做三次。屏幕上环偏小，PNG 导出为完整三次环。 | 内核缺陷 | commands.rs:147-156 |
| H4 | 带控制点的曲线丢 `bends`。契约注释称 bends 依序先于末段曲线绘制（commands.rs:58-60）；gpui 按契约实现（canvas.rs:199-208），cpui `flatten_curve`（canvas.rs:200-210）与 egui `paint_curve`（canvas.rs:209、220 的显式丢弃）在 ctrl 存在时丢掉 bends。当前内核不产生 ctrl+bends 组合（curved_edge bends 恒空、waypoint/manhattan 无 ctrl），属潜伏分叉。 | 契约分叉（暂不可达） | 见左 |
| H5 | 颜色 alpha 字节序歧义。文档规定 `0xRRGGBB` 或 `0xAARRGGBB`（commands.rs:6-7），但 `rubber_band_fill = 0x4a9eff22`（appearance.rs:344、363）按此约定读出 29% 透明酸绿，而 0x4a9eff 才是与 `rubber_band_stroke` 同系的蓝——值疑按 RRGGBBAA 书写。cpui/egui 按 ARGB 解析为半透明酸绿；gpui `rgb()` 只取低 24 位且 alpha 用命令级 opacity（gpui-pre color.rs:14-17）→ 不透明酸绿，选框盖住内容。host theme“内核令牌无 alpha”的注释与令牌实际形态冲突；光栅 `tint_to_rgb` 已是纯 RGB 取低 24 位。 | 编码不一致 | 见左 |
| H6 | 多行标签未落实契约。契约规定换行由宿主用 `split_label_lines` 处理（commands.rs:10-13）；gpui 逐行排版（canvas.rs:244-279），egui 由 galley 天然支持换行，cpui 的 `Frame::text` 是单基线原语（frame.rs:680-728）且宿主 `paint_text` 未先行拆行（canvas.rs:215-239）→ 含显式换行的标签在 cpui 宿主基线与衬板尺寸均不正确。另：label plan 定义 origin 为上边缘、向下扩展，cpui 现状按中心锚定，单行亦与约定差半行。 | 宿主缺陷 | host-cpui canvas.rs:215-239 |
| H7 | 能力降级不对等。渐变仅 gpui 实现（canvas.rs:229-233），cpui/egui 取 start 纯色；节点 `image` 三宿主均无绘制路径且 `emit_paint` 亦无对应命令；`Triangles` 合批提示（commands.rs:71-75）只有 gpui 遵循。 | 已知取舍 | 见左 |
| H8 | gpui 主题接线断裂。`graph_view` 硬编码 `GraphTokens::light()`（canvas.rs:56），不接收 tokens；本 crate 的 `theme::from_kit` 无绘制路径调用；canvas.rs:51-54 的 labels 克隆自赋是无效代码（顺序由 `emit_paint` 天然保证）。暗色应用中 compound 容器与选框仍取浅色主题色。 | 宿主缺陷 | host-gpui canvas.rs:51-56 |

## 修改方案（v2 收敛版）

### F1（H1）内核给凸片工具，cpui/egui 填充时拆，gpui 不动

在 `shapes.rs` 新增纯函数 `convex_fill_pieces(shape, points)`：Star 以形心扇形拆 10 个
三角形，Vee 以对角线拆 2 个三角形，其余形状原样返回单片。`emit_paint` 保持单个
`Polygon` 不变（含凹顶点），`Polygon` 契约补写“顶点表可能为凹，填充原语仅支持凸的
宿主须用该工具逐片提交”。cpui/egui 的 `Polygon` 分支改为逐片 `polygon`/`convex_polygon`；
渐变降级（取 start 纯色）本就逐片无缝。gpui 保持单 `add_polygon` 路径，渐变映射不变。
光栅 `fill_polygon` 走射线法本就支持凹形，不动。不做 plan 级缓存：每节点至多十余个
三角形，逐帧拆分开销可忽略。

### F2（H2+H3）先修内核发射，再修 gpui 对称分支

`emit_paint` 对环改为显式分支：`loop_ctrls == Some([a, b])` 时发
`(ctrl_a=Some(a), ctrl_b=Some(b))` 三次，与光栅 `edge_path` 对齐；非环保持
`(ctrl, None)`。三宿主的双控分支已存在（cpui 三次采样、egui `CubicBezierShape`、
gpui `cubic_bezier_to`），无需新增能力。同时把 gpui `paint_curve` 的二次分支改为
`ctrl_a.or(ctrl_b)`，与 cpui/egui 的 `(Some, None) | (None, Some)` 对称——这是契约对称性
补齐，不是为旧缓冲加兜底。

### F3（H4）收窄契约，加断言，不补宿主分支

`Curve` 契约改为互斥定义：bends 与控制点不同时出现——环用双控且 bends 为空，
manhattan/waypoint 用 bends 且无控，普通曲线用单控且 bends 为空。
`emit_paint` 发射 `Curve` 前加 `debug_assert` 锁定该不变式。
现有四实现在互斥前提下均正确（有控分支的 bends 必空、无控分支才读 bends），
cpui/egui/raster 均不动。`flatten_curve` 与 egui `paint_curve` 的签名保持现状，
仅把注释从“bends 先于曲线”改为互斥说明，避免后人误补拼接语义。

### F4（H5）统一为“24 位色 + 命令级 opacity”单约定，不加令牌字段

内核约定改为：`u32` 颜色恒为 `0xRRGGBB`，半透明一律走命令级 opacity。
`rubber_band_fill` 改为 `0x4a9eff`，`emit_paint` 的选框 Quad 以常量
`RUBBER_BAND_FILL_OPACITY = 0x22/255` 发射（与旧高字节数值一致），描边保持不透明。
cpui/egui 删除 `hex > 0xFFFFFF` 的 ARGB 分支及其测试用例，`hex_to_color` 只解低 24 位；
gpui `rgb()` 与 theme“无 alpha”注释随新约定自洽。此项与 F2 同属内核契约修改，同批落地。

### F5（H6）cpui 宿主补多行文本，按上边缘锚定

`paint_text` 先用 `split_label_lines` 拆行（含超长硬换行），步进用内核
`line_height(size)`，逐行调 `Frame::text`；基线按“上边缘 + 行号×步进 + ascent”
计算，与 `label_envelope`“origin 为上边缘、向下扩展”及 gpui 逐行路径一致。
衬板取整块尺寸（最大行宽 + padding，总高 = 行数×步进 + padding）。
单行路径的半行位移随本次一并归位到上边缘锚定。补一条 plan→命令→宿主纯函数级测试
（拆行数与逐行 y 偏移可断言，无需像素）。

### F6（H8）graph_view 接收 tokens、清理死代码

`graph_view` 增加 `tokens: &GraphTokens` 参数，`demo` 的 view_canvas 以
`theme::from_kit(cx.theme())` 结果传入；删除 canvas.rs:51-54 的无效克隆。
属签名变更，项目无向后兼容负担，直接改。

### F7（H7）记录与排期

渐变降级与图片不绘制维持为已声明的宿主取舍，在 `cpui-host-painting.md` 已记录，不改；
待内核为 `image` 增设命令后再开宿主分支。`Triangles` 合批列为低优先性能项，不入本轮。

## 实施批次

| 批次 | 内容 | 依赖 |
|---|---|---|
| 1 内核契约 | F2 环发射、F4 颜色单约定（同改 commands.rs/appearance.rs/宿主 theme 注释自洽处） | 无 |
| 2 宿主缺陷 | F1 凹形工具（内核工具+cpui/egui 接入）、F5 cpui 多行、F6 gpui tokens、F2 的 gpui 对称分支 | 批次 1 |
| 3 契约收敛 | F3 bends 互斥（契约注释 + `debug_assert`） | 批次 1 |

## 验证

每批以 `cargo clippy --all-targets` 与 `cargo test -p compograph-render -p compograph-host-cpui -p compograph-host-egui -p compograph-host-gpui` 为准；
H1/H2/H5 属视觉行为，另按 `manual-observation-checklist.md` 增补三项人工核对：
星形/vee 节点三宿主截图比对、自环在 demo 中可见且与 PNG 导出一致、
暗色主题下选框半透明且不遮挡节点。

## 关联文档

- 现状描述见 [`../architecture/cpui-host-painting.md`](../architecture/cpui-host-painting.md)
 （其中“有意简化”一节关于渐变的表述仍成立，关于 alpha 的表述以本方案 F4 为准）。
- 宿主可移植性总设计见 [`compograph-host-portable-core-design.md`](./compograph-host-portable-core-design.md)。
