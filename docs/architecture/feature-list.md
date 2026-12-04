# compograph 功能清单（Feature List）

> 版本：v1.0 · 日期：2026-10-01
> 来源标注约定：
> - `[petgraph]` 直接复用 petgraph 现成 API（不重写）
> - `[cy→移植]` 数学/几何从 cytoscape.js 直译为 Rust（源码位置见 [借鉴设计说明](./borrowing-design.md)）
> - `[cy→模式]` 借鉴 cytoscape.js 的设计模式/契约，实现自写
> - `[自研]` 无现成参照或仅参照思路，纯自研
> - `[gpui]` 直接使用 gpui（gpui-pre 快照）平台能力
>
> 阶段：P0 骨架闭环 → P1 可交互 → P2 接近 cytoscape 可用度 → P3 大规模。
> **进度口径（2026-10-01 代码核查）**：P0/P1/P2 项已全部落地，P3 按决策口径落地（欧拉路/最小割 + 层次/马尔可夫/k 均值/亲和传播/距离度量已落地，复合节点渲染交互已接通、布局引擎内约束仍为后处理表达，布局切换动画已接通，拐点主链与数据映射链已接通，背景图为登记加回退最小闭环），表格"阶段"列保留原计划口径，已落地项在"状态"列标注。实测见 [功能实测分析报告](../plan/feature-analysis-report.md)。
> 事实基线：petgraph（版本以 `Cargo.lock` 为准）、gpui（`gpui-pre` 精确 pin，以 `Cargo.lock` 为准）、cytoscape.js（`ref/cytoscape-js`，版本见其 `package.json`），文档不维持提交号。
> 跟进（2026-10-04 代码核查）：差距后续方案项已全部落地，见 §8；通用选项默认保持既有行为。

---

## 1. L1 数据/算法层（cg-graph）

| # | 功能 | 来源 | 阶段 | 说明 |
|---|---|---|---|---|
| 1.1 | 可编辑图容器（增删节点/边） | `[petgraph]` | P0 | `StableGraph`（`graph_impl/stable_graph/mod.rs:67`），删除后索引稳定 |
| 1.2 | 节点/边业务数据（label、weight、样式字段） | `[自研]` | P0 | `NodeData`/`EdgeData` 权重类型 |
| 1.3 | 共享状态容器 + 变更事件 | `[gpui]` | P0 | `Entity<GraphStore>`（`entity_map.rs:435`）+ `EventEmitter` + `subscribe`（`app.rs:1353`） |
| 1.4 | 坐标外挂 `PositionStore` | `[自研]` | P0 | petgraph 不存坐标；`Positions = HashMap<NodeIndex,(f32,f32)>` + `fixed` 集 |
| 1.5 | 只读图视图 trait（解耦 L2/L3） | `[petgraph]` | P1 | 基于 `visit` trait 簇（`IntoNeighbors:107`、`IntoNodeIdentifiers:183`、`IntoEdges:147`） |
| 1.6 | 图 I/O（JSON/GraphML 导入导出） | `[自研]` | P2 | ✅ 已落地：JSON 导入导出 + 校验（`io.rs`）；GraphML 未做 |
| 1.7 | DOT 导出/导入 | `[自研]` | P2 | ✅ 已落地：`export_dot`（petgraph `Dot`）+ 自写轻量 `import_dot`（`io.rs`）；后续补齐属性子集推断（数值/布尔/文本）、分类键切分、按文档子集写出器与导入往返一致，外部风格文件（strict 头、注释、无向边、链式边、默认属性块）为回归用例（`io/dot.rs`） |

### 1A. 算法库复用清单（petgraph 版本以 `Cargo.lock` 为准）

| 类别 | 算法/API | 位置 | UI 桥接阶段 |
|---|---|---|---|
| 单源最短路 | `dijkstra`（`dijkstra.rs:92`）、`astar`（`astar.rs:81`）、`bellman_ford`、SPFA、双向 Dijkstra | `algo/` | P2 |
| 全源最短路 | `floyd_warshall`、`johnson`/`parallel_johnson`（rayon） | `algo/` | P2/P3 |
| K 短路 | `k_shortest_path`（Yen） | `algo/` | P3 |
| MST | `min_spanning_tree`（`min_spanning_tree.rs:86`）、`min_spanning_tree_prim`（`:255`） | `algo/` | P2 |
| 最大流 | `ford_fulkerson`（`maximum_flow/ford_fulkerson.rs:164`）、`dinics` | `algo/maximum_flow/` | P3 |
| 匹配 | `maximum_matching`、`greedy_matching`（`matching.rs`） | `algo/` | P3 |
| SCC/连通 | `tarjan_scc`（`scc/tarjan_scc.rs:269`）、`kosaraju_scc`、`condensation`、`connected_components` | `algo/` | P2 |
| 连通性细节 | `articulation_points`（割点）、`bridges`（桥）、二分图判定、`has_path_connecting` | `algo/` | P3 |
| 结构分析 | 拓扑排序 `toposort`、环检测、`dominators`（`dominators.rs:73`）、`tred` 传递归约 | `algo/` | P2/P3 |
| 组合优化 | `steiner_tree`、`dsatur_coloring`（`coloring.rs:57`）、`maximal_cliques`（`maximal_cliques.rs:119`）、`greedy_feedback_arc_set` | `algo/` | P3 |
| 同构 | `is_isomorphic` / `is_isomorphic_matching` / 子图同构 | `algo/isomorphism.rs` | P3 |
| 中心性 | `page_rank`（`page_rank.rs:64`） | `algo/` | P2 |
| 遍历 | `Bfs`/`Dfs`/`DfsPostOrder`/`Topo`、`depth_first_search` | `visit/` | P1（布局内部即用） |

> petgraph 缺失、cytoscape 独有的部分“网络科学”算法中，层次聚类、马尔可夫聚类、k 均值、亲和传播、距离度量、Euler 路径、确定性全局最小割已单点落地（见 §6）。度/接近/介数中心性已按 P1 方案自研落地，不在远期表。
>
> **已桥接算法（`cg-graph/src/algo.rs`）**：`shortest_paths`/`shortest_path_cost`（Dijkstra）、`bidirectional_path_cost`（双向 Dijkstra）、`shortest_path`（A*）、`heuristic_shortest_path`（带位置启发式 A*）、`spfa_paths`、`johnson_paths`、`kth_shortest_costs`、`strongly_connected_components`（Tarjan）、`kosaraju_components` + `condensation_groups`、`undirected_connected_components` + `has_directed_path` + `is_cyclic_*` + `is_bipartite_graph`、`minimum_spanning_forest`（Kruskal）、`minimum_spanning_tree_single`（Prim）、`topological_order` + `topo_order`、`post_order`、`immediate_dominators`、`rank_nodes`（PageRank）、`weighted_degree_centrality`（加权度中心性）、`transitive_reduction`，另有 `all_pairs_shortest_paths`（自研 Floyd-Warshall）、`bellman_ford_paths` + `negative_cycle_path`、`articulation_points` + `bridges` + `biconnected_components`（自研无向语义，双连通分组与割点桥互相印证）、`breadth_first_order` + `depth_first_order`、组合优化 `maximum_flow_value` + `greedy/maximum_matching_pairs` + `dsatur_groups` + `maximal_clique_groups` + `feedback_arc_edges` + `simple_paths_limited`（`algo/combinatorial.rs`）。中心性三件套在 `centrality.rs`（度/接近/介数，无权版本）。聚类在 `hierarchical.rs`（最小/最大/均值连接） + `markov.rs` + `kmeans.rs`（k 均值/k-medoids/模糊 C 均值） + `affinity.rs` + `distances.rs`。

---

## 2. L2 布局层（cg-layout）

| # | 功能 | 来源 | 阶段 | 说明 |
|---|---|---|---|---|
| 2.1 | `LayoutEngine` trait + 布局注册表 | `[cy→模式]` | P0 | ✅ 已落地（`engine.rs`/`registry.rs`），注册 9 种 |
| 2.2 | 布局桥接契约（产坐标→写回→触发重绘） | `[cy→模式]` | P0 | ✅ 已落地（`driver.rs` + `reaction.rs`） |
| 2.3 | Preset 布局（使用给定坐标） | `[cy→移植]` | P0 | ✅ 已落地（`preset.rs`） |
| 2.4 | Random 布局 | `[cy→移植]` | P0 | ✅ 已落地（`random.rs`） |
| 2.5 | Force-directed（CoSE/FR 物理：斥力/引力/温度退火） | `[cy→移植]` | P1 | ✅ 已落地（`force.rs`） |
| 2.6 | Grid 布局 | `[cy→移植]` | P1 | ✅ 已落地（`grid.rs`） |
| 2.7 | Circle 布局 | `[cy→移植]` | P1 | ✅ 已落地（`circle.rs`） |
| 2.8 | Breadth-first 布局 | `[cy→移植]` | P1 | ✅ 已落地（`breadthfirst.rs`） |
| 2.9 | Concentric 布局 | `[cy→移植]` | P2 | ✅ 已落地（`concentric.rs`） |
| 2.10 | Radial（按分值定半径，默认度数，可外灌 PageRank 等分值表） | `[自研]` | P2 | ✅ 已落地（`radial.rs`，孤立节点放最外环） |
| 2.11 | Hierarchical（DAG 分层） | `[petgraph` 辅助`+自研]` | P2 | ✅ 已落地（`hierarchical.rs`） |
| 2.12 | 增量布局（固定未变节点、局部更新） | `[自研]` | P1 | ✅ 已落地（`driver.rs` 的 `pin`/`move_pinned`/`request_refine`） |
| 2.13 | 后台线程布局 + 分批回写（动画式收敛） | `[gpui]` | P1 | ✅ 已落地（`LayoutProgress` + `SYNC_LAYOUT_NODE_LIMIT`） |

---

## 3. L3 渲染层（cg-render）

| # | 功能 | 来源 | 阶段 | 说明 |
|---|---|---|---|---|
| 3.1 | 路线 A：`gpui::canvas` 即时绘制 `GraphView` | `[gpui]` | P0 | `elements/canvas.rs:10`；节点 `paint_quad`（`window.rs:4550`） |
| 3.2 | 边绘制（直线/折线/贝塞尔） | `[cy→移植]+[gpui]` | P1 | 几何借 `edge-control-points.mjs`（`findStraightEdgePoints:251`、`findBezierPoints:257`、`findTaxiPoints:309`、`findLoopPoints:162`），落为 `Path`（`scene.rs:840/847/859`） |
| 3.3 | 箭头形状族（三角/燕尾/丁形/圆点/菱形/方形/V 形） | `[cy→移植]+[gpui]` | P1 | ✅ 已落地（`arrows.rs` 的多边形顶点表 + `view.rs` 统一入口；方形前边中心落端点，V 形深凹点区别于燕尾） |
| 3.4 | 节点形状族（方/圆/椭圆/圆角矩形/三角/菱形/五边形/六边形/八边形/五角星） | `[cy→移植]+[gpui]` | P1/P2 | ✅ 已落地（`shapes.rs` 顶点表，绘制、点选、框选、可见查询共用，默认方形，最简档回退方形） |
| 3.5 | 自环边 | `[cy→移植]` | P2 | ✅ 已落地（`curves.rs` 的 `self_loop_*`） |
| 3.6 | Haystack 边聚合（大图简化边） | `[cy→移植]` | P3 | ✅ 已落地（`aggregation.rs` + `view.rs` 的 `bundle_slot`） |
| 3.7 | 相机 `Camera{offset,zoom}`（平移/缩放） | `[cy→模式]+[gpui]` | P1 | ✅ 已落地（`camera.rs`，含光标锚点缩放） |
| 3.8 | 空间索引（四叉树/均匀网格）+ 点选命中 | `[cy→移植]` | P1 | ✅ 已落地（`spatial.rs` 均匀网格 + `picking.rs`） |
| 3.9 | 框选命中 | `[cy→移植]` | P2 | ✅ 已落地（`picking.rs` 的 `polygon_intersects_rect`/`polyline_intersects_rect` + `shapes.rs` 的 `shape_hits_rect`，与点选同口径） |
| 3.10 | 节点/边标签 | `[自研]`（gpui 文本系统） | P1/P2 | ✅ 已落地：节点标签（`text.rs` + `graph_view` 内文本整形）与边标签（沿边中点锚定，文本取边权重，`Minimal` 隐藏）；多行换行与中文硬换行已落地；边标签带端切向旋转角（可读性折返，画布暂水平绘制，包围盒与框选已生效）；标签样式收为对齐/背景形状/背景色/圆角/边距五要素（`LabelStyle`，随样式解析与旁路覆盖），包围盒口径与绘制共用 envelope，框选取标签与图形并集 |
| 3.11 | 样式属性层（颜色/描边/宽度/透明度/渐变…） | `[cy→模式]` | P2 | ✅ 已落地（`style.rs`，常用子集 + mapper/谓词；描边与透明度已接入绘制与软件光栅化；节点线性渐变已落地：起点色终点色角度三要素，纯色为退化形态，最简档回退起点色，画布映射线性渐变原语，光栅同口径插值；数据映射补颜色族：节点属性到填充、边属性到线色，线性插值、空数据跳过、越界钳制、退化区间取起点；边曲线收归边样式属性：默认自动档保留既有行为，另有直行/贝塞尔/出租车/正交强制档，自环忽略；查询规则通道：`SelectorSheet` 类型化规则在前、解析查询规则在后同序求值，后赢，可与过滤串复用同一查询）；节点背景图已接通像素通路：应用层把本地 PNG/JPEG 解码进 `ImageCache`，`PaintCommand::Image` 只引用稳定键与 `fit_rect` 矩形，三宿主与光栅按各自原语绘制，仅方形节点且缓存就绪时发射，缺失/失败/非方形回落纯色 |
| 3.12 | 选中/高亮覆盖（bypass 式 override） | `[cy→模式]` | P2 | ✅ 已落地（`style.rs` 的 `BypassStore`） |
| 3.13 | 绘制顺序编排（先边后节点、标签最上、z-order） | `[cy→模式]` | P1 | ✅ 已落地（`graph_view`：边→箭头→节点→标签→框选） |
| 3.14 | 路线 B：自定义 `Element` + 保留场景（增量 flush） | `[gpui]` | P3 | ✅ 已落地（`retained.rs` 的 `RetainedCache`，三维版本 + 选项与相机快照组成完整复用键） |
| 3.15 | LOD（缩放阈值后降级为点/线） | `[自研]` | P3 | ✅ 已落地（`lod.rs` 三级 + 滞回） |
| 3.16 | 图片导出（PNG） | `[自研]`（思路参考 cytoscape `export-image.mjs`） | P3 | ✅ 已落地：软件光栅化 + 自研 PNG 编码（`export.rs` 的 `encode_png`，无图片依赖）；视口/全图两档，节点渐变随计划缩放携带；标签按完整档同 pass 重放进光栅（含背景板，ASCII 点阵字形按字号缩放，非覆盖字符以后备块占位），有无标签像素可区分 |
| 3.17 | 路线 C：wgpu 实例化（十万级） | `[gpui_wgpu]` | 按需 | ❌ 未实现（评估项） |

---

## 4. L3 交互层（cg-interact）

| # | 功能 | 来源 | 阶段 | 说明 |
|---|---|---|---|---|
| 4.1 | 画布平移（空白处拖拽） | `[自研]+[gpui]` | P1 | ✅ 已落地（`input.rs` 的 `PanState`） |
| 4.2 | 滚轮/捏合缩放（光标锚点） | `[自研]` | P1 | ✅ 已落地（`handlers.rs` 的 `wheel_zoom_factor`） |
| 4.3 | 节点拖拽（fixed + 局部重布局） | `[自研]` | P1 | ✅ 已落地（`DragState` + `drag_position`） |
| 4.4 | 点选 / 多选 | `[cy→移植]` | P1 | ✅ 已落地（`SelectionState`） |
| 4.5 | 框选 | `[cy→移植]` | P2 | ✅ 已落地（`BoxSelectState` + `nodes_in_rect`/`edges_in_rect`，节点框选按形状判定；可见查询两遍制，最简档用方形集） |
| 4.6 | 高亮/悬停效果 | `[cy→模式]` | P2 | ✅ 已落地（`hover_node_shaped` + `BypassStore`） |
| 4.7 | 悬停 tooltip（popover） | `[gpui]` | P2 | ✅ 已落地（`main.rs` 的 `hover_label`） |
| 4.8 | 指针事件 → 相机逆变换 → 命中查询 事件桥 | `[自研]` | P1 | ✅ 已落地（`main.rs` 指针事件接线） |

---

## 5. 应用壳（compograph 主应用）

| # | 功能 | 来源 | 阶段 | 说明 |
|---|---|---|---|---|
| 5.1 | 窗口/画布容器 `GraphView` | `[gpui]` | P0 | ✅ 已落地（`main.rs` 的 `GraphWindow`） |
| 5.2 | 布局切换 UI（下拉/命令面板） | `[自研]` | P1 | ✅ 已落地（`switch_layout` + 顶栏菜单） |
| 5.3 | 算法执行面板（选算法→后台跑→结果高亮/面板展示） | `[自研]` | P2 | ✅ 已落地（42 类算法 + `algo_panel.rs` + 代次守卫，全部算法桥与 P3 自研算法均可跑可看：最短路变体、连通判定、遍历、聚类、中心性、组合优化均已接线） |
| 5.4 | 图导入/导出入口（文件对话框） | `[自研]` | P2 | ✅ 已落地：JSON 进出、DOT 进出、图片导出（PNG） |
| 5.5 | 状态栏（节点/边计数、缩放比、布局耗时） | `[自研]` | P2 | ✅ 已落地（含 LOD/帧耗时/索引耗时） |

---

## 6. 远期自研项（cytoscape 独有算法，v1 不做）

> 中心性三件套（度/接近/介数）已按 P1 方案自研落地（无权版本，见 `centrality.rs`），不在本表；其余决策见 [P3 设计决策](../plan/compograph-p3-plan.md)。

| 功能 | 说明 |
|---|---|
| 聚类套件（MCL、k-means/k-medoids、层次聚类、亲和传播） | petgraph 无任何聚类，远期按需单点启动（P3-1）；已落地层次单连接阈值、马尔可夫确定性归属、确定性 k 均值、亲和传播、距离度量（`cg-graph/src/hierarchical.rs` + `markov.rs` + `kmeans.rs` + `affinity.rs` + `distances.rs`），见分阶段方案 |
| Euler 路径（Hierholzer）、最小割 | ✅ 已落地：`cg-graph/src/euler.rs`（有向与无向双语义）+ `cg-graph/src/min_cut.rs`（Stoer-Wagner 确定性全局最小割），petgraph 0.8.3 无对应故自研（P3-2） |
| 复合节点 | ✅ 存储与渲染交互已接通（父子层级、折叠代理、容器绘制裁剪命中、双击折叠）；布局层为后处理表达（分组分离与容器对齐），引擎内力约束未单独立项（P3-3） |
| 扩展机制 | 需求出现时再设计，不预做框架（P3-4） |
| 布局动画链（含 Radial 插值） | ✅ 已落地通用插值（线性与三次、代次守卫、取消语义），布局切换走动画切换并逐帧步进（P3-5） |
| 实例化后端（十万级） | 先评估后决定，结论为否则不启动（P3-6） |
| 完整样式 schema（cytoscape ~208 属性） | v1 仅做常用子集（3.11，描边与透明度已接线、不新增字段），扩展见 P2 方案 |

---

## 7. 阶段汇总

> 实测进度（2026-10-01）：P0/P1/P2 项已全部落地；P3 中欧拉路、最小割、层次/马尔可夫/k 均值/亲和传播/距离度量聚类与 PNG 导出已落地，复合节点存储渲染交互与布局切换动画已接通；未实现项仅剩路线 C、扩展机制（均按 P3 决策未启动）。下表保留原计划口径，"已落地"以各表状态列为准。

| 阶段 | 目标 | 覆盖功能项 |
|---|---|---|
| **P0** | "petgraph 图 → gpui 画布"闭环 | 1.1–1.4、2.1–2.4、3.1、5.1 |
| **P1** | 可交互探索小图 | 1.5、2.5–2.8、2.12–2.13、3.2–3.4、3.7–3.8、3.10、3.13、4.1–4.4、4.8、5.2 |
| **P2** | 接近 cytoscape 可用度 | 1.6–1.7、2.9–2.11、3.5、3.9、3.11–3.12、4.5–4.7、5.3–5.5、算法桥接（最短路/SCC/PageRank/MST） |
| **P3** | 大规模 | 3.6、3.14–3.16、远期算法按需；路线 C 视规模评估（3.17） |

### 7.1 实测缺口汇总（对照 [分析报告](../plan/feature-analysis-report.md)，P1 状态见 [P1 方案](../plan/compograph-p1-plan.md)，远期归属见 [P2 方案](../plan/compograph-p2-plan.md)，远期决策见 [P3 方案](../plan/compograph-p3-plan.md)）

- **P1 五项**：算法桥、中心性三件套、Radial 布局、节点形状族、箭头形状族均已落地，见上表；面板已接全部算法桥（P2-2）。
- **P2 六项**：边标签（P2-1，权重文本沿边中点）、多行标签与中文换行（P2-3）、出租车与分段曲线（P2-4，`taxi_polyline`/`segmented_polyline`/`manhattan_route`，绘制与框选共用采样；版本一为几何能力，产品默认直边、不暴露开关）、样式描边与透明度接线（P2-5，取描边与透明度子集、不新增字段）、PNG 导出（P2-6，自研编码、无图片依赖，仅覆盖节点与边几何）均已落地。
- **3.17 路线 C**：未实现（P3-6，需先拍板规模）。
- **§6 远期算法与机制**：Euler 与最小割已落地（P3-2）；聚类套件中层次/马尔可夫/k 均值/亲和传播/距离度量已落地（P3-1）；复合节点存储渲染交互与布局切换动画已接通，布局引擎内力约束以后处理表达；扩展机制未做（P3-4，聚类分析见 `docs/analysis/clustering-analysis.md`）。

---

## 8. 差距后续（cytoscape-gap-followup，2026-10-04 落地）

> 方案见 [差距分析本体后续方案](../plan/cytoscape-gap-followup.md) 与[细化设计](../plan/cytoscape-gap-followup-detail.md)。只收本体统一口径语义，调用方接线不在此列；通用选项默认保持既有行为。

| 方案节 | 内容 | 状态 |
|---|---|---|
| §1 存储与事件 | 批量合并通知（嵌套计数、一次广播、全过滤器接受）、边重连（端点变更事件、不发增删）、标签/权重修改接口与数据事件、级联删除边优先（清属性分类残留）、批量粒度快照撤销栈（容量封顶，坐标不进栈） | ✅ 已落地（`cg-graph` 的 `batch.rs`/`store.rs`/`events.rs`/`binding.rs`，表驱动见 `tests/event_sequences.rs`） |
| §1 双连通 | 无向双连通分量分组（边栈 Tarjan，自环忽略、平行边互保，割点跨组、孤立单点，排序确定） | ✅ 已落地（`algo/connectivity.rs`，与割点桥互相印证） |
| §2 查询 | 类型化选择器封顶子集（类型/标识/类/属性比较六算子/状态伪类/逗号并集，`ParseError` 带偏移，`SelectorCache` 复用；边 `weight` 桥接类型化载荷，缺失永不匹配）、节点集边集运算与闭包（并交差补、邻域/后继/前驱闭包、无向分支）、样式表查询通道（`SelectorSheet`，同一查询串过滤与匹配一致，见 `cg-render/tests/selector_sheet.rs`） | ✅ 已落地（`cg-graph` 的 `selector.rs`/`collection.rs`，`cg-render` 的 `selector.rs`） |
| §3 样式 | 见 3.10/3.11（标签五要素、颜色映射族、边曲线属性、查询通道）；规则后赢、旁路最高语义不变 | ✅ 已落地 |
| §4 布局 | 通用选项（排序四档、适应视图标志、间距系数；力导向间距走物理参数，不消费间距系数）、生命周期三段事件（开始/停止/完成）加显式停止（取消后台与动画、过期帧不提交） | ✅ 已落地（`engine.rs` 的 `CommonOptions`/`SortKey`、`lifecycle.rs`、`driver.rs`，见 `tests/lifecycle.rs`） |
| §5 导入导出 | 合成导入（先校验、标识归并原地更新或整体替换、全程批量一次广播）、DOT 子集见 1.7、标签进导出图见 3.16 | ✅ 已落地（`cg-graph` 的 `sync.rs`/`io/dot.rs`，`cg-render` 的 `glyph.rs`/`raster.rs`/`export.rs`） |
