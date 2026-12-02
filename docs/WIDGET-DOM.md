# weaveui 架构规格（全 retained / DOM 直写）

> 版本：`v0.0.2`
> 状态：**与实现同步**。本文是 retained 架构的唯一权威规格；XML 视图与 ViewModel
> 绑定见 `docs/XML-MVVM.md`。控件身份与事件派发的未决方案见
> `docs/CONTROL-ROUTING.md`（设计评估，不是已实现契约）。实现与本文冲突时先改本文，
> 并在文末「偏差记录」留痕。

---

## 0. 一句话

业务组件实现 `Component`，持**不透明的 `Element` 句柄**直写 DOM（类似 HTML / Win32）。
DOM 是结构、样式、原语状态与几何的唯一真源；没有声明树、没有 Reconciler、没有 key。
事件沿 DOM 祖先链冒泡，按「所属实例」去重投递。

---

## 1. 目标与非目标

### 1.1 目标

1. **结构真源唯一**：DOM 树是父子、顺序、样式的唯一真相，不由每帧声明树推导。
2. **直写**：组件用句柄创建 / 插入 / 删除 / 改属性；改完即生效，不经过 diff。
3. **失效由写者上报**：每次写入都走同一个入口，产生 `layout` / `visual` / `shape` 失效，
   下游不重新比较快照反推变化。
4. **寻址用句柄**：点击、悬停、浮层、复合控件的行，全部用 `Element` 比较；没有 key 体系。
5. **保留下层不变量**：排版单向回流、损伤单矩形、`frame_delay` 精确秒数、静止帧零开销、
   几何只有一份（`geom`）、parley 只有一份（`text`）。

### 1.2 非目标

- 不做每帧重建的声明树与全树 Reconciler；XML 只在 `build` 期物化一次。
- 不做响应式属性图（Slint 式依赖追踪）：普通 VM 字段由生成的 setter 显式记脏位；
  `markup::Ref<T>` 字段改用版本号 + 帧末扫描（无节点级闭包，见 `docs/XML-MVVM.md §4.3.1`）。
- 不做节点级闭包回调（`Rc<RefCell>` 再入）；业务事件走命令。
- 不保留旧 `Decl` / `ViewTree` / `Reconciler` / key API 的任何兼容层。

---

## 2. 分层与依赖

```text
widget     组件层（框架：Ctx / 实例表 / 路由 / 主题；controls/：具体控件）  ← 用户唯一实现面
   ↓ Ctx（唯一写入口：owner 校验 + 写入即上报失效）
dom        Node / 写 API / 失效 / 原语行为 / 命中    ← 结构、样式、状态、几何的唯一真源
   ↓ 只读
layout     flex 求解（只读 dom，写几何）
scene      场景构建 + 区域渲染（只读 dom）
runtime    组合根（事件、焦点、捕获、失效聚合、上屏）
   ↓
geom / text / render / platform
```

硬约束由 `tests/architecture.rs` 守卫（逐文件扫描 `crate::<module>` 引用，白名单之外一律失败）：

- `dom` 不得依赖 `layout` / `scene` / `runtime` / `widget` / `platform`。
- `layout` 不得依赖 `text` / `editor` / `widget` / `runtime` / `scene`。
- `scene` 不得依赖 `runtime` / `widget` / `platform`。
- `widget` 不得依赖 `runtime` / `platform` / `scene`。
- `runtime` 不得依赖 `platform`；`platform` 是最外层。
- `src/id.rs` 是叶子（`NodeId` / `WidgetId`），不得引用任何 crate 模块。
- `window` 只允许在 `#[cfg(feature = "winit")]` 下重导出 `platform` 的启动器。

---

## 3. 核心对象

### 3.1 Node 与 Element

```rust
pub struct Node {
    pub(crate) data: NodeData,          // 原语载荷
    pub(crate) layout_style: LayoutStyle,  // 布局属性：只走重排通道
    pub(crate) visual: VisualStyle,        // 视觉属性：只走重绘通道
    pub(crate) state: State,            // 原语状态（只有行为层写）
    pub(crate) layout: Layout,          // 几何（只有布局引擎写）
    pub(crate) parent: Option<Element>,
    pub(crate) children: Vec<Element>,  // 顺序即绘制序
    pub(crate) owner: Option<WidgetId>,
    pub(crate) tooltip: Option<Arc<str>>,
}

pub enum NodeData {
    Div,
    Text { content: Arc<str>, font: FontSpec },
    TextInput { initial: Arc<str>, placeholder: Arc<str>, font: FontSpec,
                multiline: bool, secure: bool, passive: bool, ime: bool,
                placeholder_color: Option<Color>, selection_color: Option<Color> },
    Scroll { axis: ScrollAxis, scrollbar: ScrollbarDecl },
    Slider(SliderSpec),
    Image { data: ImageData, fit: ImageFit, quality: ImageQuality },
    Icon { icon: Icon, size: f64 },
}
```

**`Element` 是对外的节点身份**：`#[repr(transparent)]` 包装 `NodeId`，字段私有，
只能由 `Ctx` 产生、原样传回。`NodeId` 是 `Dom` 内部 slotmap key（带代际），
`pub(crate)`，不出现在任何公开 API 的签名里。

`Layout` 除 `origin / size / content_size` 外还带 `subtree: Rect`（自身与全部后代的
布局盒并集），由布局写回时自底向上累加，供命中做空间剪枝。

### 3.2 两棵树：视觉树与逻辑树

```text
Dom（视觉树唯一真源）
  Node { data / style / state / layout, parent / children, owner }
  root: Element               主树根（固定一个不可删除的 Div）
  overlays: Vec<OverlayEntry> 浮层栈（顺序即层级）
  pending: Invalidations      本帧累积的失效

WidgetTree（逻辑树唯一真源）
  WidgetSlot { widget: Box<dyn Widget>, root: Element,
               parent: Option<WidgetId>, children: Vec<WidgetId> }
  roots: Vec<WidgetId>
```

- 视觉父子、绘制顺序、命中与几何只在 `Dom`。
- 实例身份、生命周期与逻辑父子只在 `WidgetTree`；`children` 是逻辑边的唯一来源，
  `parent` 是同一批唯一写入口（`flush` 入表 / `remove_instance`）同步维护的 O(1) 反查缓存，
  debug 下由 `parent_of` 校验两者一致。
- `Node.owner` 是视觉节点到逻辑实例的绑定，不是第三棵树。
- 结构删除的 `Removed.owners` 只负责报告「哪些实例的根没了」，不参与父子推导。
- `Dom` 同时把被删节点（先序）写进 `Invalidations.removed`：运行时据此清理焦点 /
  悬停 / 捕获 / 拖放等「当前目标」指针。实例清理走 `Removed.owners`，两者各管各的。

没有第三棵树，没有中间表示，没有每帧 diff。

### 3.3 数据归属

| 数据 | 真相 | 写者 |
|---|---|---|
| 视觉结构（父子、顺序） | `Dom` 的 `parent / children` | 归属实例（经 `Ctx`，受逻辑作用域约束） |
| 逻辑结构（实例组合） | `WidgetTree.children` | `Ctx::mount / unmount`，批末入表 |
| 样式、文本/图片/图标内容 | `Node.data` / `Node.style` | 归属实例（经 `Ctx`） |
| 视觉状态（hover/pressed/focused/disabled 的样式结果） | 实例字段 → `Node.style` | 实例（`on` / `sync`） |
| 滚动偏移、输入文本/光标/选区、滑块值、排版缓存 | `Node.state` | 原语行为 + 窄写 API |
| 几何 | `Node.layout` | 布局引擎（唯一写者） |
| 焦点、指针捕获、按下点、悬停目标、连击、损伤、帧缓冲 | `Runtime` | `Runtime` |
| 业务状态 | 实例字段 | 实例 |

---

## 4. 用户面契约

### 4.1 Component

用户只实现 `Component`：

```rust
pub trait Component: Any + 'static {
    /// 只调用一次：建立自己的 DOM 子树，返回根节点句柄。
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;

    /// 节点级输入事件：沿 DOM 祖先链投递，返回是否处理。
    fn on(&mut self, _event: &UiEvent, _cx: &mut Ctx<'_>) -> EventFlow { EventFlow::Pass }

    /// 幂等重写：主题 / 缩放 / 外部因素变化时把当前值重新写一遍。
    fn sync(&mut self, _cx: &mut Ctx<'_>) {}

    fn command(&mut self, _cmd: &RawCommand, _cx: &mut Ctx<'_>) -> bool { false }
    fn tick(&mut self, _dt: f64, _cx: &mut Ctx<'_>) {}
    fn drag_payload(&self, _el: Element) -> Option<DragPayload> { None }
    fn accepts_drop(&self, _el: Element, _payload: &DragPayload) -> bool { false }
}
```

运行时只认内部契约 `Widget`（不导出，签名与 `Component` 同构）。`ComponentAdapter`
逐方法转发，因此全库只有一套生命周期；视觉结构归 `Dom`，逻辑实例树归 `WidgetTree`。
宿主用 `Runtime::component_mut::<T>(id)` 取回业务状态。

挂载入口：`Runtime::mount(component) -> WidgetHandle { id: WidgetId, root: Element }`；
子组件用 `Ctx::mount(parent, component)`。

### 4.2 Ctx（唯一写入口）

```rust
impl Ctx<'_> {
    pub fn widget_id(&self) -> WidgetId;
    pub fn parent_id(&self) -> Option<WidgetId>;
    pub fn theme(&self) -> &UiTheme;
    pub fn theme_shared(&self) -> Rc<UiTheme>;      // 跨 &mut self 借用时用

    // 原语写面（装配错误应当被 debug 断言拦住）
    pub fn create(&mut self, data: NodeData) -> Element;
    pub fn create_child(&mut self, parent: Element, data: NodeData) -> Element;
    pub fn append(&mut self, parent: Element, child: Element);
    pub fn insert_before(&mut self, parent: Element, child: Element, before: Option<Element>);
    pub fn remove(&mut self, node: Element);
    pub fn set_layout(&mut self, node: Element, layout: LayoutStyle);
    pub fn set_visual(&mut self, node: Element, visual: VisualStyle);
    pub fn set_data(&mut self, node: Element, data: NodeData);
    pub fn set_text(&mut self, node: Element, text: impl Into<Arc<str>>);
    pub fn set_value(&mut self, node: Element, value: &str);
    pub fn set_slider(&mut self, node: Element, value: f64);
    pub fn set_tooltip(&mut self, node: Element, text: Option<Arc<str>>);

    // 组件级语法糖（全部落到 create / create_child）
    pub fn div(&mut self) -> Element;
    pub fn div_in(&mut self, parent: Element) -> Element;
    pub fn column(&mut self, parent: Element, gap: f64) -> Column;
    pub fn row(&mut self, parent: Element, gap: f64) -> Row;
    pub fn center(&mut self, parent: Element) -> Center;
    pub fn text(&mut self, parent: Element, content: impl Into<Arc<str>>) -> Text;
    pub fn text_with(&mut self, parent: Element, content: impl Into<Arc<str>>, font: FontSpec) -> Text;
    pub fn button(&mut self, parent: Element, label: impl Into<Arc<str>>) -> Button;

    // 局部样式修改（读-改-写，不覆盖其它字段）
    pub fn edit_layout(&mut self, node: Element, edit: impl FnOnce(&mut LayoutStyle));
    pub fn edit_visual(&mut self, node: Element, edit: impl FnOnce(&mut VisualStyle));

    // 窄读口
    pub fn value(&self, node: Element) -> Option<String>;
    pub fn slider(&self, node: Element) -> Option<f64>;
    pub fn bounds(&self, node: Element) -> Option<Rect>;
    pub fn kind(&self, node: Element) -> Option<Kind>;
    pub fn owner_of(&self, node: Element) -> Option<WidgetId>;

    // 编排
    pub fn post(&mut self, cmd: RawCommand);
    pub fn post_to_parent(&mut self, cmd: RawCommand);
    pub fn mount(&mut self, parent: Element, component: impl Component) -> WidgetHandle;
    pub fn unmount(&mut self, handle: WidgetHandle);
    pub fn wake_in(&mut self, seconds: f64, tag: u64);
    pub fn open_overlay(&mut self, spec: OverlaySpec) -> OverlayHandle;
    pub fn close_overlay(&mut self, handle: OverlayHandle);
}
```

`Ctx::node`（只读 `&Node` 快照）与 `mount_control`（挂载控件实例）是 **crate 内部**的；
业务面用 `bounds` / `kind` / `value` / `slider` 这组窄读口。

浮层有两个公开入口：`open_overlay(spec)` 归自己，`open_overlay_for(owner, spec)` 代逻辑
子树内的实例开层（`owner` 取 `WidgetHandle::id`）。后者的 dismiss 回投给 `owner`、随它卸载
级联关闭，宿主因此可以替子控件开下拉 / 菜单而不接管它的关闭决策。

**写入权 = 自己的逻辑子树**（自己 + 全部逻辑后代）：宿主的句柄 setter 直接写控件节点，
控件自己的 `sync` 写自己的节点；子写父、兄弟互写仍在 debug 下 panic。
`remove` 只能删本子树内的节点，控件根必须走 `unmount`（删除自己的根由 `Ctx` 直接断言拒绝）；
`insert_before` 同时校验**目标容器与子节点**，跨实例搬运节点同样会被拒绝。

修改已有节点只有三条路：`set_layout`（只重排）、`set_visual`（只重绘）、
`edit_layout` / `edit_visual`（读-改-写）。`Style` 只是**构造值**——新建节点时一次性给
默认样式，公开面没有把它整份写回已有节点的入口，因此「只改颜色却带进布局默认值」
在类型上不可能发生。

### 4.3 控件形态

控件的用户面仍是**构造函数 + 值句柄**；需要自动事件派发与主题同步的控件，在值句柄
背后额外持有一个 `WidgetTree` 实例：

```rust
// 用户面：轻量、可 Copy，不含状态机
pub struct Button {
    id: WidgetId,
    pub root: Element,
}

// 实例表：状态机 + 内部零件
pub(crate) struct ButtonWidget {
    root: Element,
    label: Element,
    hovered: bool,
    pressed: bool,
    disabled: bool,
}

impl Button {
    pub fn build(cx: &mut Ctx, parent: Element, label: &str) -> Self;
    pub fn set_label(&self, cx: &mut Ctx, text: &str);      // 直接 cx.set_text
    pub fn set_disabled(&self, cx: &mut Ctx, disabled: bool);
    pub fn handle(&self, cx: &Ctx<'_>) -> WidgetHandle;      // 全部值句柄统一有
}
```

**所有值句柄都暴露 `handle(cx) -> WidgetHandle`**：句柄只存 `root`，实例 `id` 由
`Node.owner` 反查（`Ctx::handle_of`），不保存第二份身份——复制一份 id 才会出现
「工具路径伪造 id」这类错。给任意控件配浮层时写
`cx.open_overlay_for(button.handle(cx).id, OverlaySpec::anchored(button.root))`，
卸载写 `cx.unmount(button.handle(cx))`。

`Grid::configure` 这类操作既有节点的工具路径不挂新实例，节点归调用方，所以
`handle(cx)` 返回的就是调用方实例（`root` 是那个节点），不要拿它去 `unmount`。

**句柄直接写 DOM，没有属性消息通道**：`set_label` 就是一次 `cx.set_text(label, ..)`，
`set_variant` 这类影响样式的配置改完共享状态后立即重绘。实例只保留瞬时交互态
（hover / pressed / focus），持久语义（disabled、checked、expanded、selected）住 DOM，
两边都从节点现状读回。控件 `sync` 一律用 `edit_*`，只改自己托管的字段。
`EventFlow::Handled` 表示「停止冒泡」，只写视觉态的控件返回 `Pass`。

迁移状态：全部控件都是「值句柄 + 隐藏实例 + 直写 DOM」；`Ctx::tell` / `PendingTell` /
`Widget::apply_msg` / `StyleMsg` 已删除，markup 也不生成事件 / 命令转发。
浮层统一按归属实例开：`open_overlay` / `open_overlay_for`，`OverlayDismiss` 回投给 owner。

有业务状态、生命周期或子组件的才实现 `Component`（等价 Qt / Win32 自定义控件）。

复合控件的约定：

- `MenuItem`：触发器 + 浮层菜单项。点项后控件自己收起，宿主用
  `MenuItem::on_command` 得到 `MenuItemAction::Selected(index)`。
- `MenuBar`：一组 `MenuItem` 的互斥编排，选中项通过
  `MenuBarAction::Selected { menu, item }` 交给宿主。
- `Pagination`：固定槽位池 + 逐页按钮，宿主用 `page_root` / `index_of` 认领点击。
- `Tabs` / `List` / `Tree` / `RadioGroup`：行是真实节点，选中 / 悬停都按行句柄比较。
- `VirtualList`：行池固定，`RawCommand::Scroll` 把它重绑到新的逻辑下标；位置由上下两个
  占位块撑起，内容总高恒为 `行数 × 行高`，滚动范围不需要额外维护。

### 4.4 事件与命令

```text
UiEvent（输入事实，可冒泡、可处理）
  命中/捕获/焦点 → 沿 DOM 视觉祖先链投递 → 控件 / Component::on → Pass / Handled
  → 实例在事件里显式写 DOM（Button 写 hover/pressed 样式）

RawCommand（业务事实，沿逻辑树冒泡）
  原语/运行时确认 → Click / TextChanged / SliderChanged / Timer …
  → CommandRouter 从 target 投递
  → 未消费时沿 WidgetTree 逻辑父链上行；target 永远是 origin
  → 业务组件按 key / 当前接收者认领
```

节点级事件种类见 `UiEventKind`：`PointerEnter` / `PointerLeave` / `PointerDown` /
`PointerUp` / `PointerMove` / `Wheel` / `GotFocus` / `LostFocus`。同一事件里每个实例
只收一次，避免父实例拥有多个祖先节点时重复投递。Enter / Leave 带的是命中节点，
**不按实例链差过滤**：同一实例内换子项（列表换行）也必须让控件知道是哪一项。
`EventFlow::Handled` 只停止实例链的继续投递；原语行为在组件之前已经派发完，
组件无法用 Handled 取消原语已产生的事实。

命令冒泡：

- `RawCommand::target` 保持最初落点，冒泡不调用 `with_target` 改写事实；
- 当前接收者由路由游标表示，实例里用 `cx.widget_id()` 判断「是否轮到我」；
- `Component::command` 返回 `true` 表示「到此为止」，不再继续冒泡；
- `Ctx::post_to_parent` 仍是显式重定向；普通命令不需要再手工转给父级。

```rust
fn command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> bool {
    let RawCommand::Click { key: Some(key), .. } = cmd else { return false; };
    if *key != self.button.root { return false; }
    self.button.set_label(cx, "已提交");
    true
}
```

---

### 4.5 布局：Flex 与简易 Grid

布局层提供两种 `Display`：`Flex`（默认）与 `Grid`。Grid 是**表单型二维对齐能力**，
不是完整 CSS Grid：它只实现行优先自动放置、`px / fr / auto` 列轨道、隐式行、
行列 `gap`、跨列 / 跨行、轨道对齐；不做命名区域、subgrid、`minmax() / repeat()`、
基线跨行。上限 12 列（`GridTracks::MAX`），覆盖表单与页面分栏的常见形态。

声明面（`dom::LayoutStyle`）：

- `grid_columns: GridTracks`：列轨道；空轨道视为一个 `Auto` 列。
- `grid_item: GridItem`：子项 `column_span` / `row_span`（默认 1/1）。
- `gap` 同时作为列间距（`width`）与行间距（`height`）。

求解规则（唯一实现在 `layout::grid`）：

1. 按 DOM 子节点顺序行优先自动放置，跳过已占用格；放不下就换行。
2. `px` 轨道取定值，`auto` 轨道取占用它的子项测量最大宽，`fr` 轨道分剩余空间；
   宽度未定时 `fr` 退化为 `auto`。
3. 行高全部隐式：取行内子项测量最大高；跨行子项的高度均摊到覆盖的行。
4. 剩余空间按 `justify_content` / `align_content` 的 Start / Center / End / Stretch
   对齐；其余分配模式按 Start 处理。
5. 子项在格内按 `align_items` / `align_self` 对齐，默认拉伸填满格子。

Grid 与 Flex 共用同一棵 `FlexNode` 求解树和同一份 `write_back`：几何仍然只写回
`Node.layout`，文本排版载荷仍由 `MeasureProvider` 产生后单向回流，绘制期不重新排版。
`grid_columns` / `grid_item` 纳入 `invalidate::between` 的重排分类；脏边界仍由
`layout::dirty::lift` 收敛，Grid 容器本身即边界。

`Column` / `Row` / `Grid` 提供 `child(cx, |cx, parent| ...)`、`child_element` 链式语法糖，
`Grid` 另有 `span_child`。它们只负责把子项挂到容器根，不保存子项列表、不改变归属与
失效路径：DOM 仍是唯一真源，链式写法只是省掉手写 `parent` 参数。

---

## 5. 关键机制

### 5.1 失效不可能被忘掉：四道闸

1. **类型层**：`Node` 字段 `pub(crate)`，`&mut Node` 不出 `dom`；不存在「改了但没上报」
   的语法可能。业务面只能经 `Ctx` 写入。
2. **单一分类表 + 两条写通道**：`set_layout` 只产生重排、`set_visual` 只产生重绘，
   `set_data` 单独比较数据；三者的判断都落在 `dom::invalidate`，控件无权自创。
3. **调试期一致性检查**：`Dom` 在 debug 下记录写入，帧末断言「有写入的节点要么在
   layout 脏链上、要么在 damage 里」。
4. **幂等 `sync`**：拿不准的地方调一次 `sync` 全量重写；`set_*` 内部仍走 diff，
   不会放大损伤。主题 / 缩放 / 外部抓改都走这条，不存在第二套机制。

### 5.2 挂载、卸载与结构删除闭环

```text
派发期：ctx.mount(parent, component)
  → reserver.reserve() 得到真 WidgetId
  → 立刻 build（Ctx 换 owner）→ 得到 root: Element
  → dom.attach(parent, root)，返回 WidgetHandle（id 与 root 均可用）
批末 flush：removed → unmounts → mounts → actions
  → insert_reserved(id, WidgetSlot { widget, root, children: [] })
  → 在父 slot 的 children 追加 id
  → 投递向上动作（`on_child_action`），有界轮数防自激
```

- **卸载**：`Ctx::unmount` / `WidgetTree::unmount_recursive` 按**逻辑子树**递归回收实例，
  再删 DOM 子树；浮层归属按逻辑子树筛选，并迭代到不再发现新的 owner。
- **结构删除有两个入口，必须都闭环**：`Dom::remove_subtree` 返回
  `Removed { nodes, owners }`，`Ctx::remove` / `Ctx::close_overlay` 把「随结构消失的
  其它实例」（排除自己）移交批末清理。`Removed.owners` 只报告实例消失，不反向推导父子。
- 批末清理走 `WidgetTree::remove_owner_cascade`：先按归属级联关闭浮层（浮层是独立根，
  不在被删子树里），再移除逻辑子树与残留 DOM 根（`mount_hidden` 的持有根挂在主树根下）。
  运行时一侧据 `Invalidations.removed` 清掉指向死节点的焦点 / 悬停 / 捕获 / 拖放。

### 5.3 浮层

`Dom.overlays: Vec<OverlayEntry { root: Element, spec }>`。顺序即层级，命中逆序，
遮罩是命中屏障。策略在 `dom/overlay.rs` + `runtime/overlay.rs`（纯函数），身份就是
`root`；归属不另存字段——关闭请求的落点由 `root` 的 `owner` 解析。实例卸载级联关闭。

开层有两个入口：`Ctx::open_overlay(spec)` 归自己，`Ctx::open_overlay_for(owner, spec)`
代逻辑子树内的实例开层（控件句柄用）。`OverlayHandle` 带 `owner`；关层只清理浮层内容里
挂载的子实例，浮层根自己的 owner 不算「随结构删除而消失」。

悬停气泡由 `runtime/tooltip.rs` 自建一层浮层（`owner` 为空的孤儿节点），
`Tooltip` 自己管延时、锚定与开关，`Runtime` 只在帧边界调两次。

### 5.4 主题与 DPI

`set_theme` / 字体变化：按 `WidgetTree` 逻辑**后序**（子先父）遍历，先对所有实例调
`sync`（结构节点在 `markup` 层有自己的 `Baseline` 重算），宿主随后重放 XML 样式与显隐，
保证覆盖值落在控件基线之后。`build` 里不存主题，`sync` 从 `cx.theme()` 取，杜绝缓存旧值。
DPI 变化：视口尺寸变 → 全量重排 + 整窗损伤。

### 5.5 帧流水线

```text
事件 → 命中/原语 → 命令路由（逻辑树冒泡）→ 组件写入 DOM（即时上报）
    → 批末 flush 挂载/卸载/动作 → tick → drain 失效 → 布局 → 渲染
```

没有「重建」阶段：失效在写入那一刻产生，帧末只 drain；静止帧是「无失效 + 无活跃 tick
→ 不布局、不光栅化、不 present」。

### 5.6 命中与损伤

- **命中只对指针事件求值**；按键 / IME / 编辑动作只需要「栈顶浮层」一个事实。
- **空间剪枝**：祖先链无变换时，用 `Layout.subtree` 与指针做包含判断，跳过无关分支；
  有变换时退回全遍历（布局盒与命中位置不在同一空间）。
- **损伤是单个物理像素并集矩形**：`Damage::take() == None` 即静止帧。
  逻辑矩形进 `Damage` 前必须过 `to_physical`；剔除判据与 `render_scene_region` 同源。

---

## 6. 参考架构对照

### 6.1 四条正交轴

| 轴 | A 端 | B 端 | 本方案 |
|---|---|---|---|
| 结构真源 | retained 树（Win32/Qt/WPF/GTK3/DOM） | 每帧重建（React/Flutter/Xilem/egui/iced） | **A** |
| 状态→视图 | push：命令式补丁（Win32/Qt） | pull：纯函数 diff / 立即模式 | **push** |
| 失效判定 | 手动 `InvalidateRect` / `update()` | 自动（CSS 引擎、Slint 依赖图、diff） | **手动但机制化** |
| 事件寻址 | 节点句柄 / HWND | 路径 key、闭包（egui） | **句柄** |

### 6.2 Win32 语义映射

| Win32 | 本设计 |
|---|---|
| `HWND` 树 | `WidgetTree` + 每实例的 `root: Element` |
| `HWND` | `dom::Element`（内部是带代际的 slotmap key） |
| `CreateWindowEx` | `build()` 里 `cx.create(..)` / `cx.append(..)` / `cx.div()` |
| `SetWindowText` / `SetWindowPos` | `Dom::set_text` / `set_layout` / `set_visual`（经 `Ctx`） |
| `InvalidateRect` 累积 | `Dom` 内部累计 `Invalidations`，帧末 drain |
| `WM_PAINT` | 增量布局 + 区域光栅化 |
| `WM_COMMAND` 的 id | `RawCommand::Click { target: WidgetId, key: Option<Element> }` |
| `WndProc` | `Component::command` / `Component::on` |

### 6.3 借鉴点

| 库 | 借鉴 | 不借鉴 |
|---|---|---|
| Win32 | 句柄、即时写入、invalid 累积、消息处理中可以改结构 | 无布局引擎、paint 与平台耦合 |
| Qt Widgets | 两条独立失效通道（重绘 / 重排） | QWidget 把业务与视觉揉成一个类 |
| WPF / Avalonia | routed events（沿树冒泡、可 `Handled` 停止） | 依赖属性系统 |
| Slint | 细粒度失效方向 | 属性依赖图运行时 |
| 浏览器 DOM/CSS | `appendChild` / `style` / 事件冒泡 / needsLayout + needsPaint 向上冒泡 | 匿名盒、字符串 selector、样式级联 |
| Flutter | Element/RenderObject 层保留，静止帧零开销 | 每帧 `build()` 重建 |

---

## 7. 风险与护栏

| 风险 | 护栏 |
|---|---|
| 漏报失效（最大风险） | 5.1 四道闸；像素回归；debug 断言 |
| 悬挂句柄 | slotmap 代际；读返回 `None`；卸载级联；派发前 `contains` |
| 结构删除绕过实例表 | `Removed.owners` 移交批末清理（5.2） |
| 事件中途结构变更 | 允许（Win32 语义），派发前校验目标存活；结构变更只在自己子树内做 |
| 主题切换漏刷 | 统一 `sync` DFS；markup 结构节点走 `Baseline` 重算 |
| 布局脏边界规则走散 | `layout::dirty::lift` 只保留一份 |
| 反向依赖回潮 | `tests/architecture.rs` 白名单守卫 |
| 样式被整份覆盖 | 修改已有节点一律用 `edit_layout` / `edit_visual` |

---

## 8. 已定决策

1. **控件形态**：构造函数 + 值句柄为主；需要自动派发 / 同步的控件在句柄背后持有隐藏实例。
   只有有状态 / 生命周期的业务单元才实现 `Component`。
2. **事件交付**：命令 + `Element` 比较；不引入节点级闭包。
3. **`Widget` 不导出**：用户面只有 `Component`，运行时契约藏在 `widget` 内部。
4. **`sync` 保留**：主题 / 外部改动的唯一兜底。
5. **句柄不透明**：业务面只出现 `Element`，`NodeId` 是 crate 内部类型。
6. **无 `Mount` 类型**：`Ctx` 的参数/返回已全是 `Element`，再加一层只会多一个借用层。
7. **原地替换**：不做兼容层；破坏性改动同步更新调用点、测试与文档。
8. **视觉树与逻辑树分离**：视觉结构归 `Dom`，实例组合归 `WidgetTree`；两边各自只有一份，
   `Node.owner` 只是绑定。`Widget` 不承担 measure / arrange / paint / hit。

---

## 9. 当前状态与能力边界

**已具备**：

- 全 retained 单路径；`Component` + `Ctx` + `Element`；`WidgetTree` 逻辑树 + `Dom` 视觉树。
- 控件（命名对齐 TDesign）：`Text` / `Button` / `Column` / `Row` / `Center` / `Space` /
  `Divider` / `Tag` / `Progress` / `Checkbox` / `Switch` / `RadioGroup` / `Tabs` / `List` /
  `VirtualList` / `Tree` / `Select` / `MenuItem` / `MenuBar` / `Slider` / `Scroll` / `Message` /
  `Loading` / `Alert` / `Avatar` / `Badge` / `Breadcrumb` / `Card` / `Collapse` / `Empty` /
  `Link` / `Pagination` / `Statistic` / `Steps` / `Input` / `InputNumber`。
- 主题：TDesign token 表（浅色 / 深色 / 任意覆盖）、三档阴影、全量图标。
- 输入：选区 / IME / 撤销 / 剪贴板 / 按词移动；拖放；右键与辅助键。
- 浮层：居中 / 顶居中 / 锚定 / 指定坐标四种放置，遮罩是命中屏障，
  `OverlayDismiss` 回投给声明者；同屏多个顶居中浮层按声明顺序纵向堆叠
  （间距 = 前一条实际高度 + 8px），关闭后后面的自动上移。
- 渲染：vello_cpu 区域光栅化；`Renderer` trait 预留 GPU 后端。
- 宿主：winit + softbuffer（多窗口）、离屏 `NoHost`；`--no-default-features` 可用。
- XML 视图与 ViewModel（`markup`）：物化一次，之后仍由组件直写。

**已知取舍**（详见偏差记录）：

- `List` 保留全量行；大列表用 `VirtualList`（固定行高，只挂可见行 + 缓冲）。
- `VirtualList` 目前是固定行高；可变行高需要前缀和与二分查找，尚未做。
- `Tree` 展开 / 收起重建可见行。
- 损伤是单矩形并集：相距很远的两处同时变化会退化为一次较大的重画。
- 布局脏边界内是整棵子树重建（`FlexNode` 不复用）。
- `tdesign_icons.rs` 是约 1 MB 的生成静态表，影响编译时间；运行时几何已用 `Arc` 共享，
  不再按帧复制 `BezPath`。
- `Layout::size_is_stable` 以「两轴 > 0」判定已布局：合法零尺寸节点在脏边界上会退回
  父 / 视口约束重新求解。暂不引入 `solved` 标志（会改变零尺寸节点的重排结果，收益不足以
  覆盖风险），遇到真实场景再补。
- 控件层仍有一部分同构样板（hover 状态机、行样式）。
- 控件迁移：`Button` / `Checkbox` / `Switch` / `Link` / `Tag` / `Badge` / `Loading` /
  `Input` / `InputNumber` / `Slider` / `Tabs` / `List` / `RadioGroup` / `Breadcrumb` /
  `Collapse` / `Steps` / `Pagination` / `Select` / `MenuItem` / `MenuBar` / `VirtualList` /
  `Tree` / `Progress` / `Alert` / `Avatar` / `Statistic` / `Empty` / `Divider` / `Card` /
  `Row` / `Column` / `Center` / `Space` / `Grid` / `Scroll` / `Text` / `Message`
  已是 Widget 实例（自动事件 / 主题同步 / 属性消息）；
  `B0a–B8` 已完成，markup 不再生成转发。

---

## 10. 历史沿革

0.0.1 之前仓库经历过「声明树 + Reconciler + key」架构，后来整体改为 DOM 直写：
删除了 `view` / `reconcile` / `Decl` / key 体系；随后把业务面从 `Widget` + `NodeId`
收窄为 `Component` + `Element`。当前仓库只剩一条 retained 路径，没有过渡层。

---

## 偏差记录

> 2026-12-02 起，「控件属性消息」（`Ctx::tell` / `PendingTell` / `Widget::apply_msg` /
> `StyleMsg`）已整体删除；下面 2026-12-01 的条目里提到 `tell` / `StyleMsg` 的写法属于
> 当时的历史记录，现行契约见 §4.2 / §4.3。

- 2026-12-02：**Input 对齐 TDesign**。控件与 XML 标签由 `TextField` 改名为 `Input`；
  高度取 `--td-comp-size-m`（32px）、左右内边距 `--td-comp-paddingLR-s`（8px）、1px 边框。
  TDesign 的 `.t-input` 用 `width: 100%`，本布局没有百分比长度，改为建树时给
  `min_width = 180px`（`set_width` 或 XML `width` 会清掉它）；`InputNumber` 内部数字按
  `.t-align-center` 水平居中。
- 2026-12-02：**DOM 直写改造**。写入权从严格 owner 放宽到「自己的逻辑子树」；全部控件
  改为句柄直接写节点，实例只保留瞬时交互态，持久语义（disabled / checked / expanded /
  selected）住 DOM；浮层新增 `Ctx::open_overlay_for(owner, spec)` 与 `OverlayHandle.owner`，
  关层不再把浮层根自己的 owner 判成「随结构删除而消失」；主题同步改为逻辑后序（子先父）。

> 按时间保留每次「实现与规格不一致」的决策。早期条目的类型名与章节号按**当时版本**记录
> （例如命令的 `key` 从 `NodeKey` → `NodeId` → `Element`；"§6.1 四道闸"现在是 §5.1），
> 保留原文以免丢失决策脉络。

- 2026-11-26：**声明层的旧单测随实现一起删除**。`hit` / `layout` / `scene` / `overlay` /
  `event` / `drag` 的单元测试直接构造 `Decl`，`Decl` 删除后它们失去输入；等价行为由
  `tests/widget_*` 的端到端断言承担。这些模块的行为未变，后续可按 `NodeData`
  补回更细的单测。
- 2026-11-26：**命令的 `key` 字段类型从 `NodeKey` 改为 `NodeId`**。`NodeKey` 类型、
  `child_key` / `child_local` / `ROOT_KEY` / `LocalKey` 一起删除；浮层身份就是它的根节点。
- 2026-11-26：**运行时 tooltip 改为 Runtime 自建浮层**（一个 `Div` + 一个 `Text` 节点），
  不再经过 `Popup` 控件；`Dom` 允许 `owner = WidgetId::null()` 的孤儿节点（工具气泡不属于任何实例）。

- 2026-11-26：**P1 的写 API 只落地了 `set_parts`**。`set_data` / `set_style` / `set_interaction`
  等到使用者出现再加（P2 的原语/运行时写入点），避免零消费者的死代码触发 `-D warnings`。
  `set_layout` 已由布局引擎使用；`Node.layout` 仍是 `pub(crate)` 字段，引擎通过 `set_layout` 写。
- 2026-11-26：**`Node` 字段暂时保持 `pub(crate)`**（`layout` / `state` 等），对外部用户只读访问器。
  P3 在 Widget 层成为唯一写者时再收口为 `pub(in crate::dom)`——现在收口只会让内部机械 churn
  提前发生一次，而 P3 会重写这些写入点。
- 2026-11-26：**`Effect` 不删除**。原计划写的是「`Effect` → `Invalidations`」，但原语行为是
  「只改 `State`、不接触 DOM」的纯函数，天然需要一份自己的产出（重绘矩形 / 重排 / 命令 /
  剪贴板 / 唤醒）。保留 `Effect` 作为**行为层报告**，由 Runtime 与 `Dom` 的失效汇入同一个
  `Damage` / `layout_dirty`；最终只有一个累加器，不存在两条下游路径。
- 2026-11-26：**顺手修掉 `TextEditor::set_text` 的排版刷新缺失**。它只清了 IR 缓存、
  没刷新 parley 布局，`layout()` 会命中 "编辑器布局必须是最新" 的断言。此前没有调用方
  程序化写文本，`InputNumber` 一调用就暴露；现在 `set_text` 与 `set_wrap_width` 走同一条
  `drive(|d| { set_width; refresh_layout })`。
- 2026-11-26：**保留式浮层的 `OverlayEntry.owner` 填自身 key**。关闭请求的落点靠
  `OverlayEntry.root` 的 `owner`（= 创建它的 Widget）解析，`owner` 这个 `NodeKey` 字段
  只服务旧的声明式认领；`Dom::overlay_owner` 当前无人使用，P3 末尾与 key 体系一起删。
  遮罩变化由 `Dom::push_overlay/close_overlay` 直接写进 `Invalidations.mask_changed`，
  Runtime 与声明式路径共用同一段整窗重画 + 焦点交出逻辑。
- 2026-11-26：**`widget::Tree` 的展开/收起重建全部可见行**。增量插入子树需要维护
  "插入点 + 后续兄弟索引"，而重建只是一次 `Ctx::remove` + 逐行 `create_child`，
  代价 O(可见行)，触发频率是用户点击，可以接受；等出现大分支再优化。
- 2026-11-26：**`widget::List` 暂不做虚拟化**。v1 按滚动窗口只声明可见行；保留式版本
  一次性建全部行，行数很大时会明显变重。等有真实大列表场景时再按 `Scroll` 命令增删行
  （行是真实节点，增删本身就是 `Ctx` 的一条结构变更，不需要声明层参与）。
- 2026-11-26：**迁移期并存**。`WidgetSlot.body` 是 `Declarative | Retained` 枚举，
  `Dom.retained` 记录保留式根，`Reconciler` 跳过它们（不删、不参与声明序比较）。
  这是本分支的临时桥：v1 控件全部迁完（P3 末）时，`view` / `reconcile` / key / `Decl`
  与这层桥一起删除。声明式实例的「消费即标脏」折进 `CommandOutcome.dirty`，
  保留式不触发声明重建。
- 2026-11-27：**事件契约去冗余 + 显式事件样式的收尾**。删除 `RawCommand::Hover`
  全链路（悬停事实只走 `UiEvent::PointerEnter/Leave`，两条通道不能并存）；
  删除 `UiEventKind::PointerCanceled` / `PointerCaptureLost` / `PointerDown::click_count` /
  `PointerUp::inside`——前者是拖放取消的语义挪用（事实由 `RawCommand::DragEnd { dropped: false }`
  单跳送达），后三者无消费者或与 `RawCommand::Click` 重复。Enter / Leave 的 `target`
  是命中节点，**不做 Widget 链差过滤**：同一 Widget 内换子项（列表换行）必须让控件
  收到离开 / 进入。顺带删除 `ResolvedVisual` / `VisualStyle::resolve()`（状态覆盖删除后
  它只是拷贝壳），scene 直读 `VisualStyle`，透明度钳制收敛为 `paint_opacity()`；删除
  迁移期恒等的 `Ctx::key_of`，身份比较直接用 `NodeId`。修掉两个真 bug：复合控件在
  `next == self.hovered` 时无条件 `Handled`，与本控件无关的 target 会吞掉兄弟控件的
  事件；`Checkbox::on_event` 只认根节点，命中落在方框上收不到 hover。  二者均有测试
  钉住（`migrated_controls_write_hover_styles_from_events` 覆盖 9 个控件的进/出归位，
  `row_hover_moves_with_the_pointer_within_one_widget` 钉住行间移动）。
- 2026-11-27：**`RawCommand` 自定义事件机制整体删除 + `Runtime::edit` 入口恢复**。
  `Emit` / `CustomEvent` / `event::<T>()` / `is_event::<T>()` 是旧架构（`UpdateCtx::emit`）
  的残留，无产生点无消费点，连同 `bubbles()`（`Emit` 删除后恒真）、`node_key()` /
  `dismiss_key()` / `click()` 构造器（均无调用点）、死变体 `NodeId`（"未消费的按键"，
  无产生点）一起删除。反向补上一处断链：`UpdateCtx` 删除后 `RawEventKind::Edit` 有消费
  （`behavior::text_input`）无产生，右键编辑菜单派发入口丢失——`Runtime::edit(action)`
  恢复这条链（发到焦点输入框，与快捷键共用原语实现），`edit_actions_reach_the_focused_input`
  钉住。`Button::on_event` 的 `PointerUp` 改为只认领自己按下周期的抬起。
- 2026-11-30：**派发路径去掉了逐层深拷贝**。`UiTheme` 改为 `Rc<UiTheme>` 共享只读
  （`Ctx::theme_shared`），30+ 个控件的 `cx.theme().clone()` 全部换成引用计数克隆；
  `Runtime::dispatch` / `tick_active` 改为对 `Node` 做字段级拆分借用（`&data` + `&style` +
  `&mut state` 同源），不再克隆 `NodeData` / `Style`；剪贴板能力改 `Arc<str>`
  （`Env::clipboard`），并只在 `Edit(Paste)` / Ctrl 组合键上读系统剪贴板；`RichSpan.text`
  改 `Arc<str>`，场景重建时文本内容只做句柄克隆。
- 2026-11-30：**命中只对指针事件求值，并加子树包围盒剪枝**。`Layout` 新增
  `subtree: Rect`（布局引擎写回时自底向上累加，含 `scroll` 位移）；`hit_node` 在祖先链
  无变换时用它与指针做包含判断，跳过无关分支。按键 / IME / 编辑动作不再做全树命中
  （非指针事件只需要「栈顶浮层」这一个事实）。
- 2026-11-30：**实例表不再存子实例列表**。`WidgetSlot { widget, root, parent }`，
  主题 `sync` 与卸载都按 DOM 先序收集归属者（`owned_widgets`）。`Dom::remove_subtree`
  返回 `Removed { nodes, owners }`，`close_overlay` 返回 `Option<Removed>`：`Ctx::remove`
  与 `Ctx::close_overlay` 把「随结构删除消失的其它实例」移交批末清理，修掉控件自己
  删节点时实例表留下悬挂根的缺陷（`removing_a_node_that_carries_a_widget_cleans_the_instance`
  钉住）。
- 2026-11-30：**删除 `OverlayEntry.owner`**。它与 `root.owner` 重复且曾被填成自身，
  关闭请求的落点统一由 `Dom::owner_of(root)` 解析。文档 §5.2 的 `remove_subtree` 返回
  类型同步改为 `Removed`。
- 2026-11-30：**`NodeData::Slider` 的量程是绘制输入**。`invalidate::between` 开始比较
  `min` / `max`（此前只比较把手尺寸与颜色）；`set_parts` 在同 kind 更新后把
  `SliderState::value` 夹回新量程，`SliderSpec::range()` 规范化反向量程，避免
  `f64::clamp` panic。`Invalidations::has_pending` 补上 `mask_changed`。
- 2026-11-30：**markup 结构节点有了主题基线**。`Control` 增加 `Baseline`
  （Div / Column / Row / Center / Scroll / Divider / Text），`sync` 先基线、再控件
  `sync`、再重放 XML、最后显隐；根元素不生成 `Control` 字段，由 `Built::root_structural`
  交给生成的视图保存并重放。显隐改为三态 `Option<bool>`：`None` = XML 未声明时保留
  `display` 属性（此前 `sync` 会把 `<Div display="none">` 无条件改成可见）。
  同时修正「根 `<Column>` 与嵌套 `<Column>` 的 `align-items` 不一致」——两者现在都走
  `container_defaults`。
- 2026-11-30：**补齐 `tests/architecture.rs`**。规格与 `AGENTS.md` 一直声明存在守卫但
  仓库里没有；现在按白名单逐文件扫描 `crate::<module>` 引用（剥离行注释与 `#[cfg(test)]`
  之后的测试模块），越界即失败，并额外钉住 `dom` 反向依赖与 `id.rs` 叶子性。
- 2026-11-30：**删除未使用的 `smallvec` 依赖**。原计划用它替换 `Vec<Effect>`，实测空
  结果上 `Vec::new()` 本就不分配、有结果时每事件最多一次小分配，收益不足以覆盖
  4 个文件 40+ 处改造。
- 2026-11-30：**节点句柄不透明化：`Element` 取代业务面的 `NodeId`**。`NodeId` 保留在
  `src/id.rs` 与 `Dom` 内部的 `SlotMap`，`Node.parent` / `Node.children` 改存 `Element`；
  `Ctx`、`UiEvent.target`、`RawCommand` 的 `key` / `source_key`、`WidgetHandle.root`、
  30 个控件的 `root` 与构造函数参数全部改 `Element`。`Element` 是 `#[repr(transparent)]`
  newtype，字段私有，`Element::node()` 供布局 / 命中 / 场景 / 集成测试解包（文档标注
  业务代码不应调用）；实现 `Default`（= 空句柄）以便结构体字段初始化。
  `dom::RawEvent`（无产生点无消费点）随之删除。
- 2026-11-30：**用户面契约改为 `Component`，`Widget` 收进运行时内部**。
  `Component::{build,on,sync,command,tick,drag_payload,accepts_drop}` 是唯一实现面，
  `ComponentAdapter<T>` 是唯一实现 `Widget` 的类型（逐方法转发）；`widget::Widget` 不再从
  `widget` 模块导出，`Runtime::mount_widget / widget_mut / unmount_widget` 改为
  `mount / component_mut / unmount`。`Ctx::mount` 接受 `Component`，内部走
  `mount_any`（`pub(crate)`）。`WindowApp::Ui` 与宏生成的 `{Vm}Ui` 同步改实现 `Component`。
  取舍：没有引入第二个 trait 生命周期（`Mount`），`Component::build` 仍然接收 `Ctx`；
  理由是 `Ctx` 的参数/返回已全部是 `Element`，再加一层 `Mount` 只会多一个借用层而
  不增加隔离，反而会把 `Ctx` 的字段拆成两份真源。
- 2026-11-30：**`Ctx` 的读口收窄 + 组件级语法糖**。`Ctx::node` 改 `pub(crate)`
  （业务面读几何/种类用 `bounds` / `kind`，读值用 `value` / `slider`）；新增
  `div / div_in / column / row / center / text / text_with / button / tag / divider / progress`
  与补丁式的 `edit_layout` / `edit_visual`。后者先取当前样式再改指定字段，
  避免 `set_style(Style::default())` 抹掉节点已有的背景、圆角与文字色。
  `examples/gallery.rs` 不再出现 `Style` / `NodeData`（自绘仍可用 `create`）。
- 2026-11-30：**悬停气泡抽成 `runtime/tooltip.rs`**。此前 `Runtime` 同时持有
  `RuntimeTooltip` 与 `tooltip_overlay` 两个字段以及三个方法（`refresh_tooltip` /
  `nearest_tooltip` / `refresh_tooltip_overlay`）。现在状态与浮层生命周期收进
  `Tooltip`（`follow` / `sync_overlay` / `deadline`），`Runtime` 只保留一个字段与两次调用。
  新增 3 个单测（计时重排、向上查找、延时后才建浮层）。
- 2026-11-30：**布局写回合并槽位查找**。`write_back` 原对一个节点做 4~6 次
  `store.get` / `node_mut`（旧包围盒、滚动偏移、写几何、写排版载荷、写内容尺寸与子树盒）。
  现在由 `write_node` 一次 `node_mut` 完成读旧盒 + 写几何 + 写 shape/wrap，递归后再一次
  `node_mut` 写内容尺寸与子树盒；`Dom::set_layout` 只保留给测试与工具。

- 2026-11-30：**`Style` 拆分：布局属性与视觉属性成为两条独立写通道**。`Node` 不再持有
  组合的 `Style`，而是 `layout_style: LayoutStyle` + `visual: VisualStyle`；读取用
  `Node::style() -> StyleRef<'_>`（`Copy` 视图）。公开写面从 `set_style(Style)` 改为
  `set_layout` / `set_visual`，`Style` 降为构造值（`create_detached` 用），
  `Ctx::write_style` / `Dom::write_style` 收为 `pub(crate)` 的内部构造语法糖。
  失效分类因此不再需要「先比较组合体再拆分」：`set_layout` 只产生重排通道，
  `set_visual` 只产生重绘通道；`invalidate::between` 与 `StyleChange::between`
  改收 `StyleRef`。这一步消除了「只改颜色却带进布局默认值」在类型上仍然可能的问题。
- 2026-11-30：**控件内部不再有整份样式写入**。118 处 `cx.write_style(node, Style)` 全部改为
  `set_layout` + `set_visual`；`write_style` / `set_parts` 删除，`Dom` 的写面收敛为
  `set_data` / `set_layout` / `set_visual`（几何另有 `set_geometry`，仅测试）。
  容器句柄 `Center` / `Column` / `Row` / `Space` 的 `style: Style` 字段拆成
  `layout: LayoutStyle` + `visual: VisualStyle`，`apply` 只写两条通道。
  `Style` 仅剩构造值角色（`create_detached` 与 `Self::style(...)` 这类辅助函数的返回值），
  控件里不再有「整份覆盖」。`widget` 模块加了一条模块级
  `#![allow(clippy::field_reassign_with_default)]`：控件的构造惯例是「默认值 + 覆盖几个
  字段」，拆开后用结构体更新语法反而更难读。
- 2026-11-30：**新增 `VirtualList`（固定行高的虚拟列表）**。此前 `List` 为每一项建一行，
  大列表的 DOM 节点数等于行数。`VirtualList` 只建「可见行 + 2 行缓冲」的行池，用两个
  占位块（顶部 = 首个可见行 × 行高、底部补剩余）撑出恒定的内容总高，因此滚动范围、
  滚动条与损伤都不需要额外维护。滚动偏移的唯一真相仍是 `ScrollState`：
  `ScrollView` 在偏移变化时上报 `RawCommand::Scroll`（滚轮 / 拖拽 / 惯性都算），
  控件据此把行池重绑到新的逻辑下标；行节点复用，不重建。
  已知边界：固定行高；可变行高需要前缀和与二分查找，暂未做。
- 2026-11-30：**启动内存优化**。`Runtime::scaled` 不再「先 `new` 再覆盖」，抽出
  `with_buffers` 一次确定逻辑视口 / 物理帧缓冲 / DPI，避免帧缓冲与 `RenderContext`
  各分配两次。字体字节不再通过 `FONT_BYTE_CACHE.to_vec()` 全量复制：`TextRun::font_data`
  直接持有 parley 的 `Blob<u8>`（内部 `Arc`），vello 端按 `Blob::id()` 缓存并克隆同一份
  字节。这才是启动占用从 78 MB 降到 5 MB 的主因——中文字体按 10–20 MB/个复制且永不淘汰，
  多个字体回退累加后就是大头。曾尝试用 `vendor/vello_cpu` 把 atlas 页尺寸 4096² 降到
  2048²，后来核实该常量只是**按需创建页的尺寸上限**（`pixmaps` 初始为空、按 `page_index`
  惰性创建），小字形量不会分配整页；加上 Cargo patch 不向下游传递，patch 已移除。
- 2026-11-30：**审查修复与协议收口**。滚轮事件/命令统一改为双轴增量
  （`delta_x` / `delta_y`）：水平容器只吃横轴，另一轴让祖先接力；winit 的 `LineDelta`
  是逻辑像素不再除 DPI，`PixelDelta` 才除。被动捕获面的旁路命令改为随事件入队、
  浮层策略放行后才进路由，避免模态遮罩下底层终端仍收到滚轮/按键。行为层新增
  `PrimitiveCtx::pointer_local`：滑块与滚动条用变换感知的局部坐标，不再拿世界坐标
  比局部几何。删除从未被 Runtime 消费的 `Invalidations.visual/structural` 与
  `FlexStyle` 中引擎零引用的 `content_width/height/show_scrollbar/line_space`。
  审查曾建议单行容器按 `align_content` 决定行交叉尺寸，实测会破坏
  `align-items: stretch`（CSS 中 `align-content` 对单行 flex 本就无效），该改动已回退。
- 2026-12-01：**新增简易 Grid 与 `Grid` 容器控件**。它是表单型二维对齐能力，不是
  完整 CSS Grid：只支持 `px / fr / auto` 列轨道、隐式行、`gap`、行优先自动放置、
  跨列 / 跨行与基本对齐，列轨道上限 12。求解器复用 Taitank 风格 `FlexNode` 树，
  在 `Display::Grid` 分支分派，写回仍只有 `Node.layout` 一个几何真源；文本测量继续
  经 `MeasureProvider` 注入。`Grid` widget 只封装容器声明与子项跨度，不引入第二套
  布局状态。未实现命名区域 / subgrid / `minmax()` / `repeat()`，按 §4.5 契约执行。
- 2026-12-01：**逻辑树与视觉树分工（B0a/B0b）**。`WidgetTree` 改为只存
  `children`，删除 `WidgetSlot.parent`；主题同步、卸载级联、命令冒泡都改走逻辑树，
  DOM 扫描只用于 `Removed.owners` 报告。`flush` 顺序固定为
  `removed → unmounts → mounts → tells`；`tell` 只允许发给直接逻辑子实例。
  命令冒泡保持 `RawCommand::target` 为 origin，路由游标单独表示接收者，避免
  `Scroll` / `Timer` / `OverlayDismiss` 被父控件误认领。定时器绑定请求实例，
  不再由顶层挂载者代收。结构写入的目标父节点限制为当前实例的逻辑子树。
- 2026-12-01：**Button 迁移为隐藏 Widget 实例（B1）**。`Button` 只保留
  `id + root`，视觉状态与内部标签节点移到 `ButtonWidget`；`set_label` /
  `set_disabled` / `set_variant` / `set_active` 走 `Ctx::tell`。Button 的视觉事件
  返回 `Pass`，宿主仍能观察同一事件。markup 对控件根的样式覆盖改发
  `StyleMsg`，不再直写控件节点。
- 2026-12-01：**B2 叶子控件迁移**。`Checkbox` / `Switch` 的勾选与开关状态改由宿主持有，
  控件值句柄只提供 `set_checked` / `set_on`，`is_checked` / `is_on` / `toggle` 删除；
  宿主点击后先改自己的状态，再发消息。`Link` 的悬停态、`Tag` / `Badge` 文本更新、
  `Loading` 的相位与帧预约都移入实例；`Loading` 消费自己的 `Timer`，宿主不再 tick。
  markup 对 `Checkbox` / `Switch` 的事件转发与 `sync` 分发删除，样式仍走 `StyleMsg`。
- 2026-12-01：**B3 原语控件迁移**。`Input` / `Slider` 的值仍在 DOM 原语状态里，
  句柄提供 `value(cx)` 读回；写值、宽度、禁用、密码模式走 `tell`。
  `InputNumber` 的数值状态移入 `InputNumberWidget`，对外 `value(cx)` 从输入框文本解析；
  内部 `Input` 通过 `mount_control` 成为逻辑子实例，`set_width` / `set_value` 由
  父控件发消息。`InputNumber` 仍由宿主把 `Click` / `TextChanged` 翻译成 `step` / `commit`
  （B4 复合控件再统一收口）。
- 2026-12-02：**lieterm 适配补充 API**。`Button` 增加 `set_icon` / `set_tooltip` /
  `set_width` / `set_border`，`Text` 增加 `set_visual`，容器增量支持 border / color / cursor，
  `Tabs` / `Divider` 增加窄宽度 setter，`MenuItem` 暴露实例句柄。lieterm 因而能去掉
  `Button.label`、裸 `NodeData::Icon`、重复 `append` 与整份 `apply_style`，并在输入清空时
  正确使用 `Input::set_value`。
- 2026-12-01：**清理与架构守卫**。删除无调用的控件事件 / 主题转发样板；新增
  `widget_contract_stays_logical` 守卫，禁止 `Widget` trait 出现
  measure / arrange / paint / hit_test / layout 等视觉协议。所有公开控件与容器均已是
  Widget 实例，markup 只做属性绑定、样式重放与动作映射。
- 2026-12-01：**markup `<Scroll>` 统一到实例路径**。新增 `Scroll::build_auto`，宽高默认
  `Auto`，由 XML 的 `width` / `height` / `grow` 通过 `StyleMsg` 覆盖；markup 不再手建
  `NodeData::Scroll` 结构节点。`Baseline::Scroll` 在控件实例上跳过直写。
- 2026-12-01：**Message 迁移**。Message 改为隐藏 Widget 实例：主树里只挂零尺寸隐藏根，
  浮层由实例自己打开并持有；到期 `Timer` 由实例消费并关闭浮层，再
  `notify_parent(MessageAction::Closed)`。宿主收到动作后用 `cx.unmount(message.handle(cx))`
  回收实例。`is_timer` / `close` 的手动轮询路径删除。
- 2026-12-01：**Text 原语迁移**。`Text` 成为 Widget 实例，内容与字体移入实例，
  `set_text` 走 `tell`。文本内容没有独立状态机，`Ctx::set_text` 对 `Kind::Text` 放宽为
  逻辑子树校验：宿主仍可把 Text 句柄只存成 `root` 直接改写，控件 `sync` 不重写文本，
  不会出现两份内容打架。
- 2026-12-01：**容器迁移（Scroll）**。Scroll 成为 Widget 实例，宽高与主题样式归实例；
  滚动偏移仍由 `ScrollState` 原语保存，`Scroll::offset(cx)` 读回；`Scroll` 命令按 target
  由容器自己消费，不再冒泡给宿主。markup 的 `<Scroll>` 仍走结构节点路径（尺寸由 XML
  属性决定），不强行实例化。
- 2026-12-01：**容器迁移（Row / Column / Center / Space / Grid）**。共享
  `ContainerWidget` 持有布局与视觉状态，链式 setter 改为 `ContainerDelta` 消息；
  宿主仍通过 `child` / `child_element` 往 root 写结构。`Grid::configure` 是改造既有
  节点的工具路径，不进入 WidgetTree，其余 `Grid` 实例仍自动同步。
  结构写入放宽为“目标父节点在逻辑子树内”，`mount_any` / `insert_before` / `remove`
  统一按逻辑子树校验，支持宿主在容器内挂载、重排、删除控件实例。
- 2026-12-01：**容器迁移（Card）**。Card 成为 Widget 实例，标题与 body 归实例；
  宿主仍可向 body 注入子树（父节点在逻辑子树内，结构规则允许）。`sync` 只重写
  卡片与 body 自身样式，不改写注入子节点；markup 的 `content_parent` 继续指向 body。
- 2026-12-01：**静态叶子控件迁移（Empty / Divider）**。空状态文案走 `tell`，
  分隔线与空状态都补 `sync` / `StyleMsg`，主题切换自动更新。
- 2026-12-01：**静态叶子控件迁移（Alert / Avatar / Statistic）**。语义色、首字符、
  标签与数值文本移入各自实例；`set_text` / `set_value` 走 `tell`，`sync` 重写主题样式。
- 2026-12-01：**静态叶子控件迁移（Progress）**。比例移入 `ProgressWidget`，
  `set_value` 走 `tell`；值句柄保留 `fill_root`，`value(cx)` 从填充段 `flex_grow` 读回。
  `Progress` 现在有主题同步与 `StyleMsg` 支持。
- 2026-12-01：**B7 markup 转发清理**。删除 `Control::on_event` / `Control::on_command`，
  宏生成的事件与命令转发全部移除：控件实例自动接收事件，命令沿逻辑树冒泡。
  markup 只保留 `Control::sync`（结构基线与 XML 样式重放）与 `action_of`（业务动作映射）。
- 2026-12-01：**B6 `Tree` 迁移**。按全部节点建固定行，展开/收起只改 `display` 与
  DOM 顺序，不再删建行节点；行映射按节点 id 保存在句柄。展开、选中态移入实例，
  点击箭头 / 行通过 `notify_parent(TreeAction::{Toggled,Selected})` 上报。
  `visible_rows` / `arrow_node` / `row_node` / `row_id_at` / `arrow_id_at` 删除，
  测试改读 DOM 可见性与 `row_of` / `arrow_of`。
- 2026-12-01：**B6 `VirtualList` 迁移**。窗口、选中态移入实例；行池固定，值句柄只保留
  池槽位与数据长度。滚动命令按 `RawCommand::Scroll.target == cx.widget_id()` 由列表自己
  消费并重绑窗口；点击行时列表选中并通过 `notify_parent(VirtualListAction::Selected(index))`
  上报逻辑下标。删除 `visible_range` / `selected` / `row_root` / `index_of`，测试改读
  占位块高度、池槽位与 DOM 文本。
- 2026-12-01：**B5 菜单迁移与向上动作通道**。新增 `Ctx::notify_parent` / `Widget::on_child_action` /
  `Component::on_child_action`，flush 时按逻辑父链投递类型化动作，可继续向上冒泡。
  `MenuItem` 用固定行池迁移，选项点击不再由宿主映射，控件直接 `notify_parent(Selected)`；
  `MenuBar` 持有菜单子实例，收到子动作后关闭其它菜单并上报 `Selected { menu, item }`。
  `MenuItemAction` / `MenuBarAction` 改为纯动作枚举，不再是同步返回。
- 2026-12-01：**B5 `Select` 迁移**。选项行改为固定池：挂在控件持有的隐藏 holder 上，
  打开时移入锚定浮层、关闭时先移回 holder 再销毁浮层，所以 `option_at` / `option_root`
  在关闭状态仍可寻址。触发器点击与 `OverlayDismiss` 由控件自己消费；选项点击继续冒泡，
  宿主用 `option_at(key)` 映射后调用 `select`。`value(cx)` / `selected(cx)` 从标签文本读回。
- 2026-12-01：**B4 复合控件迁移**。`Tabs` / `List` / `RadioGroup` / `Breadcrumb` /
  `Collapse` / `Steps` / `Pagination` 的选中态、悬停态移入实例，行/标记仍是普通节点；
  值句柄只保留行句柄与 `index_of`。`Collapse` 自己消费标题点击；`is_expanded` 改为从
  `Dom` 读内容显示态。宿主不再转发事件与主题。`Control::selected_index` 对已迁移控件
  不再可用，测试改读宿主状态或 DOM 样式。`Pagination` 的 `page_root` / `index_of`
  接受当前页参数；markup `Control` 保存视图级页缓存，仅服务无 `Ctx` 的动作映射。
- 2026-12-02：**结构删除与模态键盘的 P0 修复**。
  1. 模态浮层内的输入框此前收不到任何按键/IME：焦点陷阱用入队时的 `hint` 判断
     「焦点是否在模态内」，而按键/IME 的 `hint` 恒为 `None`，于是全部被吞。现在
     主循环对 `targeted` 事件改用**派发时刻**的 `Runtime::focused`，`hint` 只服务
     `Focus` / `Blur` / `Edit`。回归：`modal_input_receives_keyboard`。
  2. `Ctx::remove` 删除含浮层归属者的子树时，浮层是独立根、不会被 `remove_subtree`
     摘掉，`OverlayDismiss` 又只能投给已卸载实例，于是带遮罩的浮层会永久拦住窗口。
     批末 `removed` 清理改为 `remove_owner_cascade`：按归属级联关浮层（含嵌套），
     再移除逻辑子树与 `mount_hidden` 的残留根。回归：`removing_an_owner_subtree_closes_its_overlays`。
  3. 结构删除不经过 `Runtime::unmount`，焦点 / 悬停 / 捕获 / 拖放会停在死节点上
     （键盘静默失效、气泡滞留、拖动状态不释放）。`Invalidations` 新增 `removed`
     通道，Runtime 在同帧 `reconcile_removed` 统一清指针并补一次 `sync_cursor`；
     收尾自身产生的失效（如关闭气泡）并入同一帧损伤。回归：
     `removing_the_focused_node_clears_runtime_focus`。
- 2026-12-02：**P1 性能与结构收口**。
  1. 逻辑树恢复 `WidgetSlot.parent` 缓存（B0b 曾删除）：`parent_of` 从 O(n) 反查降为
     O(1)，命令冒泡 / 事件派发 / 每帧 tick 不再随实例数平方增长。`children` 仍是逻辑边
     唯一来源，`parent` 只在 `flush` 入表与 `remove_instance` 同步维护，debug 下
     `parent_of` 断言两边一致。
  2. `subtree_ids` 去掉逐节点 `out.contains` 去重（逻辑树无环且子表不重复），并把派发期
     授权作用域改为 `dispatch_scope`：只有 debug 构建计算整棵逻辑子树，release 传空
     （写入权检查本就编译掉），避免每次派发凭空分配一份 `Vec<WidgetId>`。
  3. 插入符定位下沉到 `text_input` 原语：用 `PrimitiveCtx::pointer_local` 与内容盒几何
     就地换算，删除 `Env::caret_offset`。此前 Runtime 为每次 PointerDown/Move 克隆整份
     `TextEditor`，且手写坐标换算忽略了祖先 transform。
  4. 删除 `FlexNode` 的 `is_dirty` / `has_new_layout` / `in_initial_state`：宿主每次布局
     都重建值语义树，这些字段只写不读；保留只在单次求解内有效的 `is_frozen`。
  5. `run_frame` 的事件处理整体抽为 `handle_raw_event`：帧流水线只保留
     「事件 → 命令 → tick → 布局 → 渲染」编排，命中 / 悬停 / 焦点 / 拖放 / 浮层策略
     集中在一个方法里，后续可继续按状态机下沉。
- 2026-12-02：**P2 契约收口**。
  1. `Dom::set_data` 的 kind 不匹配、`set_text` / `set_value` / `set_slider` 的错类型调用
     从静默 no-op 改为 debug 断言：release 仍安全退化，debug 直接暴露调用方错误。
  2. `Ctx` 记录当前实例的 DOM 根；`Ctx::remove` 拒绝删除自己的根（会让实例留在表里却
     没有可写节点），卸载必须走 `Ctx::unmount`。
  3. `Ctx::insert_before` 同时校验目标容器与子节点的写入权；跨实例搬运节点不再被放行。
  4. `tests/architecture.rs::code_only` 改为只跳过 `#[cfg(test)]` **修饰的那一个 item**
     （按花括号匹配），不再从第一个 `#[cfg(test)]` 起丢弃文件剩余部分；新增
     `code_only_skips_test_items_without_hiding_later_code` 钉住「测试模块之后的代码仍扫描」。
  5. 零尺寸外观（`Layout::size_is_stable` 的 >0 启发式）保持现状并记入已知取舍：
     引入 `solved` 标志会改变零尺寸节点的重排结果，等真实场景再补。
- 2026-12-02：**拆分 `tests/widget.rs`**。110 KB 单文件按主题拆为 6 个独立测试 crate：
  `widget_core`（核心闭环与基础控件）、`widget_events`（事件 / 焦点 / 定时器 / 悬停）、
  `widget_layout`（布局与容器）、`widget_lifecycle`（挂载 / 卸载 / 结构删除）、
  `widget_permissions`（写入权）、`widget_overlays`（菜单 / Dialog / 模态）；
  跨文件夹具（`Counter` / `Form` 与查询小工具）收进 `tests/common/mod.rs`。
  测试数不变（401）。
- 2026-12-02：**图标几何共享 + 变换下沉**。`IconGeometry.path` 从 `BezPath` 改为
  `Arc<BezPath>`：线程缓存命中只做引用计数克隆。填充型图标在解析期 `close_path`，
  绘制用 `closed = false`（后端不再为闭合复制路径）；`scene::icon_node` 不再复制路径并
  `apply_affine`，而是把缩放 / 平移写进 `SceneNode.transform`——vello 在局部空间展开
  描边后再应用变换，因此归一化线宽语义不变。`render::Element::Path.path` 随之改为
  `Arc<BezPath>`。每帧每个图标不再分配或复制 `BezPath`。回归：
  `cached_geometry_shares_one_path_per_icon`、
  `icon_node_shares_the_normalized_path_and_scales_via_transform`、
  `filled_icon_is_preclosed_so_the_backend_never_copies_it`。
- 2026-12-02：**新增 `MessageHost` 统一管理多条消息**。`Message::show` 仍是单实例句柄；
  需要同屏多条时用 `MessageHost::build(cx, parent)` 挂一次，之后 `show` 由宿主内部维护
  `Vec<Message>`，并在 `MessageAction::Closed` 回来时按 `from` 精确回收。消息的逻辑父级
  是宿主实例，业务组件不再需要自己保存句柄或转发关闭动作。配套新增
  `Ctx::mount_hidden_under(parent, owner, widget)`：DOM 持有根挂在调用方子树里，
  逻辑父级是 `owner`，随调用方一起删除。gallery 示例已改用 `MessageHost`。
  回归：`message_host_stacks_and_reclaims_its_messages`。
- 2026-12-02：**分页器支持箭头联动与大页数省略**。`Pagination::index_of` 现在也把
  左右箭头映射成 `current ∓ 1`（边界返回 `None`，箭头显示禁用态），宿主 / markup
  的 `PickPage` 因此可以直接联动翻页。总页数超过 7 时窗口改为「首尾固定 + 中间省略号」：
  `1 2 3 4 5 … 100` / `1 … 49 50 51 … 100` / `1 … 96 97 98 99 100`；省略号不参与
  命中。页码文字改为继承按钮颜色（当前页反色）。回归：
  `pagination_slides_without_underflow`、`pagination_collapses_large_ranges_into_ellipsis`、
  `pagination_click_maps_page_numbers`。