# compograph 视口交互重绘范围分析与优化设计

状态：部分实施（2026-12-03）。本文基于对节点拖拽与缩放路径的代码走查，覆盖
`cg-interact`、`cg-render`、`host-gpui` 与示例宿主 `compograph_demo` 的现状评估，
以及本轮落地的两项优化。

## 一、现状结论

### 交互路径

- **节点拖拽**：按下时经命中测试（扁平图走空间索引 `spatial`，含容器图走
  `press_hit_compound`）记录抓取偏移；移动时 `driver.move_pinned` 直接写位置表并把
  节点加入 `pinned` 集合，期间不运行力导；释放后 `request_refine` 在后台分块细化，
  每块写回一次，陈旧细化通过 generation 号作废。
- **缩放**：滚轮事件换算为缩放因子后调用 `Camera::zoom_at`，以光标为锚点缩放，
  只改相机，不触图数据与布局。
- 交互语义在 `cg-interact::input_machine` 中以宿主无关状态机表达，
  GPUI 宿主只做事件翻译，语义可跨宿主与 headless 测试复用。

### 重绘路径（帧决策三级瀑布）

`compograph_demo/src/frame_plans.rs` 每帧依次尝试：

1. **全缓存命中** `RetainedCache::is_reusable`：structure/style 版本、绘制选项、
   相机快照全同 → 直接复用缓存计划。
2. **局部刷新** `RetainedCache::refresh_moved`：脏节点集合非空且相机未变时可用，
   只重投影被移动节点及其邻接边/箭头，其余条目原地保留。
3. **全量重建**：重投影全部可见节点与边。

各手势实际路径：节点拖拽走路径 2（O(邻接边数)）；缩放与平移因相机快照变化
必然落到路径 3；结构或样式变更也走路径 3。

### 已识别的性能问题

| 问题 | 影响 | 本轮处理 |
| --- | --- | --- |
| `refresh_moved` 用 `Vec::iter().position` 定位节点槽位与边序号 | 每次拖拽移动为 O(度数 × 缓存条目数)，批量移动时随图规模线性放大 | 已实施：建立 O(1) 定位索引 |
| 示例宿主事件处理中 `positions().clone()` 全量拷贝 | 每次按下/悬停移动各一次 O(V) 分配 | 已实施：改为借用 |
| 相机变化触发全可见集重投影与计划重建 | 缩放/平移是当前最重路径 | 未实施，见第五节 |
| 标签计划每帧重建 | 有意取舍：shaping 维度入键成本高于收益 | 不做 |

## 二、refresh_moved 的 O(1) 定位索引

### 问题

`refresh_moved` 对每个脏节点执行 `self.node_order.iter().position(...)`，
对每条受影响边执行 `self.edge_ordinals.iter().position(...)`，两者均为 O(n)。
拖拽单节点时 n 为缓存条目数，虽然常数小，但邻接边多（如星形中心）或未来支持
批量移动时会放大为 O(n²) 量级的纯查找开销。

### 设计

在 `RetainedCache` 内维护两份辅助索引，与 `node_order` / `edge_ordinals`
同步更新：

- `node_slots: HashMap<NodeIndex, usize>`：节点 → 在 `nodes` 中的槽位。
- `edge_slots: HashMap<usize, usize>`：边对序号（pair ordinal）→ 在 `edges` 中的槽位。

更新规则与既有插入/删除逻辑一一对应：

- `store` 重建索引；`set_enabled`、结构失效时与主表一起清空。
- `refresh_moved` 中槽位查找、插入（`node_order.push` 后登记）、
  删除（移除后撤销登记）均改走索引。
- 索引为 `pub(crate)` 实现细节，不进入公共 API；既有测试
  （`partial_refresh_matches_a_full_rebuild` 等）保持不变，作为等价性回归。

`is_reusable` / `is_fresh` / 版本语义不变：索引只是加速定位，不构成新的缓存键维度。

## 三、示例宿主事件路径去拷贝

### 问题

`compograph_demo/src/view_canvas.rs` 的 `on_mouse_down` 与非拖拽分支的
`on_mouse_move` 中各有 `this.layout.read(cx).positions().clone()`，即每次指针事件
克隆整张位置表。布局驱动本身已通过 `positions()` 返回共享引用，克隆不必要。

### 设计

事件处理器内改用 `let positions = this.layout.read(cx).positions();` 借用。
需要同时读取版本号时，先取引用再取版本号（两者都只读，无借用冲突；
命中测试函数本就以 `&Positions` 为参）。拖拽分支经
`layout.update(cx, |driver, cx| driver.move_pinned(...))` 已是可变借用路径，不受影响。

## 四、验证

- `cargo test -p compograph-render`：保留缓存等价性测试
  （局部刷新与全量重建逐条目一致、相机不变时几何保持新鲜）。
- `cargo test -p compograph-host-gpui` 与示例宿主事件流测试。
- `cargo clippy -- --deny warnings` 于 compograph 工作区。

## 五、后续工作：相机变化的重投影降级（未实施）

缩放/平移目前必然全量重建。候选方向（按收益/风险排序，本轮不落地）：

1. **世界坐标与屏幕投影拆分缓存**：`PaintedNode`/`PaintedEdge` 保存世界坐标，
   相机变化时仅做批量仿射重投影，避免重跑样式解析与形状决策；
   需要 `RetainedCache` 新增"世界几何"维度并区分平移（可整体 offset 复用）与缩放。
2. **平移快速路径**：平移只改 `center`，屏幕几何为相机快照加固定偏移，
   可对缓存条目原地偏移，零重投影。
3. **LOD 与剔除联动**：缩放跨度大时按 `DetailLevel` 分档重建，仅低档重建全量、
   高档复用，降低单帧峰值。

风险：`refresh_moved` 现以"相机快照不变"为前置条件，拆分维度后该前置条件与
`is_reusable` 的键语义需要同步重设计，涉及 `CacheVersions` 三维键的扩展，
宜单独一轮设计并配套等价性测试，故本轮不动。
