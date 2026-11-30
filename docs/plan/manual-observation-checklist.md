# 示例人工观测覆盖改进计划

> 版本：v1.0 · 日期：2026-11-30
> 来源：对 `examples/compograph_demo` 的设计评审结论。
> 结论先行：自动化验证（单测、`TestAppContext` 集成测试、`--smoke-frames`）已覆盖逻辑与管线稳定性，但视觉正确性、交互手感、相机极端行为、平台差异、布局收敛质量五类只能人工观测的项目没有固化清单；本计划补一份人工观测清单，并把 smoke 帧计数从 `Render::render` 内联逻辑解耦为独立方法，保持渲染路径职责单一。

## 现状

`compograph_demo` 已有三层自动化验证：

* 纯逻辑单测：`is_dismiss_key`、`endpoint_slot`；
* `TestAppContext` 集成测试：过期算法写回被代数守卫丢弃、选择与算法高亮共享 bypass、JSON 导入后位置在布局驱动反应后保留；
* `--smoke-frames N`：渲染 N 帧后输出帧耗时并退出，可脚本化验证渲染管线不 panic 与性能基线。

架构文档 OQ-8 已确定 headless 测试策略，`docs/plan` 之前没有人工观测条目。

## 观测缺口清单

以下各项无法用断言覆盖，人工检查时逐条确认：

### 视觉正确性

* 节点、边、箭头、标签在默认缩放下绘制完整、无错位；
* LOD 三档（Detailed / Compact / Minimal）切换时细节裁剪符合预期，无闪烁或残影；
* 标签在密集图上的遮挡与截断可接受；
* hover tooltip 的锚点偏移（+12, +12）不遮挡命中节点。

### 交互手感

* 节点拖拽跟手，松手后无跳变；
* hit radius（`(24.0 / zoom).max(4.0)`）在极小与极大缩放下命中体验合理；
* 框选橡皮筋出现、跟随、消失的视觉反馈连贯；
* 双击进入/退出容器的行为链与选择状态一致；
* Escape 清除选择，Enter 与其他键不误触发。

### 相机与坐标

* viewport↔world 变换在极端缩放（连续滚轮缩到上下限）与长距离平移后仍稳定，无漂移、无抖动；
* fit-on-settle 布局切换后的自动取景不裁掉节点。

### 平台差异

* 文件/图片对话框在 Windows / macOS / Linux 均能弹出并回传路径；平台不提供 picker 时 scratch 回退路径生效；
* 窗口焦点行为：启动后画布可接收键盘事件，无需点击。

### 布局收敛质量

* 力导向等布局在演示图（12 节点）上收敛后无过度重叠、无明显交叉聚集；
* 布局动画（24 帧缓动）过程中帧率平滑。

## 代码修改

1. smoke 帧计数逻辑（`SmokeRun`、`SMOKE`、`SMOKE_FRAMES_DONE` 及计时/退出判断）从 `main.rs` 的 `Render::render` 内移入 `app_state.rs`，以 `smoke_frame_tick` 方法形式提供；`render` 只保留一行调用。行为不变，仅职责归位（`app_state` 本就持有根视图数据与辅助方法）。
2. 新增本文档，固定观测清单。

## 验收

* `cargo check -p compograph_demo` 通过；
* `--smoke-frames N` 行为与修改前一致（N 帧后打印耗时并退出）；
* 清单进入 `docs/plan` 索引口径，供发布前人工巡检使用。
