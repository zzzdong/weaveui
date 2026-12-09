# weaveui 设计文档（当前实现）

> 本文是**唯一权威设计文档**，描述当前代码的真实架构与契约。
> 旧架构计划、改造方案与历史偏差记录已删除；实现与本文冲突时，先改本文再改代码。
>
> 代码入口：`src/lib.rs`；示例：`examples/counter.rs`、`examples/gallery.rs`、
> `examples/xml_counter.rs`、`examples/xml_gallery.rs`。

---

## 目录

1. [定位与目标](#1-定位与目标)
2. [分层与依赖](#2-分层与依赖)
3. [核心对象](#3-核心对象)
4. [用户面契约](#4-用户面契约)
5. [事件、命令与 tick](#5-事件命令与-tick)
6. [失效、损伤与帧流水线](#6-失效损伤与帧流水线)
7. [布局、文本与渲染](#7-布局文本与渲染)
8. [主题、窗口与平台](#8-主题窗口与平台)
9. [XML 视图与 ViewModel](#9-xml-视图与-viewmodel)
10. [当前能力边界与已知限制](#10-当前能力边界与已知限制)
11. [关键不变量速查](#11-关键不变量速查)
12. [验证](#12-验证)

---

## 1. 定位与目标

weaveui 是一个纯 Rust、retained（保留式）GUI 工具包：

- **DOM 是唯一真源**：结构、样式、原语状态、几何都在 `dom::Dom`；没有声明树、没有
  reconcile、没有 key、没有每帧 diff。
- **用户只实现 `Component`**：`build` 建一次 DOM 子树，之后在事件 / 消息 / 命令 / tick
  里经 `Ctx` 直写节点。
- **四条数据流**：事件、命令、消息（跨线程入口）、tick；没有旁路。
- **失效与损伤有单一出口**：写状态的一方直接报告，`Invalidations` / `Damage` 汇入同一条
  帧流水线。
- 单一 parley（`text`）、单一 kurbo（`geom`）、单一 CPU 光栅后端（`render::cpu`）。

非目标：声明式 spec 树、跨帧 diff、控件属性消息通道、GPU 后端实现（`render::backend`
只是预留边界）。

---

## 2. 分层与依赖

```text
Component（业务状态 + 不透明 Element 句柄 + 主题 token）   ← 用户唯一实现面
   ↓ Ctx（唯一写入口：owner 校验 + 失效上报）
dom（Node / 写 API / 原语行为 / 命中；结构、样式、状态、几何的唯一真源）
   ↓ 只读
layout / scene / hit / runtime（焦点、捕获、损伤、上屏）
   ↓
geom / text / render / platform
```

硬约束（`tests/architecture.rs` 守卫）：

- `geom`：零跨模块依赖，逻辑坐标（kurbo `f64`）的唯一边界。
- `id.rs`：叶子模块（`NodeId` / `WidgetId`），不引用其它 crate 模块。
- `text`：只依赖 `geom`，独占 parley；不得依赖 `dom` / `layout` / `render` / `scene`。
- `editor`：编辑底座，允许复用 parley（明确豁免）。
- `layout`：只依赖 `dom` 与 `geom`，测量经 `MeasureProvider` 注入；
  **不得依赖 `text` / parley**。
- `render`：纯 IR + 光栅后端，只依赖 `geom` 与 `text` 的 IR；
  不得依赖 `dom` / `layout` / `runtime` / `widget` / `scene`。
- `dom`：结构真源；不得依赖 `layout` / `scene` / `runtime` / `widget` / `platform`。
- `widget`：不得依赖 `runtime` / `platform` / `scene`。
- `runtime`：组合根；不得依赖 `platform`。
- `scene`：读 DOM 构建 Scene 并区域光栅化。
- `platform`：只做窗口事件翻译与上屏。

全 crate 只有一份 parley 与一份 kurbo；用 `cargo tree -d` 检查。

---

## 3. 核心对象

### 3.1 `Dom` / `Node` / `Element`

`Dom` 是节点表：主树固定一个不可删除的 `Div` 根，浮层是额外的独立根。

```text
Node = NodeData + LayoutStyle + VisualStyle + State + Layout
     + parent / children + tooltip + owner
```

- `NodeData`：原语载荷（`Div` / `Text` / `TextInput` / `Scroll` / `Slider` /
  `Image` / `Icon`）。
- `LayoutStyle` / `VisualStyle`：布局属性与视觉属性两条独立写通道。
- `State`：原语状态（`InputState` / `ScrollState` / `SliderState` / `TextState` /
  `Image` 等），随节点跨帧保留。
- `Layout`：布局回写的几何（绝对坐标）；`bounds()` 是损伤、命中、绘制的唯一来源。
- `owner: WidgetId`：节点归属的实例，决定事件路由、主题同步与写入权。

`Element` 是对外的**不透明句柄**（内部是带代际的 slotmap key）。`NodeId` 不出现在任何
公开 API；业务、控件、事件、命令、浮层都用 `Element`。

### 3.2 `WidgetTree` / `WidgetId`

逻辑实例树：

```text
WidgetSlot { widget: Box<dyn Widget>, root: Element, children: Vec<WidgetId> }
parents: HashMap<WidgetId, WidgetId>   // 逻辑父边，发号当场登记
roots: Vec<WidgetId>
```

- 实例身份、生命周期、逻辑父子只在这里；`children` 是逻辑边唯一来源，`parents` 是同一批
  边在 `Ctx::mount_any_for` 发号当场登记的反向索引。
- 父边单独放在树结构之外而不是塞进 `WidgetSlot`：派发期要同时持有实例可变借用与父边
  借用，分字段才能各自借用。
- `WidgetId` 由 `widget::Arena` 发号；槽位复用提升代际，旧 id 永不复用。
- 视觉父子、绘制顺序、命中、几何只在 `Dom`；`Node.owner` 是视觉节点到逻辑实例的绑定，
  不是第三棵树。

### 3.3 `Component` / `Widget` / `Ctx`

- `Component` 是用户唯一实现面；
  `ComponentAdapter` 把它包成运行时的 `Widget`（不导出）。
- `Ctx` 是唯一写入入口：只能由 `WidgetTree` 在派发期构造，负责 owner 校验与副作用收集。
- `Ctx` 的副作用通道包括命令、定时器、挂载 / 卸载、向上动作、编辑队列；批末统一收口。

### 3.4 数据归属

| 数据 | 真相 | 写者 |
|---|---|---|
| 视觉结构（父子、顺序） | `Dom.parent / children` | 归属实例（经 `Ctx`，受写入权约束） |
| 逻辑结构（实例组合） | `WidgetTree.children` | `Ctx::mount / unmount`，批末入表 |
| 样式、文本 / 图片 / 图标内容 | `Node.data` / `layout_style` / `visual` | 归属实例（经 `Ctx`） |
| 持久交互语义 | DOM（disabled / checked / expanded / selected） | 控件 `on_event` / `sync` |
| 瞬时交互态 | 控件实例（hover / pressed / focus） | 控件 `on_event` |
| 几何 | `Node.layout` | 布局引擎 |
| 焦点 / 捕获 / 悬停 / 拖放 | `Runtime` | Runtime 直接派发进入 / 离开 |

---

## 4. 用户面契约

### 4.1 `Component`

```rust
pub trait Component: 'static {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;              // 只跑一次
    fn on(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow; // 节点级事件
    fn sync(&mut self, cx: &mut Ctx<'_>);                         // 幂等重写
    fn command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> bool;
    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>);
    fn message(&mut self, msg: &mut dyn Any, cx: &mut Ctx<'_>) -> bool;   // 跨线程消息
    fn after_layout(&mut self, cx: &mut Ctx<'_>);                        // 布局后回调
    fn on_child_action(&mut self, from: WidgetId, action: &mut dyn Any, cx: &mut Ctx<'_>) -> bool;
    fn drag_payload(&self, el: Element) -> Option<DragPayload>;
    fn accepts_drop(&self, el: Element, payload: &DragPayload) -> bool;
}
```

- `build` 只调用一次；之后由事件 / 命令 / tick 驱动。
- 子组件用 `Ctx::mount(parent, component)` 内嵌；宿主用
  `Runtime::component_mut::<T>(id)` 取回业务状态。
- 向上动作：子控件 `Ctx::notify_parent(action)`，父实例
  `on_child_action` 可继续上报；不要编码进 `RawCommand`。
  典型动作：`LinkAction::Clicked(String)` / `TreeAction::Selected { id, clicks }` /
  `TabsAction::Changed(usize)` / `DrawerAction::Closed`。
- `DragPayload` 是纯值 enum，不携带平台对象或 `Any`：
  `Text(Arc<str>)` 业务 id 或文本、`Url(Arc<str>)` URL 字符串、
  `NodeId(WidgetId)` 内部节点引用（Tree 重排等）、`File(Arc<str>)` 文件路径。
  Runtime 只 pass-through，业务控件按需 `match`。

### 4.2 `Ctx` 写接口

结构：`create` / `create_child` / `append` / `insert_before` / `remove` / `mount` /
`mount_hidden`（crate 内）/ `unmount`。

属性：`set_layout` / `set_visual` / `set_text` / `set_value` / `set_slider` /
`set_data` / `set_tooltip`；读-改-写用 `edit_layout` / `edit_visual`。

读：`bounds` / `kind` / `value` / `slider` / `owner_of` / `handle_of`。

副作用：`post`（下一轮路由）/ `post_to_parent` / `wake_in` / `set_clipboard`；
浮层：`open_overlay` / `open_overlay_for` / `close_overlay`。

`set_clipboard` 与原语产出的 `Effect::Clipboard` 走同一条通道：控件只排队，
真正的系统调用由 `Runtime` 在帧末交给宿主（自绘内容没有文本编辑器可委托）。

**写入权 = 自己的逻辑子树**（自己 + 全部逻辑后代）：

- 宿主可以写子控件的节点；子写父、兄弟互写仍 panic（debug）。
- 判定方式：从目标节点的归属实例沿 `parents` 父边向上走，深度有界；不枚举后代、
  不做派发前的子树快照，debug 与 release 的差别只剩「检不检查」。
- 父边在 `mount` 发号当场登记，因此同一个 build 里父级写「刚挂上的子控件内部节点」
  天然合法，不需要挂载完成后回填授权集合。
- `remove` 只能删本子树节点；删自己的根被断言拒绝，卸载必须走 `unmount`。
- `insert_before` 同时校验目标容器与子节点归属。
- `assert_write` 在 release 被编译掉；release 下不设防是性能取舍。

### 4.3 控件形态

所有控件都是「值句柄 + 隐藏实例 + 直写 DOM」：

- 句柄是轻量 `Copy` 结构（`root` + 共享 `Rc<Cell<状态>>`），setter 直接写节点。
- 实例只保留 hover / pressed / focus 等瞬时态；持久语义住 DOM。
- 值句柄统一暴露 `pub fn handle(&self, cx) -> WidgetHandle`；句柄只存 `root`，
  实例 id 由 `Node.owner` 反查，不存第二份身份。
- 需要跟主题重算的配置（variant / 选中项）放共享 `Rc<Cell>`，句柄与实例读同一份。

控件列表（42 个，命名对齐 TDesign）：

`Text` / `Button` / `Column` / `Row` / `Grid` / `Center` / `Space` / `Divider` / `Tag` /
`Progress` / `Checkbox` / `Switch` / `RadioGroup` / `Tabs` / `List` / `VirtualList` /
`Tree` / `TreeSelect` / `Select` / `Dialog` / `Drawer` / `TagInput` / `MenuItem` / `MenuBar` /
`Slider` / `Scroll` / `Message` / `Loading` / `Alert` / `Avatar` / `Badge` / `Breadcrumb` /
`Card` / `Collapse` / `Empty` / `Link` / `Pagination` / `Statistic` / `Steps` / `Input` /
`InputNumber` / `Table`。

另有管理型辅助 `MessageHost`（统一管理多条 `Message` 的堆叠与回收）。

- `Tree::set_nodes` 换整份节点集：句柄只登记脏位，行池由控件自己的 `tick` 对齐
  （按 id 复用 / 补建 / 删除），展开与选中按 id 保留。行是控件私有结构，结构增删
  必须发生在控件自己的 `Ctx` 里，否则 `take_owners` 会把它当成"被删子树里的控件"卸载。
- `Tree` 的展开 / 选中上报是**单一路径**：箭头点击只翻 `expanded` 并报
  `TreeAction::Toggled(id)`；行主体点击一律选中并报 `TreeAction::Selected { id, clicks }`，
  `Tree::set_toggle_on_row_click(true)` 打开后**可展开节点的行主体**在选中之外再翻
  `expanded`、追加一条 `Toggled`（语义变成"整行就是展开开关"）。
  宿主不得再在 `PointerDown` 里重做行命中判定或自行计时连击：行身份与连击次数都由
  Tree 上报，`clicks` 来自 `RawCommand::Click.clicks`（1 = 单击，上限 3）。
- 展开态查询走 `Tree::is_expanded(id)`：宿主不再自建第三份展开集合。
- `Tree::expanded_ids` / `Tree::set_expanded` 是展开态的唯一读写口（`set_expanded`
  只保留仍存在的节点）；宿主持久化 / 恢复展开态直接用它，不另存镜像。
- `Select::set_items` / `Tabs::set_items` 同步替换选项集并重建行池：选项与行存在
  句柄与实例共享的 `Rc<RefCell<…>>` 里（与 `VirtualList` 同一套写法），宿主不再用
  字符串模板把选项拼进 XML。
- 是否有展开箭头由 `TreeNode::expandable` 决定，不由 `children` 是否为空推出：
  懒加载目录用 `TreeNode::lazy` 先给箭头，子项到达后再 `set_nodes` 补上。
- `Drawer` 同 Dialog 架构：共享 `Rc<Cell<DrawerState>>`，面板在"隐藏根 ↔ overlay 根"之间
  搬迁；贴窗口四边由 `OverlaySpec::window_side(side)` + `Placement::WindowSide` 实现，
  Left/Right 宽 400，Top/Bottom 高 500。
- `TreeSelect` = Select overlay + Tree：trigger 点击开 anchored overlay（同 Select 模式），
  overlay 内嵌 `Tree::build`；Tree 选中后 `on_child_action` 捕获 `TreeAction::Selected(u64)`，
  反查 `TreeNode.label` 写入 trigger。
- `Table` 轻量实现：header row + 偶数行条纹（`BgToken::Container`），不做滚动、不做行选择；
  数据通过 `Table::set_columns` / `set_rows` 写入，`sync` 时 clear + render。
- `TagInput`：flex-wrap 容器 + 末尾 TextInput，输入逗号/分号/回车切 Tag（Div + Text + Close 图标）；
  MVP 不做 delete（Close 图标只是视觉），Tag 顺序从末尾 append。
- `MenuItem::build_context`：程序化上下文菜单，没有可见触发器也不进布局。DOM 上只留一个
  `Display::None` 的隐藏根（挂窗口根下，随归属实例卸载级联消失）；菜单行平时收在隐藏
  holder，`open_at(x, y)` 时搬进浮层。选中动作照常经
  `on_child_action(MenuItemAction::Selected)` 上报给挂载它的实例；宿主不必再为右键菜单
  伪造 0×0 隐藏触发器。

### 4.4 浮层

- `Ctx::open_overlay(spec)` 归自己；`open_overlay_for(owner, spec)` 代逻辑子树实例开层。
- 浮层是独立根 + 独立 `Scene::push_layer`；遮罩不是 DOM 节点，只是命中屏障与整窗矩形。
- `OverlayHandle { key, root, owner }`：`owner` 决定 `OverlayDismiss` 落点与卸载级联。
- `DismissPolicy`：`None` / `Escape` / `Outside` / `All`；关不关由控件收到
  `OverlayDismiss` 后决定。
- `OverlaySpec` 定位：`anchored(Element)`（跟随控件）/ `at(x, y)`（窗口逻辑坐标定点，
  右键菜单）/ `window_side(OverlaySide)`（贴窗口
  左/右/上/下边）/ `center`（窗口居中）。`Drawer` 用 `window_side`，`Dialog` / `TreeSelect`
  用 `center` / `anchored`。
- 顶部居中消息按声明顺序纵向堆叠；Tooltip 是 Runtime 自建的 0.5s 延时浮层。

### 4.5 定时器

- `Ctx::wake_in(delay, tag)` → `RawCommand::Timer`，走命令路由，始终回到请求实例。
- `WindowContext::wake_in` 是宿主级定时帧：到期直接重绘，不经过组件；
  适合光标闪烁 / 状态栏时钟，每次 `on_frame` 都要重新设置。
- 两条通道不要混用。

---

## 5. 事件、命令与 tick

### 5.1 事件

`platform → hit_scene → 原语 on_event → Effect / UiEvent 视觉祖先冒泡 → 控件实例 / Component::on`

- 命中与绘制同源：浮层栈逆序优先；同级按 `z_index` 分组回退；文本 / 图片 / 图标
  不参与命中（穿透到父节点）。
- `PointerEvents::None` 是子树语义。
- `PointerEnter/Leave` 的 `target` 是命中节点，不按实例链差过滤；同一控件内换子项也要
  收到进入 / 离开。
- 滚轮符号：正 = 内容上移；平台层负责与 winit 取负换算。
- 焦点只落在 `TextInput`（含被动捕获面）；`Tab` 遍历；模态浮层内只遍历顶层浮层。
- `display: none` 子树整体不可交互：被动捕获面与焦点目标都不进入隐藏子树。

### 5.2 命令

- 原语 / Runtime 产出 `RawCommand`，`target` 是 origin。
- `CommandRouter` 从 target 开始，未消费沿 `WidgetTree` 逻辑父链冒泡；预算
  `MAX_COMMANDS` / `MAX_PENDING`。
- 命令包括 `Click` / `TextChanged` / `SliderChanged` / `Scroll` / `Timer` /
  `ContextClick` / `AuxClick` / `OverlayDismiss` / 拖放命令等。
- `RawCommand::Click { target, key, clicks }`：`clicks` 是同一次按下的连击次数
  （1 = 单击，上限 3，窗口 0.4s，由 Runtime 的 `last_click` 判定）。需要双击语义的控件
  直接读它，不要自建计时器。
- `handler_command` / `handle_event` / `sync_one` / `tick` 四处的派发产物必须同步收口
  （commands / timers / mounts / unmounts），否则批末挂载与投递会被静默丢弃。

### 5.3 tick

- 活跃节点由 `Effect::Wake` 进入 `active_ticks`；`frame_delay()` 返回精确剩余秒数。
- Widget 的 `tick` 每帧推进；原语 tick 只处理帧首已活跃的节点。
- 动画 / 惯性 `Some(0.0)`，插入符 `Some(remaining)`，静止 `None`。

### 5.4 消息（跨线程入口）

后台线程把数据交给界面走 [`Mailbox`](../src/widget/mailbox.rs)，不共享 `Ctx`、不碰 `Dom`：

- `Ctx::mailbox()` 取本实例的邮箱：可克隆、可跨线程；同一实例多次取是同一个队列。
- `Mailbox::send(msg)`：`impl Any + Send`；入队后触发平台唤醒（winit 下对该窗口
  发一次重绘请求，无平台时静等下一帧）。
- 帧内派发点固定：**事件之后、命令之前**。消息直接落给归属实例
  （`Component::message`），不沿父链冒泡。
- 消息本体是 `Box<dyn Any + Send>`：接收方按类型 `downcast_ref` 认领，未认领的消息
  静默丢弃（实例卸载后的消息同样丢弃，与命令的句柄失效契约一致）。
- 消息不携带失效语义：`message` 里直写 DOM，失效由写入点统一上报。
- 派发期 `message` 产出的命令 / 定时器 / 挂载与其它通道一样在批末收口。

### 5.5 布局后回调

- `Ctx::request_after_layout()`：请求本帧布局完成后回调本实例一次；每帧需要都要重新请求。
- `Component::after_layout` 在 `relayout` 之后、渲染之前执行，此时 `bounds()` 已可用。
- 回调契约：只读几何、写像素内容（`set_data` / `set_visual`）；改布局属性要到下一帧生效。
- 回调内产生的损伤由 Runtime 在回调后补一次 invalidation drain，并入本帧渲染。

---

## 6. 失效、损伤与帧流水线

### 6.1 失效

写入点统一经 `Dom`，并由 `dom::invalidate` 分类：

- `layout`：参与 flex 求解的字段变了 → 重排。
- `visual`：只影响像素 → 重画。
- `shape`：文本测量输入变了 → 作废排版缓存。
- `removed`：结构删除的节点（先序），供 Runtime 清理焦点 / 悬停 / 捕获 / 拖放。
- `mask_changed`：遮罩栈变化 → 整窗重画 + 焦点重定域。

### 6.2 损伤

- `Damage` 是**单个物理像素并集矩形**；逻辑矩形进入前必须过 `to_physical`。
- 登记旧 ∪ 新绘制外扩（阴影 / 聚焦环 / 滑块把手）。
- 静止帧 `Damage::take() == None`：不建场景、不光栅化、不 present。

### 6.3 布局脏边界

`layout::dirty::lift` 把脏节点沿父链提升到最近「两轴尺寸已定」祖先；绝对定位节点从父
开始。布局引擎按边界重建 `FlexNode` 子树。

### 6.4 帧流水线

```text
事件 → 消息 → 命令 → tick → run_transitions → drain invalidations → 布局 → 布局后回调 → 渲染
```

顺序不可换。`Runtime::run_frame` 只做编排；交互策略在 `runtime/overlay.rs` 与原语行为。
事件处理集中在 `handle_raw_event`，主循环不再散落策略。

`run_transitions` 在 Widget `tick` 之后、`drain invalidations` 之前推进所有活跃
过渡。每个 transition 每帧累加 `elapsed += dt`，到期自动移出注册表；任一节点仍活跃时
merge `Wake::Now` 确保下一帧继续推进。静止帧零开销：`active_transitions` 表空时
`run_transitions` 零 damage。

#### 过渡系统核心机制

- `VisualStyle.transition_duration`：节点声明的过渡时长（秒）。`0.0` = 无过渡。
- `Dom::set_visual` **三重条件拦截**：`old.transition > 0` && `new.transition > 0` &&
  `has_interpolatable_diff`（background / border_color / border_dash / corner_radius /
  color / opacity 有差异）。三条件都满足时建 `Transition` 进注册表，否则直接写值。
- `Transition` 结构：`start` / `end` / `elapsed` + `tick(dt)` 插值，到期后 `retarget`
  可无缝接下一目标值。
- `TransitionEasing`：Linear / EaseIn / EaseOut / EaseInOut，因子函数 `factor(t)`。
- 注册表与节点字段是同一份事实：新过渡、取消过渡（`Dom::cancel_transition`）、结构删除
  三处一起增删；`run_transitions` 遇到失同步只做 debug 断言，不靠空值兜底「自愈」。

#### 控件 enter-only 不对称规则

所有已迁移控件（`Button` / `Checkbox` / `Switch` / `Tabs`）统一：
hover 进入 0.2s 淡入（`prev=false, cur=true → 0.2`），hover 离开瞬时恢复（其它情况 → 0.0）。
这样 Widget 静止时 `transition_duration = 0.0`，不触发过渡拦截。
pressed / disabled / active 全程关过渡。

### 6.5 结构删除闭环

- `Dom::remove_subtree` 返回 `Removed { nodes, owners }`，并写 `Invalidations.removed`。
- 批末 `remove_owner_cascade`：按归属级联关闭浮层 → 移除逻辑子树与残留 DOM 根。
- Runtime 同帧 `reconcile_removed` 清理焦点 / 悬停 / 捕获 / 按下 / 拖放 / 焦点气泡；
  宿主主动 `Runtime::unmount` 与 `Ctx::remove` 共用这一份收尾，不各自维护一套死指针清理。
- 组件在 `Ctx` 任意写入点删节点都必须走这条闭环，不允许留下悬挂实例或死指针。

---

## 7. 布局、文本与渲染

### 7.1 布局

- Taitank 风格 flex + 简易 Grid（列轨道 `px/fr/auto`，最多 12，行列 gap，span）。
- 引擎值语义、按脏边界重建 `FlexNode`；`Auto == Undefined == NaN`，判定走
  `Length::is_defined()`。
- 文本叶子经 `MeasureProvider` 注入；`layout` 不认识 parley。
- `Layout.subtree` 是命中剪枝的派生包围盒；几何唯一来源是 `layout.bounds()`。
- `Layout::size_is_stable` 以两轴 > 0 判定已布局；合法零尺寸节点在脏边界上会用
  父 / 视口约束重解（已知取舍）。

### 7.2 文本与编辑

- `text` 独占 parley：上下文 / 样式 / 排版 IR / 测量缓存；全 crate 唯一 TLS 上下文。
- `editor` 的 `PlainEditor` 是文本唯一真相；输入框状态（选区 / IME / 撤销 / 剪贴板）
  随 `Node.state` 保留。
- 排版结果单向回流：`MeasureOutput.payload` → `FlexNode.measure_payload` →
  `TextState.shape` → `Element::Text.layout`；绘制期不重新排版。
- 颜色不属于几何：测量用中性色，scene 在绘制边界注入有效色。
- 输入框换行宽度只有一个写入点：`TextEditor::set_wrap_width`。

### 7.3 渲染

- `render` 是纯 IR + 后端：`SceneNode` / `Element` / `FillStrokeStyle` / `Clip` /
  `SceneImage` 等；`render::cpu` 用 vello_cpu 做区域光栅化。
- `Renderer::render(store, frame, region, caret)` 只重画物理区域；`resize` 同时换尺寸与缩放。
- 剔除判据与区域渲染同源；剔除只能跳图元、不能跳子树（子节点可溢出父容器）。
- `FrameBuffer` 全透明；`blit` 是覆盖不是混合；`set_scale` / `resize` 后必须整窗损伤。
- vello 画布边长钳到 `u16::MAX` 且静默截断；超限在根因处断言。

### 7.4 场景与图标

- `scene` 每帧全量重建场景，但只放与重画区域相交的图元。
- 图标几何是归一化 `0..1` 路径，缓存为 `Arc<BezPath>` 共享；缩放 / 平移写在
  `SceneNode.transform`，每帧不复制 `BezPath`。
- 填充型图标在解析期闭合，绘制用 `closed = false`；Message 使用 filled 图标族。
- 文字 / 图片 / 图标不参与命中。

---

## 8. 主题、窗口与平台

### 8.1 主题

- `UiTheme` 是 TDesign token 表（明暗 / 任意覆盖 / 三档阴影 / 全量矢量图标）。
- 主题是共享只读 `Rc<UiTheme>`；切换后下一帧统一 `sync`。
- 切换顺序固定：结构节点 `Baseline` → 控件 `sync` → 重放 XML 样式 → 显隐。
- 绘制层不认识主题；颜色在构建期解析进 `Style`。

### 8.2 窗口与平台

- `platform` 是默认 feature（winit + softbuffer）；一窗口一份 `Runtime` / `Host`。
- `--no-default-features` 时用 `NoHost` 离屏跑完整链路。
- XML 子窗口用 `<Window open vm title width height>`；关窗按 `WindowTicket`。
- WSLg 同时给 Wayland / X11 时，平台层检测到 `DISPLAY` 强制 X11。
- 平台键翻译里 `NamedKey::Space` 必须带可打印文本；被动捕获面默认关 IME。
- 整帧像素内容走 `Runtime::set_background_image`：按物理尺寸 1:1 铺底，不进 DOM。
- `AppHandler::on_resize(ctx, viewport)` 在建窗与每次尺寸 / DPI 变化后调用；
  宿主据此调整自绘内容与终端网格，不用在 `on_frame` 里比较视口快照。

---

## 9. XML 视图与 ViewModel

feature `markup`；未开启时核心库零宏、零 XML 依赖：控件的 `from_xml` 构造函数与
`Attrs` 属性解析组也一并随该 feature 关闭，核心 `widget` 不保留 XML 词汇。

### 9.1 分层

```text
markup → widget / dom
```

`markup` 只做两件事：把 XML **一次性**物化成 DOM 子树；给绑定层一个统一 `Control`
句柄。物化之后所有变化仍由 `Ctx` 直写，没有声明树、没有每帧 diff。

### 9.2 标签与属性

容器：`Div` / `Column` / `Row` / `Grid` / `Center` / `Scroll` / `Card`（子元素进 body）/
`Collapse`（子元素进 content）。

展示：`Text` / `Button` / `Tag` / `Badge` / `Avatar` / `Link` / `Loading` /
`Progress` / `Statistic` / `Divider` / `Alert` / `Empty`。

复合：`Select` / `Tabs` / `List` / `RadioGroup` / `Steps` / `Pagination` / `Breadcrumb`。

表单：`Input` / `InputNumber` / `Switch` / `Checkbox` / `Slider`。

媒体：`Icon`（`name` 取 `dom::Icon` 变体名）。

结构：`if` / `for` / `Dialog` / `Window`。

未接入（用 `Control::node()` 逃生门或纯代码）：`Tree` / `MenuBar` / `MenuItem` /
`Message` / `Image`。未知标签 build 期 panic 并给出标签名 / id。

属性分四类：

- 构造参数：`label` / `placeholder` / `min` / `max` / `step` / `items` / `options` /
  `total` / `page` / `current` / `selected` / `kind` / `title` / `tone` / `variant` / `size`。
- 样式：`padding` / `margin` / `gap` / `width` / `height` / `bg` / `color` / `radius` /
  `font` / `border-color` …；构造后“读-改-写”合并进节点，不整份覆盖。
- 自适应：`fill="viewport"` / `grow` / `align` / `justify`。
- Grid：`columns` / `span` / `display="grid"`。
- 绑定：`text` / `value` / `current` / `page` / `selected` / `on` / `checked` /
  `disabled` / `test` / `open` / `each` / `key`。
- 事件：`on-click` / `on-change` / `on-dismiss` / `on-close`。
- 提示：`tooltip`。

事件属性用连字符（`on-click`），不用 `on:click`（命名空间前缀）。

### 9.3 绑定规则

由字段类型 + 属性名决定，不看标签：

| 属性 | 字段类型 | 写入 |
|---|---|---|
| `text` | `Display` | `Control::set_text` |
| `value` | `String` | `Control::set_str` |
| `value` | 数值 | `Control::set_number` |
| `current` / `page` / `selected` | 数值 | `set_number`（按控件解释成下标） |
| `on` / `checked` | `bool` | `set_bool` |
| `disabled` | `bool` | `set_enabled(!v)` |
| `test`（仅 `<if>`） | `bool` | `set_visible` |

不支持的组合在 `build` 期 panic（报错带标签名），不静默套用。
`Collapse` 的 `expanded` 不可绑定，只能给初始态。

### 9.4 `Ref<T>` 值源

- 普通字段：setter + `u32` 脏位。
- `Ref<T>`：只递增版本号，不生成 setter、不占脏位；`flush` 末尾按版本扫描重放。
- 同一 XML 写法；字段类型决定值源，可混用。
- 支持 `text` / `value` / `on` / `checked` / `disabled` / `test`、`<for each>`、
  `<Dialog open>` / `<Window open>` 以及面板绑定。
- 外部持有同一份 `Ref` 克隆即可跨组件共享；纯代码模式不用 `Ref`。

### 9.5 结构语义

- `<if test="{flag}">`：包装 `Div` 始终存在，只切 `display`，不增删子树。
- `<for each="{rows}" key="id">`：`ListBinder` 按 key 复用行；新增建行、消失删行、
  顺序变化只移动真的变了的行；行内写入幂等，不需要脏位。
- `<Dialog open="{bool}" on-dismiss="Action">`：面板物化一次，开合是 `open_overlay` /
  `close_overlay`；默认居中、按内容定尺寸、带卡片默认样式；`on-dismiss` 决定默认
  `DismissPolicy::All`，否则 `None`。
- `<Window open="{bool}" vm="Type" ... on-close="Action">`：子窗口实体；子窗口 VM 也必须
  `#[view_model(..., ui)]`；关闭是命令，不是反向绑定。
- 根元素必须自带父节点（`Component::build` 里 `create`），根的 id 由 `view.root` 承载，
  不生成 `Control` 字段，不能挂绑定 / 动作。
- 容器默认值（方向 / 对齐 / 背景 token / 滚动条声明）只有一个出处 `ContainerKind`：
  生成的控件与根 / `<Div>` / `<if>` / `<for>` 的结构节点共用它，两条物化路径都不再
  各写一份默认值。结构节点没有控件实例，主题切换由 `Baseline` 重放同一份基线。
- 窗口自适应：根写 `fill="viewport"`，内容区 `<Scroll grow="1">`；容器默认
  `align-items: stretch`。

### 9.6 运行时 API

```rust
pub fn build(cx: &mut Ctx<'_>, xml: &str) -> Built;
pub fn build_in(cx: &mut Ctx<'_>, parent: Element, xml: &str) -> Built;
pub fn dialog_spec(cx: &Ctx<'_>, mask: bool, escape: bool, outside: bool) -> OverlaySpec;

impl Built {
    pub fn root(&self) -> Element;
    pub fn node(&self, id: &str) -> Element;
    pub fn take(&mut self, id: &str) -> Control;
    pub fn owns(&self, cx: &Ctx<'_>, command: &RawCommand) -> bool;
}

impl Control {
    pub fn node(&self) -> Element;
    pub fn content_parent(&self) -> Element;
    pub fn row_node(&self, index: usize) -> Option<Element>;
    pub fn index_of(&self, node: Element) -> Option<usize>;
    pub fn selected_index(&self) -> Option<usize>;
    pub fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>);
    pub fn is_expanded(&self, store: &Dom) -> Option<bool>;
    pub fn set_text / set_str / set_number / set_bool / set_enabled / set_visible;
    pub fn set_value<V: ControlValue>(&mut self, cx: &mut Ctx<'_>, value: V);
    pub fn sync(&mut self, cx: &mut Ctx<'_>);
}
```

`Control` 只做属性绑定、样式重放、显隐与动作映射；控件事件与命令由框架直接派发。
`Built::owns(cx, command)` 用 `RawCommand::key()` 判断命令归属：key 在视图根 DOM
子树里，或命中本视图某个复合控件的行池（`Select` / `Tabs` 选项行会临时搬进独立
浮层）。多视图宿主先定来源视图，再只问该视图的 `action_of`，不靠动作名或视图
顺序回退试探。
`InputNumber` 的 `on-change` 同时覆盖手输文本与步进按钮：点击 `+/−` 时绑定层先步进，
再把结果归一化成 `TextChanged` 调同一个方法。分页器的左右箭头也纳入 `index_of`
（上一页 / 下一页，边界 `None`）；超过 7 页时首尾固定 + 中间省略号。

### 9.7 `#[view_model]` 生成物

```rust
#[view_model(file = "ui/counter.xml", ui)]
#[derive(Default)]
struct CounterVm { count: i64 }
```

- 宏重写结构体，注入 `__weaveui_dirty: u32` 与 `set_xxx`（值变化才置脏）。
- 生成 `{Vm}Commands` trait：XML 每个动作一个方法。
- 生成 `{Vm}Action` 枚举与 `{Vm}View`：
  - 每个 id 一个 `Control` 字段（根除外）；
  - `<for>` 生成 `ListBinder<{Vm}{ForId}Row>` + 行视图 / 行动作枚举；
  - `<Dialog>` 生成浮层视图（打开时才存在）；
  - `<Window>` 生成 `WindowSlot`。
- `ui` 额外生成 `{Vm}Ui`（实现 `Component`）+ `{Vm}App`（实现 `WindowApp`）。
- 用法：

```rust
run_app(CounterVmApp::new(CounterVm::default()))?;
```

### 9.8 命令与同步

- `view.dispatch(cmd, cx, &mut vm) -> bool`：推荐入口；控件自管命令在内部消费，
  其余调用 trait 方法。
- `flush(cx, &mut vm)`：只写脏位对应字段，进入即 `mem::take(dirty)`，可重复调用。
- `apply_all(cx, &vm)`：全量幂等套用；`dispatch` 之后调用方应跟一次。
- `scan(cx, &vm)`：`Ref` 版本扫描（`flush` 末尾也会调用）。
- `handle_command`：手动模式，返回 `CommandFlow<Action>`。
- `action_of`：纯映射，不含控件自管。
- `sync`：主题重放样式与显隐。

脏位规则：一个字段一个 bit（最多 32 个），setter 只在值变化时置位；`each` 的 `Vec`
setter 不比较、永远置位。

### 9.9 关键坑

- `dispatch` 自己不重放绑定；调用方必须跟 `apply_all` 或 `flush`。
- 样式属性是合并写；不要用 `Style::default()` 覆盖已有节点。
- `<if>` 只切 `display`，不重建子树；`<for>` 只按 key 复用行。
- 根元素不能挂绑定 / 动作；需要就包一层容器。
- 事件属性用连字符。
- `Ref` 字段没有 setter；改值用 `set` / `update`。
- 子窗口不与父窗口共享 VM；跨窗口数据显式传递。

---

## 10. 当前能力边界与已知限制

**交互**：文本编辑（选区 / IME / 撤销重做 / 剪贴板 / 按词移动）、拖放（4px 阈值 +
负载）、右键 `ContextClick` 与辅助键 `AuxClick`、滚轮与惯性、滚动条拖动、DPI 缩放、
多窗口、离屏 `NoHost`、命令路由预算。

**主题**：TDesign token 表（明暗 / 任意覆盖）、三档阴影、全量矢量图标、聚焦外发光。

**渲染**：vello_cpu 区域光栅化；`render::backend::Renderer` 是预留 GPU 边界。

**已知限制**：

- `List` 保留全量行（大列表用 `VirtualList`，固定行高）。
- `VirtualList` 不支持可变行高。
- `Tree` 展开 / 收起重建可见行。
- `Drawer` / `Dialog` 面板内部不支持嵌套浮层（overlay root 里不能再 `open_overlay_for`）。
- `TreeSelect` 只做单选、不支持搜索过滤（需自行在 Tree 上加搜索行）。
- `Table` MVP：无滚动、无排序、无行选择、无列宽拖拽。
- `TagInput` MVP：Close 图标纯视觉、不支持 backspace 删除、只从末尾 append。
- `Link` hover 变色，无下划线；hover 色 = brand hover 色。
- 损伤是单矩形并集：相距很远的两处同时变化会退化为较大重画。
- 布局脏边界内整棵子树重建（`FlexNode` 不复用）。
- `Layout::size_is_stable` 零尺寸启发式的已知取舍。
- markup 未支持 `Tree` / `MenuBar` / `MenuItem` / `Message` / `Image` / `VirtualList` 标签。
- `<Dialog>` 只能放主视图；面板里不支持 `<for>`。
- `<Window>` 只能放主视图；子窗口不支持内联内容。
- 过渡系统目前只有 `Button` / `Checkbox` / `Switch` / `Tabs` 迁移到 enter-only 规则；
  新控件如 `Drawer` / `TreeSelect` overlay 开合动画尚未接入。
- `tdesign_icons.rs` 是约 1 MB 生成静态表，影响编译时间；运行时几何已用 `Arc` 共享。
- `CJK` 文本会触发 parley 缺断行数据警告；做中文前先解决 segmentation 数据。

---

## 11. 关键不变量速查

- **单一真源**：结构 / 样式 / 原语状态 / 几何只在 `Dom`；逻辑父子只在 `WidgetTree`。
- **唯一写入口**：业务经 `Ctx`；写入权 = 自己的逻辑子树。
- **失效由写者报告**：`Invalidations` / `Effect` 汇入同一 `Damage` / `layout_dirty`。
- **帧顺序固定**：事件 → 消息 → 命令 → tick → run_transitions → drain invalidations →
  布局 → 布局后回调 → 渲染；静止帧零开销。
- **损伤是单个物理矩形并集**；逻辑矩形先 `to_physical`；`blit` 覆盖不是混合。
- **几何唯一来源**：`layout.bounds()`；`Layout.subtree` 只用于命中剪枝。
- **文本单向回流**：测量排版 → `TextState.shape` → 绘制复用；绘制期不重排。
- **浮层是句柄**：独立根 + 独立 Layer；遮罩只是命中屏障；归属由 `root.owner` 解析。
- **`z_index` 只同级生效**；跨容器层级走 `push_layer`。
- **`Auto == Undefined == NaN`**；判定走 `is_defined()`。
- **结构删除闭环**：级联浮层 → 移除实例 / 残留根 → Runtime 收尾死指针。
- **主题切换顺序**：Baseline → 控件 sync → 重放 XML → 显隐。
- **`frame_delay()` 返回精确剩余秒数**；不要在重画回调里无条件 `request_redraw`。

---

## 12. 验证

```bash
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo check --no-default-features --all-targets
cargo check --examples --all-features
```

示例：

```bash
cargo run --example counter
cargo run --example xml_counter --features markup
cargo run --example gallery
cargo run --example xml_gallery --features markup
```
