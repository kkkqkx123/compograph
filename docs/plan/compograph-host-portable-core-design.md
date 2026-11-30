# compograph 通用内核 + 宿主适配层架构设计（Host-Portable Core Design）

> 版本：v1.0（设计定稿）
> 日期：2026-11-30
> 状态：M1–M4 已实施（内核五 crate 已去 gpui 依赖，`host-gpui` 承载反应式布线与 paint 翻译，
> `GraphTokens` 已收敛并带 `light()`/`dark()`，纯净性校验见 `scripts/check-kernel-purity.sh`）。
> 剩余：M5 host-cpui 最小闭环（依赖 CPUI 集成路径 C2）。
> 关联文档：`docs/architecture/architecture-design.md`（现行分层）、`docs/plan/compograph-gpui-pre-migration.md`（gpui-pre 迁移）

---

## 0. 一句话定位

把 compograph 拆分为**框架无关内核**（图模型、布局、交互策略、绘制计划——零 UI 框架依赖）与**宿主适配层**（gpui 适配器、cpui 适配器），使同一套图可视化内核可同时嵌入 gpui-kit 应用与 [CPUI](https://cpui.io) 应用。

---

## 1. 背景与新目标宿主

### 1.1 现有架构回顾

现行四层结构（L1 cg-graph → L2 cg-layout → L3 cg-render/interact → 应用壳）已经做到：布局引擎是开放 trait、样式规则数据驱动、plans 头less 构建。**但它默认宿主是 gpui**：内核层通过 `Entity<T>` + `EventEmitter` + `Context::emit/notify` 建立反应式链路，渲染末端直接调用 `Window::paint_path/paint_quad`。

### 1.2 新目标宿主：CPUI

CPUI（`E:\project\cpui`）是与 gpui 定位完全不同的 Rust UI 框架，集成前必须先吃透其事实基线：

| 维度 | gpui（现宿主） | CPUI（目标宿主） |
|---|---|---|
| 渲染 | GPU（wgpu 场景批处理） | **纯 CPU 光栅化**（cpui-render，softbuffer/IOSurface） |
| 模式 | 保留式 Entity + 订阅 + notify | **即时模式**，每帧重建，`App::ui(&mut Ui)` 一次描述 |
| 交互 | 回调/订阅、`EventEmitter` 广播 | **事件是返回值**：`if ui.button(...).clicked()`，无回调、无 Entity |
| 状态 | 框架持有 `Entity<T>` | 应用自持状态，框架只管界面状态 |
| GPU 内容 | 原生 | 官方非目标；计划以**子层嵌入**方式支持 |

（依据：`E:\project\cpui\docs\design.md` 的 frame model 与 non-goals、`README.md` 特性表。）

**关键推论**：

1. compograph 内核的"结构 → 布局 → 绘制计划"链路是纯计算，与两种宿主都兼容；不兼容的只是**反应式布线**（Entity/订阅/notify）与**图元落地**（gpui Scene）。
2. CPUI 纯 CPU 渲染意味着图元必须从"gpui Path/Quad"抽象为**框架无关的绘制指令**，由适配器分别翻译为 gpui `PathBuilder` 调用或 cpui 的绘制调用。中小规模图（千级节点）在 CPU 光栅化下可行，十万级不在本期目标内。
3. CPUI 没有 Entity/订阅，`subscribe_graph`、`LayoutDriver` 这类反应式胶水**不能进内核**，必须留在各宿主适配器内。

---

## 2. 现状依赖审计（gpui 足迹）

2026-11-30 逐 crate 实测：

| crate | gpui 依赖位置 | 性质 |
|---|---|---|
| cg-types | 无 | 纯净 |
| cg-geometry | 无 | 纯净 |
| cg-graph | `store.rs`/`attrs.rs`/`batch.rs` 等变更方法签名携带 `gpui::Context<Self>`，用于 emit + notify | **数据纯净，反应式布线耦合** |
| cg-layout | 仅 `driver.rs`（3 处）、`lifecycle.rs`、`reaction.rs` | 布局算法纯净，订阅驱动耦合 |
| cg-render | `view/canvas.rs` 等绘制落地重依赖 gpui；`plans`/`nodes`/`edges`/`heads`/`culling`/`routing` 均为 headless 纯数据 | **plans 已纯净，paint 耦合** |
| cg-interact | 仅 `handlers.rs` | 策略与状态纯净，事件入口耦合 |

结论：**拆分点不是"重写"，而是把已存在的纯计算部分与 4 个 gpui 触点断开**。四个触点恰好构成 4 条接缝。

---

## 3. 目标架构

```
compograph/
├── crates/
│   ├── cg-types/        # 不动
│   ├── cg-geometry/     # 不动
│   ├── cg-graph/        # 内核化：事件改为纯枚举收集，见 §4.1
│   ├── cg-layout/       # 内核化：driver/lifecycle 移出，见 §4.2
│   ├── cg-render/       # 拆两半：plans（内核）+ paint（gpui 适配），见 §4.3
│   ├── cg-interact/     # 内核化：handlers.rs 移出
│   └── host/
│       ├── compograph-host-gpui/   # gpui 适配器（Entity/订阅/canvas paint）
│       └── compograph-host-cpui/   # cpui 适配器（即时模式驱动/CPU 光栅化）
└── examples/
    └── compograph_demo/            # 改用 host-gpui 适配器，行为不变
```

依赖方向：

```
cg-types ← cg-geometry ←──────┐
cg-graph（纯）  cg-layout（纯）  cg-render/plans（纯）  cg-interact（纯）
        └────────── 内核：零 UI 框架依赖 ──────────-┘
host-gpui  → 内核 + gpui-pre
host-cpui  → 内核 + cpui
应用（gpui-kit 应用 / cpui 应用）→ host-* 之一
```

**硬性规则**：内核五 crate 的 `Cargo.toml` 不出现任何 `gpui*` 或 `cpui` 依赖，用 `cargo machete`/CI 校验；宿主差异只允许存在于 `host/*` 与应用层。

---

## 4. 四条接缝的设计

### 4.1 接缝一：事件汇（Event Sink）——替代 `Context::emit`

现状：`GraphStore` 的每个变更方法拿 `&mut gpui::Context<Self>` 做广播。

改造（2026-11-30 修订）：内核中 `GraphStore` 的变更方法不再收任何宿主上下文，事件**在 store 内部累积**，由消费方按帧/按 update drain：

```rust
// cg-graph 内核
/// store 内部累积的事件日志；drain 后清空
#[derive(Default)]
pub struct EventLog { events: Vec<GraphChangeEvent> }

impl GraphStore {
    // 内核签名：不再携带任何宿主上下文，事件写入内部日志
    pub fn add_node(&mut self, label: impl Into<String>) -> NodeIndex;
    pub fn batch(&mut self, body: impl FnOnce(&mut Self));
    /// 取走自上次 drain 以来的全部事件并清空日志
    pub fn drain_events(&mut self) -> std::vec::Drain<'_, GraphChangeEvent>;
}
```

- gpui 适配器在每次 `Entity::update` 结束前 `drain_events`，把事件逐个转发为 `cx.emit`；`subscribe_graph`/`ChangeFilter` **原样迁入 host-gpui**，gpui-kit 应用零破坏。
- cpui 适配器直接读 store 的日志：CPUI 应用每帧 `ui(...)` 里 drain 事件、按需调 `layout.layout(...)`、重建 plans。无需订阅机制——即时模式天然"每帧对账"。
- `ChangeFilter::accepts` 是纯函数，保留在内核（可测试性），被两个适配器共用。

> 修订理由：v1.0 原方案把 `&mut dyn EventSink` 穿进每个变更方法签名，所有调用点（内核测试、批量操作、算法桥回写）都要携带并转发 sink。内部日志 + drain 语义等价、调用点零污染，且更贴合 cpui 的"每帧对账"模型。

### 4.2 接缝二：布局驱动（LayoutDriver 移出内核）

`driver.rs`/`lifecycle.rs`/`reaction.rs` 中依赖 gpui `Context`/`App` 的订阅驱动逻辑迁入 host-gpui。内核只保留：

- `LayoutEngine` trait、各布局实现、`LayoutRegistry`（现状已纯净）；
- `LayoutWork`/`work_for(event)` 的**纯函数**形态（`reaction.rs` 中的映射逻辑本身不依赖 gpui，只有执行体依赖）。

后台力导向：gpui 侧继续用 `App::spawn`/background_executor；cpui 侧适配器用 `std::thread` + 共享 `Arc<Mutex<Positions>>`，由 CPUI 应用每帧读取当前收敛快照。内核不改。

> ⚠️ 帧唤醒链路（2026-11-30 补）：CPUI 的帧模型是"空闲即零开销"——仅输入、转场或显式请求时才建帧（`docs/design.md`）。后台线程写回坐标后**适配器必须请求一帧**（cpui 的 request/notify 帧入口，C2 阶段核验其确切 API），否则力导向收敛动画不会出现在屏幕上。gpui 侧由 `cx.notify()` 承担同一角色。

### 4.3 接缝三：绘制指令（Paint Commands）——替代直调 `Window::paint_*`

这是本设计的核心抽象。现状 `view/canvas.rs` 直接消费 plans 并调用 gpui。改造为两级：

```rust
// cg-render 内核：框架无关绘制指令（新增，如 commands.rs）
pub enum PaintCommand {
    Quad    { rect: Rect, fill: Rgba, radius: f32 },
    Outline { path: Vec<Point2>, width: f32, color: Rgba },
    Curve   { start: Point2, ctrl_a: Option<Point2>, ctrl_b: Option<Point2>, end: Point2,
              width: f32, color: Rgba },
    Triangles { fan: Vec<Point2>, color: Rgba },
    /// 锚点定位的单行文本；对齐/换行/Font 由各宿主适配器解析（内核不带 TextAlign）
    Text    { at: Point2, content: SharedString, size: f32, color: Rgba },
}
/// plans → 指令的翻译器：纯内核，headless 可测
pub fn emit_paint(plans: &ResolvedPlans, out: &mut Vec<PaintCommand>);
```

- **host-gpui**：`PaintCommand` → `PathBuilder`/`paint_quad`/`text_system`，即把现有 `canvas.rs` 的 paint 主体搬过来；对外仍提供 `graph_view(...)` gpui Element，gpui-kit 应用 API 不变。
- **host-cpui**：`PaintCommand` → cpui-render 的绘制调用。✅ **OQ-H1 已核验（2026-11-30）**：cpui-render 对外门面 `Frame`（`draw/frame.rs`，经 `lib.rs` re-export）已具备全部指令落点——`Quad`→`Frame::rounded/rect_corners`、`Outline`→`Frame::stroke(&[Stroke],…)`、`Triangles`→`Frame::polygon`、`Text`→`Frame::text_line`。两个已知缺口：
  1. **`Curve` 无原生三次贝塞尔原语**，cpui 适配器需把曲线扁平化为折线段后 `stroke`（千级节点规模下可接受）；
  2. **`Text` 需要适配器供给 `Font`**（FontKind/size），且 cpui 按基线定位、无 align 参数——对齐与换行由宿主适配器解析，内核枚举不带 `TextAlign`（见下）。
- 命令缓冲每帧重建（与两种宿主的帧模型一致）；后续可加环形缓冲复用，不在本期。

### 4.4 接缝四：输入抽象（Input Event）

`cg-interact` 的 `SelectionState`/`DragState`/`BoxSelectState`/`InteractLocks`/`policy.rs` 已纯净。改造：

```rust
// cg-interact 内核：宿主无关输入
pub enum GraphInput {
    PointerMove(Point2), PointerPress { at: Point2, additive: bool },
    PointerRelease, Wheel { delta: f32, at: Point2 }, Dismiss,
}
/// 纯状态机：输入 → (交互状态变更, 需重绘)
pub fn apply_input(state: &mut InteractState, camera: &mut Camera, hit: &HitTester,
                   input: GraphInput) -> InteractionOutcome;
```

- host-gpui：`handlers.rs` 把 gpui pointer/scroll 事件译为 `GraphInput`（现状 `handlers.rs` 即此角色，搬家即可）。
- host-cpui：CPUI 适配器把其即时模式事件译为 `GraphInput`。⚠️ 需核验 CPUI 自定义控件的命中/光标事件 API（其实施优先级低于渲染，属第二阶段）。

---

## 5. CPUI 集成路径

1. **阶段 C1（内核化，与 gpui 侧重构同一批 PR）**：完成 §4.1–4.4，demo 迁到 host-gpui，行为与 API 不变。此阶段结束即可对内核做框架无关 fuzz/基准（`cpui-bench` 同款思路）。
2. **阶段 C2（host-cpui 最小闭环）**：`EventLog` + 同步布局 + `emit_paint` → cpui 绘制。先做静态/交互小图（对标现 demo 的 P0/P1 能力），无后台布局、无撤销。
3. **阶段 C3（完整能力）**：后台力导向线程、LOD、算法面板；核验 CPUI 子层嵌入方案，若其到位则大规模图走子层。

**规模预期管理**：CPUI 纯 CPU 光栅化的合理目标是千级节点；万级以上必须依赖其 GPU 子层或放弃该宿主。此约束写入 host-cpui 的 README，避免用户误设预期。

---

## 6. 实施步骤（迁移序）

| 步骤 | 内容 | 验收 |
|---|---|---|
| M1 | cg-graph 引入 `EventSink`，`GraphStore` 变更方法去 `gpui::Context`；host-gpui 提供 `GpuiSink` + 迁入 `subscribe_graph` | demo 行为不变；内核 crate `cargo tree` 无 gpui |
| M2 | cg-layout driver/lifecycle/reaction 执行体迁 host-gpui；内核保留纯映射 | 同上 |
| M3 | cg-render 新增 `commands.rs`；`canvas.rs` 改为指令翻译；对外 `graph_view` 签名不变 | 视觉回归对比；内核无 gpui |
| M4 | cg-interact `apply_input` 状态机化；handlers.rs 迁 host-gpui | 现有交互测试全绿 |
| M5 | host-cpui 骨架 + 最小闭环（阶段 C2） | cpui 示例可画图、可点选 |
| M6 | 文档同步：architecture-design.md 增补宿主适配章节；本文件标记"已实施" | — |

兼容性承诺：`compograph-graph`/`compograph-layout`/`compograph-render` 的现有公共 API 在 M1–M4 期间仅"搬家不改名"，host-gpui 重组对外 re-export，gpui-kit 应用与 demo 的破坏性变更集中一次、单独列 `## Breaking Changes`。

---

## 7. 其他问题的修改方案（按优先级）

以下为前次分析确认的问题，随本重构**优先解决**，序号即优先顺序：

### P1 渲染末端封闭（最大硬伤）→ 由 §4.3 直接解决

`graph_view` 从封闭画布升级为"plans → `PaintCommand` → 宿主翻译"两级管线后，应用层获得可替换渲染器：默认翻译器之外可实现导出光栅化器、后续路线 C wgpu 渲染器，不必 fork plans 逻辑。**此项依赖 M3 完成**，是全部改进中收益最高的一项。

### P2 主题 token 断裂 → 内核 `GraphTokens` + 宿主映射

- 内核（M3 同批）：把散落的 u32 常量（`DEFAULT_NODE_STROKE`、`SCC_GROUP_FILLS`、canvas 内的 `COMPOUND_FILL`/`RUBBER_BAND_FILL` 等）收敛为 `GraphTokens { node_stroke, node_fill, edge, highlight, selected, hovered, container_fill, container_border, rubber_band, .. }`，提供 `light()`/`dark()`；rules 引擎与 `emit_paint` 全部改读 token，常量保留为 token 的默认值不再被直接引用。
- host-gpui：提供 `GraphTokens::from_kit(theme: &Theme)`（放适配器，内核不依赖 gpui-kit），使图视图随 gpui-kit 亮暗主题联动。
- host-cpui：CPUI 的 theme 即"命名颜色集合"（其 theming.md），提供 `GraphTokens::from_cpui(...)` 对应映射。

### P3 公共 API 风格对齐 gpui-kit 约定

跨 crate 公共结构（`NodeStyle`/`EdgeStyle`/`NodeStylePatch`/`NodeRule`/`NodeNumberMap`/`CommonOptions` 等）全部 `pub` 字段。执行 AGENTS.md 第 7/8 条：

- 值语义、字段即定义的类型（`Point2` 已有豁免先例）保持现状；
- 其余跨 crate 类型改为 **builder 或 `#[non_exhaustive]` + `Default`**。策略：新增类型（`PaintCommand`、`GraphInput`、`GraphTokens`、`InteractState`）一律新规；存量类型随 M1–M4 触碰到的批次顺带改造，不单独开破坏性 PR；`NodeStylePatch` 这类"部分覆盖"类型因其 `Option` 字段本质接近 builder，保留 `pub` 字段并在文档注明豁免理由，写入 `docs/architecture/architecture-design.md`。

### P4 交互策略可调 → `InteractPolicy`（低优先级，随 M4）

`wheel_zoom_factor` 的 1.15 底数、TAP_THRESHOLD 等归并为 `InteractPolicy { zoom_base: f32, tap_threshold: f32, .. }`，默认值即现状；`apply_input` 挂 policy 参数。仅供宿主适配器调参，不做成 trait（避免过度设计）。

### P5 嵌入约束文档化（随 M1 顺手完成）

在 `docs/architecture/architecture-design.md` 增补"宿主适配约束"一节：内核 crate 禁止依赖任何 UI 框架；gpui-kit 集成（`gpui_kit::init` 注册、主题映射、Dock 面板挂载）只允许出现在 host-gpui 与应用层。当前 demo 已符合事实，把事实升格为规范并加 CI 校验（`cargo tree -e normal -p <内核crate> | grep -i 'gpui\|cpui'` 为空即通过）。

---

## 8. 风险与开放点

| 编号 | 开放点 | 影响 | 处置 |
|---|---|---|---|
| OQ-H1 | cpui 自定义绘制 API 未核验 | host-cpui C2 阶段 | | ✅ 已核验（2026-11-30）：`Frame` API 足够（§4.3）；`Curve` 需折线扁平化、`Text` 需适配器供 Font |
| OQ-H2 | cpui 文本/字形能力（中文、换行） | 标签渲染 | 直接复用宿主文本系统；若能力不足，C2 先降级为无标签 |
| OQ-H3 | `TextAlign`/颜色类型等是否漏进内核枚举 | 内核纯净性 | `PaintCommand` 自带 `Rgba` 等微类型（放 cg-types）；`Text` 只带锚点/字号/颜色，对齐与 Font 由宿主适配器解析，禁止直接 re-export gpui 类型 |
| OQ-H4 | 力导向在 cpui 无 background_executor | 后台布局 | `std::thread` + 共享快照，见 §4.2 |
| OQ-H5 | 双宿主后 `publish = true` 的版本节奏 | 发布 | 沿用 CONTRIBUTING 版本序，host-* 与内核同版本发布 |
