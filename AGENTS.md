## 工作原则（最高优先级，覆盖本文档其余内容）

1. **项目处于早期阶段，允许任何破坏性变更。** 不要为兼容旧 API、旧调用点、旧存档或"已经跑通的测试"保留兼容层、过渡变体、`deprecated` 包装、双路径分支、默认哨兵值或死代码。可以删模块、改 trait 签名、改公开 API、改数据结构；代价是同步更新全部调用点、测试与文档，一次改干净。
2. **期望的是干净的架构与实现，不是"能跑就行"。** 分层边界、依赖方向、单一真源、显式数据流优先于局部便利。宁可改接口、搬模块、重划职责，也不要在上层加一层胶水绕开下层约束。
3. **遇到架构问题，先做架构改进，不要偷懒打补丁。** 出现下列"补丁味"信号时，先停下来改结构，而不是包一层：
   - 事后回填 / 覆盖调用方填的字段、哨兵值 + 框架强制改写；
   - 用数组下标、全局魔法 key 区间、字符串标签跨层传递身份；
   - 下游通过"比较前后签名 / 状态快照"反推上游本该直接报告的变化；
   - 先产生一个错误中间态再事后修正（例如先布局到原点再平移整棵子树）；
   - 交互策略、失效判定、坐标换算散落在主循环里，而不是归属各自模块；
   - 为规避类型/借用限制而克隆整份状态、加 `Option` 兜底、加 `unwrap_or` 静默退化。
4. **失效判定由改变状态的一方直接报告。** 谁写状态谁负责产出 `damage` / `layout_dirty` / 结构变化等影响，不要求下游重新推导。
5. **测试是护栏不是枷锁。** 架构变化时允许改写、删除、迁移测试；但每条被删的断言都要在新架构里有等价或更强的替代。
6. **文档纪律**：权威规格是 `docs/WIDGET-DOM.md`，XML 视图与 ViewModel 绑定见 `docs/XML-MVVM.md`。旧架构计划、审查与设计提案不随 v0.0.2 分发。实现决策与规格冲突时**先改文档再改代码**，并在偏差记录留痕；文档、注释、提交信息都用中文。
7. **验证纪律**：每次改动后至少跑 `cargo test`、`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`；涉及 feature 边界时补 `cargo check --no-default-features --all-targets` 与示例编译。

---

## 事实来源

1. `docs/WIDGET-DOM.md` —— **唯一权威规格**（全 retained / DOM 直写；契约、偏差记录）。
2. `docs/XML-MVVM.md` —— XML 视图、ViewModel 绑定与命令生成契约。
3. `README.md` —— 当前能力边界与最小用法。
4. `RELEASE.md` —— v0.0.2 发布门禁与发布顺序。

---

## 仓库现状

Workspace：主 crate `weaveui`（`Cargo.toml` + `src/` + `tests/`）与 proc-macro crate
`weaveui-macros`；stable 工具链，MSRV 1.92，不 pin toolchain。
目标架构是**全 retained：DOM 直写**（规格见 `docs/WIDGET-DOM.md`）：

```text
Component（业务状态 + 不透明 Element 句柄 + 主题 token）   ← 用户唯一实现面
   ↓ Ctx（唯一写入口：owner 校验 + 失效上报）
dom（Node / 写 API / 原语行为 / 命中；结构、样式、状态、几何的唯一真源）
   ↓ 只读
layout / scene / hit / runtime（焦点、捕获、损伤、上屏）
   ↓
geom / text / render / platform
```

**改造完成（2026-11-30）**：`view` / `reconcile` / key 体系 / `Decl` / 声明式控件已全部删除，
仓库只剩一条 retained 路径。`src/dom` 是唯一真源；`NodeId` / `WidgetId` 在 `src/id.rs`，
但 `NodeId` **只存在于 `Dom` 内部的 slotmap 与布局 / 命中 / 场景的边界**：业务面统一用
不透明的 `dom::Element`（`Ctx` / `UiEvent` / `RawCommand::key` / 控件句柄 / `WidgetHandle`）。
`Node` = `NodeData` + `Style` + `State` + `Layout`，写入统一经 `Dom` 的写 API，失效由
`dom::invalidate` 单点判定并累积到 `Invalidations`。

用户实现 `widget::Component`（`build` 一次 / `on` 路由事件 / `sync` 幂等 /
`command` / `tick`），经 `Ctx` 直写 DOM；运行时内部契约是 `widget::Widget`（**不导出**），
`ComponentAdapter` 把每个组件包成一个运行时单元——只有一套生命周期；视觉结构归
`Dom`，逻辑实例树归 `WidgetTree`。浮层用 `Ctx::open_overlay / close_overlay`，
定时用 `Ctx::wake_in`（绑定请求实例）。节点级 `UiEvent` 沿 DOM 视觉祖先链路由，
按实例去重，`EventFlow::Handled` 停止冒泡；命令从 origin 沿逻辑树冒泡。
内置控件在 `on_event` 里显式写样式，DOM 不再保存 `InteractionState`，绘制层也不再解析状态覆盖。
已迁移为 Widget 实例的控件：`Button` / `Checkbox` / `Switch` / `Link` / `Tag` / `Badge` /
`Loading` / `Input` / `InputNumber` / `Slider` / `Tabs` / `List` / `RadioGroup` /
`Breadcrumb` / `Collapse` / `Steps` / `Pagination` / `Select` / `MenuItem` / `MenuBar` /
`VirtualList` / `Tree` / `Progress` / `Alert` / `Avatar` / `Statistic` / `Empty` / `Divider` /
`Card` / `Row` / `Column` / `Center` / `Space` / `Grid` / `Scroll` / `Text` / `Message`
（值句柄 + 隐藏实例），事件与主题同步自动派发。
勾选 / 开关 / 选中状态由宿主持有并通过对应 setter 写入；文本与滑块值以 DOM 原语为
唯一真相，经 `value(cx)` 读回；`InputNumber` 内部的 `Input` 是逻辑子实例；
`Loading` 自己 tick 与预约帧；`Collapse` 自己消费标题点击。
全部控件已迁移为「值句柄 + 隐藏实例 + 直写 DOM」，宿主不再手动转发，也没有属性消息通道。
挂载入口是 `Runtime::mount(component)`，返回 `WidgetHandle { id, root: Element }`；
子组件用 `Ctx::mount(parent, component)` 内嵌，递归卸载、主题 `sync` 与事件路由都走
`WidgetTree`（结构与归属的唯一真源仍是 DOM）；子级可用 `Ctx::post_to_parent` 显式通知父级，
命令默认仍是单跳投递。宿主取回组件用 `Runtime::component_mut::<T>(id)`。

控件（命名对齐 TDesign）：`Text` / `Button` / `Column` / `Row` / `Center` / `Space` / `Input` /
`InputNumber` / `Divider` / `Tag` / `Progress` / `Checkbox` / `Switch` / `RadioGroup` / `Tabs` /
`List` / `Tree` / `Select` / `MenuItem` / `MenuBar` / `Slider` / `Scroll` / `Message` / `Loading` /
`Alert` / `Avatar` / `Badge` / `Breadcrumb` / `Card` / `Collapse` / `Empty` / `Link` / `Pagination` /
`Statistic` / `Steps`。端到端样例：`cargo run --example gallery`（纯代码）与
`cargo run --example xml_gallery --features markup`（XML）；最小样例是 `counter` / `xml_counter`。
测试：`tests/widget_core.rs`（核心闭环 / 基础控件）、`widget_events.rs`（事件、焦点、定时器）、
`widget_layout.rs`（布局与容器）、`widget_lifecycle.rs`（挂载 / 卸载 / 结构删除）、
`widget_permissions.rs`（写入权）、`widget_overlays.rs`（菜单 / Dialog / 模态）共享
`tests/common/mod.rs` 的夹具，覆盖点击、局部重绘、静止帧、卸载、输入框打字、兄弟命中、
勾选与进度联动、开关/单选、选项卡/列表/树、浮层开合、下拉选择、菜单选中/右键定位、滑块、消息定时、加载动画、
数字输入、主题切换、拖放、滚动、嵌套 Widget 挂载/通知/递归卸载。

- 几何只有一套：`geom` 直接重导出 kurbo 的 `f64` 类型（`Point` / `Rect` / `Size` / `Vec2` / `Affine`）+ 8 位 RGBA `Color`，布局、命中、损伤、渲染 IR、文本 IR 共用；不存在 f32/f64 双坐标。
- 文本只有一套：`text` 独占 parley（上下文 / 样式 / 排版 IR / 测量缓存），`editor` 与 `measure_text` 共用同一份 TLS 上下文。
- 后端只有一条真实路径：Taitank 风格 flex + `render::cpu`（vello_cpu）区域光栅化，没有占位实现；`render::backend::Renderer` 是预留的 GPU 后端边界。
- `platform` 是默认 feature（`winit` + `softbuffer`）；`--no-default-features` 时可用 `NoHost` 离屏跑完整链路。
- 模块：`geom`、`id`、`dom`（`data` / `style` / `store` / `handle` / `event` / `hit` / `invalidate` / `behavior` / `overlay` / `scrollbar` / `slider`）、`layout`、`text`、`editor`、`render`（IR + 后端）、`scene`（DOM → 场景 + 帧缓冲）、`runtime`（`frame` / `overlay` / `drag` / `tooltip` / `measure` / `caret` / `env` / `damage`）、`widget`（各控件 + `component` / `ctx` / `shortcuts` / `tree` / `ui` / `arena` / `router` / `theme` / `util`）、`markup`（feature `markup`，XML 物化 + `Control` 句柄，见 `docs/XML-MVVM.md`）、`window`、`platform`。
- `widget` 内部分工：`widget/` 根是**框架**——`component`（用户面 `Component` + `ComponentAdapter`）、`ctx`（内部 `Widget` 契约 / `Ctx` / 句柄）、`shortcuts`（组件级构造 + `edit_layout` / `edit_visual`）、`tree`（实例表）、`ui`（`UiRuntime`：挂载、卸载、`sync`、路由入口）、`router`（单跳投递 + 定时器）、`theme`（TDesign token）、`arena`（实例发号）；`widget/controls/` 是**具体控件**，一个控件一个同名文件（`button.rs` / `input.rs` / `tree_view.rs` …）加 `util`（控件共享小工具），由 `controls/mod.rs` 统一重导出，框架不认识任何具体控件。
- 主题 `UiTheme` 是 TDesign token 表，住在 `widget`，构建期解析进 `Style`；绘制层不认识主题。

## 常用命令

```bash
cargo test --all-features                        # 全部测试（lib + integration + doc + markup）
cargo clippy --all-targets --all-features -- -D warnings  # lint 门禁
cargo fmt --check                                # 格式门禁
cargo check --no-default-features --all-targets  # 无窗口 / 无宏路径
cargo check --examples --all-features            # 示例编译
cargo run --example counter                       # 最小纯代码样例（需图形环境）
cargo run --example xml_counter --features markup  # 最小 XML 样例（需图形环境）
cargo run --example gallery                       # 全控件画廊（纯代码，需图形环境）
cargo run --example xml_gallery --features markup  # 全控件画廊（XML，需图形环境）
```

---

## 依赖方向（硬约束，`tests/architecture.rs` 守卫）

- `geom` 零跨模块依赖，是逻辑坐标（kurbo `f64`）的唯一边界。
- `id.rs` 是叶子模块（`NodeId` / `WidgetId`），不得引用任何其它 crate 模块。
- `layout` 只依赖 `dom`（读实体表与样式）与 `geom`；测量经 `MeasureProvider` 注入，**不得依赖 `text` / parley**。
- `text` 是独立底座：只依赖 `geom`，独占 parley，**不得依赖 `dom` / `layout` / `render` / `scene`**。
- `render` 是纯 IR + 光栅后端：只依赖 `geom` 与 `text` 的 IR；**不得依赖 `dom` / `layout` / `runtime` / `widget` / `scene`**。
- `dom` 是结构真源：**不得依赖** `layout` / `scene` / `runtime` / `widget` / `platform`。
- `widget` 不得依赖 `runtime` / `platform` / `scene`；`runtime` 不得依赖 `platform`。
- 守卫按白名单逐文件扫描 `crate::<module>`（剥离行注释与测试模块）；新增反向依赖必须先改守卫与本节，再改代码。
- `runtime` 是组合根：`runtime/measure.rs` 把唯一的 `Rc<TextEngine>` 适配成 `MeasureProvider`，同时供布局与插入符定位使用。
- `scene` 读实体表构建 Scene 并区域光栅化；`platform` 只做窗口事件翻译与上屏。
- 全 crate 只有一份 parley（`text` 独占）与一份 kurbo（`geom`）。用 `cargo tree -d` 检查。

---

## 关键不变量

- **三条数据流**：事件（platform → `hit_scene` → 原语 `on_event` → `Effect` / `UiEvent` 视觉祖先冒泡 → 控件实例 / `Component::on`）、命令（`CommandRouter` 从 target 开始，未消费沿 `WidgetTree` 逻辑父链冒泡 → `Ctx` 直写 DOM）、tick（活跃节点 → `Wake` → `frame_delay`）。无旁路。
- **向上动作**：子控件用 `Ctx::notify_parent(action)` 上报业务动作，父实例 `on_child_action` 可继续 `notify_parent`；`ComponentAdapter` 转发给 `Component::on_child_action`。不要把动作编码进 `RawCommand`。
- **状态归属**：`InputState` / `ScrollState`（含惯性）/ `SliderState` / `shape` 随 `Node` 跨帧保留；`Component::build` 只跑一次，之后由 `sync` 幂等重写。焦点与悬停的“旧目标”由 Runtime 直接派发离开事件收尾。
- **帧流水线**：事件 → 命令 → tick → 布局 → 渲染，顺序不可换。`Damage::take() == None` 时静止帧零开销。
- **几何单一来源**：`layout.bounds()`；损伤矩形、命中、绘制都读它。`Node` 没有独立的 `bounds` 字段；`Layout.subtree` 只是供命中剪枝的派生包围盒。`scrollbar` / `slider` 的公式只在各自模块里写一遍。
- **损伤是单个物理像素并集矩形**；逻辑矩形进入 `Damage` 前必须过 `to_physical` / `to_physical_size`。剔除判据与 `render_scene_region` 同源；`FrameBuffer::blit` 是覆盖不是混合。
- **排版结果单向回流**：`MeasureOutput.payload` → `FlexNode.measure_payload` → `TextState.shape` → `Element::Text.layout`。绘制期不重新排版；载荷缺失是断链，debug 下断言、release 下跳过。
- **颜色不属于几何**：测量用中性色；`scene::build::text_node` 在绘制边界注入有效色。换色只 `Repaint`，不重排、不作废排版。
- **浮层是句柄**：`Ctx::open_overlay(spec)` 返回独立根 + 独立 Layer，`close_overlay(handle)` 连同内容子树一起删；遮罩不是 DOM 节点，只是命中屏障与 Layer 中的整窗矩形。归属由 `root` 的 `owner` 解析，不另存字段。
- **`z_index` 只在同级兄弟生效**；跨容器层级必须走 `Scene::push_layer`。
- **`Auto == Undefined == NaN`**：尺寸判定必须走 `is_defined()`，不能直接比较。
- **布局脏边界**：`layout::dirty::lift` 把脏节点沿父链提升；绝对定位节点从父开始；两轴尺寸已定处停止。
- **`frame_delay()` 返回精确剩余秒数**：动画/惯性 `Some(0.0)`，插入符 `Some(remaining)`，静止 `None`；取 tick 与插入符中更早者。不要在重画回调里无条件 `request_redraw`。

---

## 当前能力边界

**架构**：全 retained 单路径；用户面是 `Component` + `Ctx` + `Element`，运行时契约 `Widget`
不导出，`NodeId` 只存在于 `Dom` 内部。分层由 `tests/architecture.rs` 守卫。

**控件**（37 个，命名对齐 TDesign）：`Text` / `Button` / `Column` / `Row` / `Grid` / `Center` /
`Space` / `Divider` / `Tag` / `Progress` / `Checkbox` / `Switch` / `RadioGroup` / `Tabs` /
`List` / `VirtualList` / `Tree` / `Select` / `MenuItem` / `MenuBar` / `Slider` / `Scroll` /
`Message` / `Loading` / `Alert` / `Avatar` / `Badge` / `Breadcrumb` / `Card` / `Collapse` /
`Empty` / `Link` / `Pagination` / `Statistic` / `Steps` / `Input` / `InputNumber`。

**交互**：文本编辑（选区 / IME / 撤销重做 / 剪贴板 / 按词移动）、拖放（4px 阈值 + 负载）、
右键 `ContextClick` 与辅助键 `AuxClick`、滚轮与惯性、滚动条拖动、DPI 缩放、多窗口、
离屏 `NoHost`、命令路由预算（`MAX_COMMANDS` / `MAX_PENDING`）。

**主题**：TDesign token 表（明暗 / 任意覆盖）、三档阴影、全量矢量图标、聚焦外发光。

**渲染**：vello_cpu 区域光栅化；`render::backend::Renderer` 是预留的 GPU 后端边界。

**已知限制**：`List` 保留全量行（大列表用 `VirtualList`，固定行高）；`VirtualList` 不支持
可变行高；`Tree` 展开/收起重建可见行；损伤是单矩形并集；布局脏边界内整棵子树重建；
markup 未支持 `Menu` / `Tree` / `Message` / `Image` 标签。

发布门禁与上传流程见 `RELEASE.md`。

---

## 避坑清单

- `Runtime::run_frame` 只做编排；交互策略归 `runtime/overlay.rs` 与原语行为，失效判定由改变状态的一方直接报告（原语 `Effect` 与 `dom::invalidate` 的 `Invalidations` 汇入同一 `Damage` / `layout_dirty`）。
- **不要再写控件事件 / 主题转发**：`Button`、`Input`、`Tabs`、`VirtualList` 等控件由框架自动派发；宿主只维护业务状态并调用 setter。markup 也不生成 `on_event` / `on_command` 转发。
- **控件 setter 直接写 DOM**：没有属性消息通道（`Ctx::tell` / `Widget::apply_msg` / `StyleMsg` 已删除）。句柄持有要写的节点，`set_*` 就是一次 `cx.set_text` / `edit_layout` / `edit_visual`；需要跟着主题重算的配置（variant、选中项）放共享 `Rc<Cell>` 状态，句柄与实例读同一份。
- **写入权 = 自己的逻辑子树**（自己 + 全部逻辑后代）：宿主可以写子控件节点，子写父、兄弟互写仍 panic。控件 `sync` 一律 `edit_*`，只碰自己托管的字段，否则会擦掉宿主写入。
- **持久语义住 DOM**：disabled = `PointerEvents::None`、checked = 标记节点存在、expanded = 容器 `display`、selected = 行样式；实例只保留 hover / pressed / focus。
- **浮层按归属开**：`Ctx::open_overlay(spec)` 归自己，`Ctx::open_overlay_for(owner, spec)` 代逻辑子树内的实例开层（`owner` 取 `WidgetHandle::id` 或 `ctl.handle(cx).id`）；全部值句柄统一暴露 `pub fn handle(&self, cx) -> WidgetHandle`（`super::util::impl_widget_handle!` 生成），**句柄只存 `root`，id 由 `Node.owner` 反查**（`Ctx::handle_of`），不存第二份身份。`OverlayHandle.owner` 决定 `OverlayDismiss` 落点与卸载级联，关层不会把浮层根自己的 owner 判成「随结构消失」。
- `ctx.mount` 返回的是**预留** `WidgetId`（发号与入表解耦）：发号当场可得，入表在本批派发收尾（卸载 → 挂载 → 投递），因此同一批里不要用 `WidgetTree::component_mut` 读刚挂上的实例；卸载后 id 因代际提升而失效，用 `WidgetTree::contains` 判定。`WidgetId` 只能由 `widget::Arena` 发号，不要在外面构造。
- 派发产物是**所有副作用通道的并集**（`CommandOutcome` 的 `commands` / `timers` / `mounts` / `unmounts`）：`handle_command` / `handle_event` / `sync_one` / `tick` 四处都要同步收口，新增通道必须同步，否则批末的挂载与投递会被静默丢弃。
- `Ctx` 只能在派发期由 `WidgetTree` 构造（没有 `Default` / 公开构造函数）；向下驱动只有两条通道：`ctx.post(cmd)` 投给自己（下一轮路由），`ctx.post_to_parent(cmd)` 显式通知直接父级。子组件按 `ctx.mount` 内嵌，不要试图直接改别人的节点（`set_*` 有 owner 校验）。
- 驱动与事实分开：`Runtime` 只调 `UiRuntime` 的 `mount / unmount / route / route_event / take_due_timers / route_tick_outcomes / sync_widgets / tick`，不要绕过它直接组合或路由。
- 视觉状态（hover/pressed/focus/disabled）由控件持有并在 `on_event` 里写最终样式（`set_visual` / `edit_visual`；布局用 `set_layout`），DOM 不存交互态、绘制层不解析覆盖；`PointerEnter/Leave` 的 `target` 是命中节点，**不能按实例链差过滤**——同一组件内换子项（列表换行）必须让控件收到离开 / 进入，否则内联控件收不到任何事件。
- `Env` 是**本次派发目标的能力快照**，不带实体 id；`PrimitiveCtx.widget` 是 `Option`，没有归属就不上报业务命令。
- 滚轮符号：Runtime 的约定是“正 = 内容上移”，winit 的 `MouseScrollDelta` 与它相反，平台层取负。
- 指针离开节点/窗口必须让旧目标收 `PointerLeave`（原语与组件都要）；捕获拖动松手时也要收尾，不能留下悬停样式。
- IME 提交会改变文本，必须带测量引擎，否则插入符滚入视野失效；窗口默认关 IME，只有聚焦输入框才开。
- `scrollable_extent` / `thumb_center` / `floor/prev/next` / `to_physical_size` 是单一真源，不要在各调用点重写公式。
- `Pixmap::new`（`scene::FrameBuffer` 是它的别名）是全透明缓冲；`set_scale` 重建后必须登记整窗损伤，否则新缓冲不会被绘制。
- `Renderer::resize(width, height, scale)` 同时换尺寸与缩放；只传缩放会让后端画布沿用旧物理尺寸。
- `render_scene_region` 的 `viewport` 必须是整窗物理尺寸，传 region 尺寸会把场景整体缩放而不是裁剪。
- 剔除只能跳图元、不能跳子树（子节点可溢出父容器），判据必须与区域渲染同一个矩形。
- `render::Renderer` 的**内容与作用域**方法（`draw_image` / `push_clip` / `push_filter` / `push_mask` / `push_transform` / `push_opacity` …）没有默认实现：新增后端必须显式表态，不支持就写带注释的空实现。几何类 `draw_*` 才有"折成 BezPath"的默认实现。
- `PointerEvents::None` 是**子树**语义（命中侧在父节点处直接剪枝），控件只标根节点，不要再给每个子节点手标。
- 光标几何：`cursor_geometry(size)` 返回 `[插入点, 插入点+size] × 行盒`，插入点是 `x0`；行高换算只有 `text::line_height_property` 一处（静态测量与编辑器共用）。
- 插入符是渲染期叠加、不进实体状态：聚焦 / 失焦 / 切焦点必须把旧焦点盒子登记损伤，否则亮相的那根线会留在帧缓冲上（表现为失焦后"光标一直显示"）。`Runtime::blur` 走 `apply_focus(None)`，让原语 `Blur` 与组件 `LostFocus` 同时送达，控件才能清焦点环。
- 输入框换行宽度只有一个写入点（布局写回的 `TextEditor::set_wrap_width`）；组件不得用 `layout.width` 猜。
- 改**已有节点**的样式只有三条路：`set_layout`（只重排）、`set_visual`（只重绘）、
  `edit_layout` / `edit_visual`（读-改-写）。公开面没有整份覆盖入口，`Style` 只用于
  新建节点；`Ctx::write_style` 是 crate 内部的构造语法糖（`pub(crate)`）。
- 业务面读节点用 `Ctx::bounds` / `kind` / `value` / `slider`；`Ctx::node` 是 crate 内部的
  只读快照，不对外。
- vello 的画布边长钳到 `u16::MAX` 且静默截断；`ctx.reset()` 不恢复抗锯齿阈值。
- kurbo 的 `Rect::new` 是 `min/max` 语义；要“左上角 + 宽高”一律用 `geom::rect(..)`，否则会得到反向/空矩形。
- `Rect` 是半开区间，判定重叠用 `geom::intersects`（正面积），不要用 kurbo 的 `overlaps`（贴边也算重叠）。
- CJK 文本会触发 parley 缺断行数据的警告；当前界面用 ASCII，做中文前先解决 segmentation 数据。
- `NodeData` 新增"绘制期输入"字段（如 `Image` 的 `fit` / `quality`）时必须同步
  `dom::invalidate::between`：写入会成功，但没有失效分类就不会重绘——这是 `Image`
  曾经"内容换了画面不动"的原因。
- 宿主在 `AppHandler::on_frame` 里改了会影响界面的状态要 `WindowContext::invalidate()`；
  `WindowOpener::redraw` 只重绘、不重建。
- 整帧像素内容（终端 / 视频 / 画布）走 `Runtime::set_background_image`：按物理尺寸
  1:1 铺底、不进 DOM、不参与布局，也不被通用图片路径二次采样。
- 平台键翻译里 `NamedKey::Space` 必须带可打印文本（`(" ", Some(" "))`）；只给键名会让
  终端与输入框丢掉空格。
- 被动捕获面（终端 / 游戏画布）默认关 IME：`NodeData::TextInput { ime: false, passive: true }`；
  否则 ASCII 命令会被系统输入法组合成汉字。
- 组件在 `command` 里把动作交给外部通道（后台线程 / 宿主 channel）时，结果回来
  要重新进入驱动链（宿主推事件 / `ctx.wake_in` 定时轮询）；只把状态写在组件字段里
  不会安排下一帧（表现为"点了没反应"）。
- 两条定时通道不要混用：`Ctx::wake_in` 产出 `RawCommand::Timer` 走命令路由；
  `WindowContext::wake_in` 是宿主级定时帧（到期直接重绘，不经过组件），
  适合光标闪烁 / 状态栏时钟，且每次 `on_frame` 都要重新设置下一次。
- 浮层由 `Ctx::open_overlay` 声明（`Select` 的下拉是现成示范）：内联控件由父组件持有，
  需要浮层就在持有它的组件里开；关闭走 `Ctx::close_overlay` 或 `OverlayDismiss` 回投。
- `NodeData::Text` / `Image` / `Icon` 不参与命中（`dom::hit` 统一剪枝穿透到父节点）：
  需要点击的图标（如树箭头）必须包一层 `NodeData::Div`，否则点击落到父行。
- Tooltip 是节点属性（`Dom::set_tooltip`），Runtime 统一做 0.5 s 延时与锚定气泡浮层；
  不要自己监听 Enter 排定时器。气泡内容不参与命中，不会抢走 hover。
- XML 视图（feature `markup`）只物化一次，之后仍由 `Ctx` 直写：`flush` 只写脏位对应的
  字段；`Ref<T>` 字段不生成 setter、不占脏位，改由 `flush` 末尾的版本扫描按字段重放
  （`tests/markup_ref.rs`）。样式属性是"读-改-写"合并，写回走 `set_layout` / `set_visual`
  （`markup` 内部的 `Style` 只做构造值，不要用 `Style::default()` 覆盖已有节点）。
  主题切换顺序固定为「结构节点 `Baseline` → 控件 `sync` → 重放 XML 样式 → 显隐」，
  否则覆盖值会粘住旧主题，或把 `<Div display="none">` 改成可见。
- XML 事件属性用连字符（`on-click`）而不是 `on:click`：`on:` 是命名空间前缀，未声明
  `xmlns:on` 时解析器直接报错。根元素 id 由 `view.root` 承载，不能挂绑定 / 动作。
- XML 视图做窗口自适应：根节点写 `fill="viewport"`（根的父容器是视口，主轴默认按内容尺寸，
  不声明就永远撑不满），内容区用 `<Scroll grow="1">` 吃掉剩余高度。容器默认
  `align-items: stretch`（CSS `normal` 语义），要内容宽度写 `align="start"`。
- WSLg 会同时给 `WAYLAND_DISPLAY` 与 `DISPLAY`，但 wayland socket 常连不上
  （`Connection reset by peer`）；`platform::winit::build_event_loop` 在 WSL 下检测到
  `DISPLAY` 时直接强制 X11（其它 Linux 仅在建循环失败时回退），示例不要自己清环境变量。
- 多窗口：平台层一窗口一份 `Runtime`/`Host`；XML 子窗口用
  `<Window id open="{bool}" vm="VmType" title width height>`，子窗口类型必须也是
  `#[view_model(..., ui)]`。关窗按 `WindowTicket`（opener 投递时即返回），不要等 `WindowId`；
  子窗口不与父窗口共享 VM，跨窗口数据要显式传递。
- 测试数变化不等于覆盖下降：死模块的自测随实现删除时，每条断言都要在新架构里有
  等价或更强的替代。
