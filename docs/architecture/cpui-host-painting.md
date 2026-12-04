# CPUI 宿主节点绘制链路（host-cpui）

> 日期：2026-12-03 · 基于 `crates/host-cpui` 与 `crates/cg-render` 当前源码核验产出

## 结论概览

compograph 采用「内核无 UI 依赖 + 宿主适配层」架构：`cg-render` 只产出框架无关的
绘制缓冲（resolved plan → paint command），`compograph-host-cpui` 负责把这份缓冲
逐条翻译到 CPUI 的 `cpui_render::Frame` 上。节点绘制不经过 CPUI 的控件/retained
体系，走立即模式的自定义区域（`ui.custom`）+ 手写 Frame 原语。宿主端无实体、无订阅，
应用以普通值持有 store、driver、positions、camera 与交互状态。

## 分层与依赖方向

`host-cpui` 依赖五个内核 crate（geometry/graph/layout/render/types/interact）加
`cpui`（见 `crates/host-cpui/Cargo.toml`），是内核与 CPUI 之间唯一的接触面。
内核 crate 不依赖任何 UI 框架，`PaintCommand` 因此保持框架无关（AGENTS.md 的严格
DAG 约束）。

模块分工（`crates/host-cpui/src/lib.rs` 的模块文档）：

| 模块 | 职责 |
|---|---|
| `canvas` | 把绘制缓冲翻译到 `cpui_render::Frame`；声明图形区域 |
| `driver` | `LayoutDriver` 让模型空间 `Positions` 与 store 同步，按帧预算同步跑布局引擎 |
| `input` | 把每帧 `cpui::Input` 转换为内核 `GraphInput` |
| `theme` | 把 CPUI `cpui::Theme` 映射为内核 `GraphTokens` |
| `lib.rs` | `update_graph` 跑变更闭包并 drain 内核事件，调用方据此决定是否重绘 |

## 节点绘制全链路

```
GraphStore + Positions + Camera
   │  cg-render/src/view/nodes.rs
   │  paint_nodes / paint_nodes_for / paint_nodes_for_level / paint_single_node_for_level
   ▼  （视口裁剪、LOD 降级、样式解析 → 屏幕像素多边形）
Vec<PaintedNode> ──► canvas::resolve_plans 组装 ResolvedPlans
   │  cg-render/src/commands.rs::emit_paint(plans, images, tokens, &mut commands)
   ▼
Vec<PaintCommand> ──► canvas::paint_graph(frame, clip, plans, images, tokens)
   │  逐条 match → cpui Frame 原语
   ▼
cpui_render::Frame（rect / rounded / polygon / stroke / text）
```

### 1. 内核侧：节点 plan 生成（cg-render）

- `view/nodes.rs::paint_single_node_for_level`（约 136 行起）由 `positions` +
  `camera` 算出屏幕坐标，`origin = screen - side/2`，并把形状顶点表平移进屏幕
  坐标写入 `points`（约 168–174 行）。节点缺失或出屏直接返回 `None`，即视口裁剪。
- `PaintedNode`（`view/plans.rs`）携带：`origin`/`side`（方形快速路径）、
  `fill`（纯色或渐变 `NodeFill`）、`stroke`/`stroke_width`/`opacity`、`shape`、
  `points`（屏幕像素多边形，绘制/导出/测试共用同一顶点表）、`image`。
- LOD 规则：minimal 细节级把所有形状降级为方形并清掉 `image`，保留快速实心路径；
  选择/高亮经 `node_style` 解析进 fill，不改样式表。
- `emit_paint`（`commands.rs`）把 plan 降级为 `PaintCommand`，节点分两条路径：
  - `NodeShape::Square` → `Quad`（矩形填充）+ 可选 `Image` + `Outline`
    （`square_loop` 四点闭合描边）；
  - 其余形状 → `Polygon`（`points` 填充）+ `Outline`（同一 `points` 闭合描边），
    不发射图片命令。
- 图片只在缓存状态为就绪且节点为方形时发射。命令带稳定图片键、`fit_rect`
  算好的目标矩形、节点 body 裁剪矩形与节点透明度；`Minimal` 档、未知键、
  未就绪、失败与非方形节点一律保留纯色填充，不发射占位或错误图元。
- 绘制顺序固定：containers → edges → arrowheads → nodes（填充 → 图片 → 描边）
  → labels → rubber band。箭头按 `tint` 用 `BTreeMap` 分组为单个 `Triangles`
  批量，适配层可自由合批。
- `PaintCommand` 共七种：`Quad`、`Outline`、`Curve`、`Triangles`、`Polygon`、`Image`、
  `Text`，其中 `Quad`/`Polygon` 的填充是 `PaintFill::Solid` 或双端线性渐变
  `Gradient`。

### 2. 宿主侧：PaintCommand → CPUI Frame（host-cpui/src/canvas.rs）

`paint_graph` 先调用 `emit_paint` 展开命令缓冲，再逐条 `paint_command` 翻译：

| PaintCommand | CPUI Frame 调用 | 说明 |
|---|---|---|
| `Quad` | `frame.rect` / `frame.rounded` | `radius > 0` 走圆角，否则直角矩形 |
| `Polygon` | `frame.polygon` | 点数 ≥3 才画，填充色经 `fill_to_color` |
| `Outline` | `frame.stroke(stroke_path(…))` | 点序列拆成 `Stroke::Line` 线段数组，`closed` 时补闭合段（173–188 行） |
| `Curve` | `frame.stroke` | 先用内核共享采样器 `flatten_curve` 打平：三次贝塞尔 16 段、二次 12 段、无控制点则折线直连（193–211 行），与导出光栅化器视觉一致 |
| `Triangles` | 逐多边形 `frame.polygon` | 箭头批量，颜色经 `hex_to_color` |
| `Image` | `frame.with_opacity` + `frame.pixels_scaled` | 按命令键从 `ImageCache` 取宽高与 RGBA 字节直接绘制；`pixels_scaled` 为最近邻放大，`clip` 取节点 body 与视口 clip 的交集，透明度经 `with_opacity` 包裹 |
| `Text` | `frame.measure` + `frame.metrics` + `frame.text` | 上边缘锚定、向下扩展：先 `split_label_lines` 拆行（含超长硬换行），步进 `line_height(size)`，`left = at.x - w/2`，基线 `at.y + row×步进 + ascent`；`plate` 按整块尺寸（最大行宽 + padding，总高 = 行数×步进 + padding）画白色圆角衬板 |

颜色转换 `hex_to_color`：只接受内核 `0xRRGGBB`，再乘命令级 `opacity`，产出 `cpui::Color`（半透明一律走命令级 opacity，不再解析高字节 alpha）。

### 3. 接入 CPUI 应用循环

- **声明区域**：`App::ui` 里调用 `canvas::show_graph(ui, tag, w, h, revision)`，
  内部是 `ui.custom(...)`（35–43 行）。`revision` 建议绑定
  `LayoutDriver::positions_version`，内容未变的帧复用 CPUI 的 retained layer。
- **绘制**：`App::paint` 里匹配 tag 后调用
  `paint_graph(frame, clip, plans, images, tokens)`，`images` 是应用持有的
  `ImageCache`。CPUI 的 `pixels_scaled` 直接消费缓存里的非预乘 RGBA 行，因此本宿主
  不需要额外的原生位图缓存。
- **数据变更**：`update_graph(store, f)` 跑闭包并 drain 内核事件，返回
  `(R, Vec<GraphChangeEvent>)`，非空即重绘；`for_each_accepted` 提供过滤订阅形态。
- **布局推进**：`LayoutDriver::run` 按帧预算同步跑布局引擎（小规模图
  `SYNC_LAYOUT_NODE_LIMIT` 内直接同步完成），保持 `Positions` 与 store 同步；
  节点坐标每帧由 `paint_nodes*` 结合 camera 解析为屏幕像素后才进入上述链路。

## 本宿主的有意简化

- **渐变降级**：`fill_to_color` 把 `PaintFill::Gradient` 取 `start`
  端画成纯色，cpui 宿主未实现渐变填充（gpui/egui 宿主按各自能力处理）。
- **图片仅方形**：非方形节点不发射图片命令，回落纯色填充，与内核的首版取舍一致。
- **描边离散化**：`Outline`/`Curve` 一律拆为线段数组交给 `frame.stroke`，圆帽端点，
  不做贝塞尔直绘。

## 关键文件索引

| 文件 | 内容 |
|---|---|
| `crates/host-cpui/src/lib.rs` | 宿主约定、`update_graph`/`for_each_accepted` |
| `crates/host-cpui/src/canvas.rs` | `show_graph`/`paint_graph`/`resolve_plans` 及各命令翻译 |
| `crates/host-cpui/src/driver.rs` | `LayoutDriver`、帧预算、`positions_version` |
| `crates/host-cpui/src/input.rs` | `cpui::Input` → `GraphInput` |
| `crates/host-cpui/src/theme.rs` | `cpui::Theme` → `GraphTokens` |
| `crates/cg-render/src/commands.rs` | `PaintCommand`/`PaintFill`/`ResolvedPlans`/`emit_paint` |
| `crates/cg-render/src/image.rs` | `NodeImage`/`ImageCache`（状态与像素）/`image_key`/`fit_rect` |
| `crates/cg-render/src/view/plans.rs` | `PaintedNode`/`PaintedEdge`/`PaintedArrow` 等 plan 类型 |
| `crates/cg-render/src/view/nodes.rs` | 可见性查询与节点 plan 生成（含 LOD 降级） |
