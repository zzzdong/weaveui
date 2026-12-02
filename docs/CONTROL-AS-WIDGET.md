# 控件作为 Widget：逻辑树与视觉树的分工

> 状态：**已被取代（历史文档）**。2026-12-02 起控件改为「句柄直写 DOM」，
> 属性消息通道（`Ctx::tell` / `Widget::apply_msg` / `StyleMsg`）已删除，现行契约见
> `docs/WIDGET-DOM.md` §4、设计叙事见 `docs/dom.md`；本文保留 B0a–B8 的改造记录。
>
> 原状态：**B0a–B8 已完成**。本文细化 `docs/CONTROL-ROUTING.md` 的方案 C，
> 并按 2026-12-01 的架构评审修订：**不是让 WidgetTree 吞并 Dom，而是让两棵树各自
> 只回答自己的事实**。
>
> 权威规格仍是 `docs/WIDGET-DOM.md`：**落地前必须先按 §10 改规格，再改代码**
> （项目纪律：实现决策与规格冲突时先改文档）。
> 文档、注释、提交信息一律用中文。

## 0. 一句话

**Dom 是视觉树的唯一真源，WidgetTree 是逻辑树的唯一真源；所有 Component / Control
都是 WidgetTree 里的实例，Node.owner 只是视觉节点到逻辑实例的绑定。**

不在 `WidgetTree` 里复制 `Node.parent / Node.children`，也不在 `Dom` 里复制
逻辑父子关系。控件属性跨实例写入降级为消息，事件与命令分别沿视觉树和逻辑树推进。

---

## 1. 目标与非目标

### 1.1 目标

| 编号 | 目标 | 现状问题 |
|---|---|---|
| G1 | 事件自动派发到控件 | 宿主必须逐项调 `button.on_event(...)`，漏了就 hover 失效（lieterm 的真实 bug） |
| G2 | 主题同步自动覆盖控件 | 宿主必须逐项调 `button.sync(cx)`，漏了换主题控件停在旧配色 |
| G3 | 控件可嵌套控件 | `InputNumber` 只能在自己的 `on_event` 里手工二次转发 `TextField` |
| G4 | 控件可被独立寻址 | 控件没有 id，命令与外部状态只能靠 `Element` 相等判断 |
| G5 | 用户面保持"函数 + 句柄" | 不引入 spec 树 / reconcile / key |
| G6 | 所有实例在同一逻辑树 | 控件不在 `WidgetTree` 里，实例父子关系无法统一遍历 |

### 1.2 非目标

- **不做** 声明式 spec 树与跨帧 diff（`docs/CONTROL-ROUTING.md` 方案 E / 旧 `view`+`reconcile`）。
- **不做** 节点级闭包回调（方案 F，已否决）。
- **不做** 把指针态视觉下沉到 `dom`（那是另一条独立方向，可与本文叠加，但**不是本方案的前提**）。
- **不做** 放宽 `owner` 为"子树可写"。跨实例属性写入改走消息，属性写权保持严格。
- **不做** 让 `WidgetTree` 成为视觉树的唯一真源。视觉父子、样式、几何、命中仍归 `Dom`。
- **不做** 把 `Widget` 做成 WinUI 的 `UIElement`。`Widget` 对应的是
  `FrameworkElement` / `Control`，不是视觉原语。

---

## 2. 现状问题清单（代码事实）

### 2.1 派发找得到宿主，找不到控件

```103:127:src/widget/ui.rs
    pub fn route_event(&mut self, dom: &mut Dom, event: &UiEvent) -> bool {
        let mut current = Some(event.target);
        ...
            let Some(widget) = dom.owner_of(node) else { ... };
            if !seen.contains(&widget) { ... self.tree.handle_event(widget, event, dom) ... }
```

`owner` 是"创建节点的实例"。控件是宿主 `build` 里的构造函数，节点全归宿主，所以事件只能到宿主。

### 2.2 控件形态：值 + 内部状态机

```32:43:src/widget/button.rs
pub struct Button {
    pub root: Element,
    pub label: Element,
    disabled: bool,
    hovered: bool,
    pressed: bool,
    active: bool,
    variant: ButtonVariant,
}
```

控件实例活在宿主结构体字段里，不在实例表中——**没有 id，框架看不见它**。

### 2.3 转发样板分布在四处

- 示例：`examples/widget_demo.rs:45-52`（以及 `157-200` 连续 6 段同构写法）
- 宏：`weaveui-macros/src/lib.rs:722-732`、`922-935`、`1466-1477`
- markup：`src/markup/control.rs:262-279`（`on_event` 分发）、`302-323`（`sync` 分发）
- 测试：`tests/widget.rs:1830` 的 `forward!` 宏、`1851` 的 `sync_one!`

### 2.4 控件组合只能手写二次转发

```153:161:src/widget/input_number.rs
    /// 处理节点级指针事件：输入框与步进按钮分别转发。
    pub fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        if event.target == self.field.root {
            return self.field.on_event(event, cx);
        }
```

### 2.5 写权边界是严格相等（debug 断言）

```312:318:src/widget/ctx.rs
    fn assert_owned(&self, node: Element) {
        debug_assert_eq!(
            self.dom.owner_of(node),
            Some(self.owner),
            "Widget 只能写自己创建/拥有的节点"
        );
    }
```

属性写权必须保持这条严格边界。结构写入见 §3.8，不能因为控件进入实例表就把
`owner` 放宽成"整棵子树可写"。

### 2.6 已知缺陷：顶层 `mount` 期 `post` 的命令被丢弃

```48:83:src/widget/ui.rs
        let mut posted = Vec::new();
        ...
            widget.build(&mut cx)
        };
        dom.attach(dom.root(), root);
        self.tree.insert_widget(id, Box::new(widget), root);
        self.tree.flush(dom, mounts, unmounts, removed);
        for (delay, tag) in timers { self.router.wake_in(id, delay, tag); }
```

`posted` 收集了、从未入队。嵌套 `Ctx::mount_any` 会把它上交给父实例的 `posted`，
只有**顶层** mount 丢。这个问题与属性消息通道同源，B0 必须一并修好。

同一路径还有定时器归属问题：嵌套 build 的 `timers` 被原样 `extend` 给父 sink
（`src/widget/ctx.rs:261-262`），顶层统一按**顶层宿主 id** 登记
（`src/widget/ui.rs:80-81`）。控件进入实例表后，`wake_in` 必须绑定到**请求它的实例**，
不能继续靠外层 sink 隐式决定归属。

### 2.7 逻辑父子关系存了两遍

`WidgetSlot` 声称不存 children，但存了 `parent`：

```72:81:src/widget/tree.rs
struct WidgetSlot {
    widget: Box<dyn super::ctx::Widget>,
    root: Element,
    parent: Option<WidgetId>,
}
```

同时 `owned_widgets` 又完全通过 DOM 子树和 `owner` 推导子实例：

```87:101:src/widget/tree.rs
fn owned_widgets(dom: &Dom, root: Element, exclude: Option<WidgetId>) -> Vec<WidgetId> {
    // 扫描 root 子树里出现的 owner
}
```

这就是双真源：一条逻辑边同时存在 `WidgetSlot.parent` 和 DOM 的
`owner + children` 两种推导路径。控件进入实例表后，这个问题会放大成
"主题同步、卸载级联、事件路由各用一套父子关系"。

### 2.8 挂载与属性消息的顺序冲突

`mount_any` 返回时子实例只 reserve 了 id，尚未入表：

```234:273:src/widget/ctx.rs
```

因此"构造控件后立刻 `set_label`"这类调用产生的消息，如果批末先于 mounts 应用，
目标不存在，会被静默丢弃。

### 2.9 主题同步顺序不是全局两阶段

`sync_widgets` 按 DOM 先序收集实例，但每个实例结束后立刻 `flush`：

```268:285:src/widget/tree.rs
```

宿主 `sync` 发出的属性消息会先应用，随后子控件 `sync` 又覆盖它。不存在
"所有控件 sync 完成后，markup 再统一重放"的保证。

### 2.10 命令冒泡不能只改 `target`

`Scroll` 没有节点 key（`src/dom/event.rs:317-328`），`Timer` 只有 tag，
`OverlayDismiss.key` 属于原浮层。把 `target` 改成父实例再投递，会让
`VirtualList` 之类的控件误认领别人的滚动命令：

```211:224:src/widget/virtual_list.rs
    pub fn on_command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        let RawCommand::Scroll { target, offset, .. } = command else { return false; };
        if *target != cx.widget_id() { return false; }
```

### 2.11 Runtime 还有直接读 owner、没有祖先回退的路径

拖动开始只询问命中节点的 owner：

```1213:1226:src/runtime/frame.rs
```

投放同样只查落点 owner（`src/runtime/frame.rs:1250-1259`）。控件成为 owner 后，
宿主原先提供的 `drag_payload` / `accepts_drop` 可能不再被咨询。

### 2.12 浮层级联关闭只筛选一轮

`unmount_recursive` 先按主树 owners 筛 overlay roots，遍历浮层时新发现的 owner
只加入 `owners`，不会回头继续筛选浮层：

```293:317:src/widget/tree.rs
```

控件大量拥有浮层后，嵌套浮层可能残留。

---

## 3. 目标架构

### 3.1 分工：两棵树，各自单一真源

```text
Dom（视觉树唯一真源）
  Node {
      data / style / state / layout,
      parent / children,        // 视觉父子与绘制顺序
      owner: Option<WidgetId>,  // 绑定：创建并有权写它的实例
  }

WidgetTree（逻辑树唯一真源）
  roots: Vec<WidgetId>
  WidgetSlot {
      widget: Box<dyn Widget>,
      root: Element,
      children: Vec<WidgetId>,  // 逻辑父子；不复制视觉 children
  }

Node.owner 是绑定，不是第三棵树。
```

- 视觉树回答：布局盒、绘制顺序、裁剪、命中、浮层层级。
- 逻辑树回答：实例身份、生命周期、主题同步顺序、命令冒泡。
- `owner` 回答：属性写权、事件派发的起点。

**`WidgetSlot` 不再保存 `parent`。** `parent_of(id)` 由 `children` 反查；
命令冒泡入口可以按需构建一次 `WidgetId -> WidgetId` 的父映射，但这份映射是
临时索引，不是持久真源。

### 3.2 `Widget` 不是 `UIElement`

WinUI 的拆分与当前代码的对应关系：

| WinUI | weaveui | 职责 |
|---|---|---|
| `UIElement` | `dom::Node` | 视觉树、布局、命中、绘制、输入 |
| `FrameworkElement` / `Control` | `Widget` / `Component` / 内置控件实例 | 逻辑树、生命周期、主题基线 |
| Visual Tree | `Node.parent / children` | 视觉包含关系 |
| Logical Tree | `WidgetTree.children` | 实例组合关系 |
| `DependencyProperty` | `LayoutStyle` / `VisualStyle` / `NodeData` | 已分组，不另造属性系统 |
| RoutedEvent | `UiEvent` 沿 DOM 祖先链 | 已有 |

因此：

- **不给 `Widget` 加 `measure` / `arrange` / `paint` / `hit_test`。**
- **不在 `WidgetTree` 里保存样式、几何、绘制顺序。**
- 需要"自定义视觉原语"时扩展 `NodeData` 或 `Node` 的行为，不要污染 Widget 契约。
- `Widget` 只补齐稳定 id、逻辑父子、生命周期、事件/命令入口。

这条是本文与旧方案最大的区别：**控件进入实例表 ≠ WidgetTree 吞并 Dom。**

### 3.3 控件形态：值句柄 + 隐藏实例

```rust
// 宿主手里拿到的：轻量值，可 Copy，不含状态机
pub struct Button { id: WidgetId, root: Element }

// 实例表里的：状态机 + 内部零件
pub(crate) struct ButtonWidget {
    root: Element,
    label: Element,
    hovered: bool,
    pressed: bool,
    /* … */
}
impl Widget for ButtonWidget { /* build / on_event / sync / apply_msg */ }
```

宿主调用形状几乎不变：

| 操作 | 现在 | 之后 |
|---|---|---|
| 建造 | `Button::build(cx, root, "OK")` | 不变 |
| 读根节点 | `button.root` | 不变 |
| 改文案 | `button.set_label(cx, "x")` | 不变（内部变成消息） |
| 转发事件 | `button.on_event(event, cx)` | **删除** |
| 转发主题 | `button.sync(cx)` | **删除** |

`set_label` 取 `&self` 即可，因为状态不在值句柄里。

### 3.4 事件：沿视觉树 owner 链，命令沿逻辑树

事件路线不变：

```text
命中 Checkbox 的方框（owner = CheckboxWidget）
  → CheckboxWidget::on_event（写 hover 样式）
  → 视觉祖先链上的宿主 Component::on
```

`EventFlow::Handled` 的语义统一为"**停止冒泡**"：

- 只处理视觉态的控件一律返回 `Pass`，否则宿主失去观察机会；
- 只有"这件事到此为止"（容器吃满滚轮、模态吞点击）才返回 `Handled`；
- 现有控件里已经有返回 `Handled` 的视觉处理（例如 `VirtualList::on_event`
  命中行），迁移时必须逐项审计，不能机械改成 `Pass`。

Runtime 现在丢弃 `route_event` 返回值（`src/runtime/frame.rs:1010-1014`）。
B0 增加一条诊断：事件走到根仍无人接收、且命中节点不是文本叶子时告警。
这条诊断只能发现"没人处理"，发现不了"控件错误返回 Handled"，后者靠迁移测试。

### 3.5 命令：`target` 永远是 origin，接收者由路由游标表示

命令不再通过 `with_target` 反复改写事实。`RawCommand.target` 保持**最初落点**；
路由游标表示当前接收实例：

```text
origin    = command.target()
recipient = origin

loop:
  outcome = handle_command(recipient, &command)   // command.target 不变
  drain outcome 的 commands / timers / tells / mounts
  if outcome.consumed: break
  recipient = tree.parent_of(recipient) or break
```

这样：

- `Click.key`、`TextChanged.key`、`OverlayDismiss.key` 仍指向事实来源；
- `Scroll { target }` 保持原滚动容器，父 VirtualList 不会误认领；
- 父实例通过 `cx.widget_id() == recipient` 知道"现在轮到我了"；
- 控件默认**不消费** `Click`，所以宿主行为与今天一致；
- 自管语义的控件才消费：`Collapse`、`Select`、`MenuItem`。

`consumed` 的语义从"我处理了"升级为"**到此为止**"。这会改变嵌套 Component
的既有行为：过去 `command` 返回 `true` 只表示已处理，不阻止父级显式转发；
之后会阻止冒泡。B0 必须用测试钉住旧路径不会重复投递。

预算沿用 `MAX_COMMANDS` / `MAX_PENDING`；`MAX_COMMAND_HOPS` 只作防御
（正常逻辑深度 < 10）。

### 3.6 属性写入：`Ctx::tell`，批末应用，不放宽 owner

```rust
// 宿主 / markup 侧：同步、立即返回，无帧延迟
button.set_label(cx, "已保存");     // 内部：cx.tell(self.id, ButtonMsg::Label(text))

// 框架侧
pub(crate) struct PendingTell {
    pub target: WidgetId,
    pub msg: Box<dyn Any>,
}
```

应用时机：**批末 `flush`，且在 mounts 之后**。此时目标实例已入表且未被借出。

为什么不是别的路：

| 方案 | 否决理由 |
|---|---|
| 放宽 `owner` 为子树可写，宿主直写控件节点 | 控件 `sync` 会用自己的陈旧字段覆盖宿主写入的样式 |
| `Rc<RefCell<Props>>` 共享 | 旁路状态通道，变更无法上报失效 |
| 复用 `RawCommand` 加业务变体 | 把框架事实与控件属性混成一个枚举 |
| 直接 `&mut` 拿实例（`widget_mut::<T>`） | 派发期实例表已借出，借用检查不允许 |

`tell` 的护栏：

1. **目标必须是调用方的直接逻辑子实例**，debug 断言；
2. **类型不匹配是 debug 断言**，release 下忽略（`apply_msg` 返回 `false`）；
3. **只在批末应用**，禁止派发中途重入目标实例；
4. `apply_msg` 内部再产生的 tell 进下一轮，轮数有界（`MAX_TELL_ROUNDS`）。

类型擦除不可避免，但公开面只暴露强类型句柄方法；`Ctx::tell` 是 `pub(crate)`，
不是第二个 `Emit`。

### 3.7 `Widget` 契约扩展

```rust
pub trait Widget: Any + 'static {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;
    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow { EventFlow::Pass }
    fn sync(&mut self, cx: &mut Ctx<'_>) {}
    fn on_command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> bool { false }
    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>) {}

    /// 解释一条控件属性消息。返回是否消费。
    fn apply_msg(&mut self, _msg: &mut dyn Any, _cx: &mut Ctx<'_>) -> bool { false }

    fn drag_payload_at(..) -> Option<DragPayload> { None }
    fn accepts_drop_at(..) -> bool { false }
}
```

`ComponentAdapter` 只转发生命周期方法，`apply_msg` 保持默认 `false`：

- 业务组件不需要实现控件消息；
- 内置控件的消息只由各自的 `ControlWidget` 解释；
- 不为业务组件扩展一个无实际需求的万能消息接口。

### 3.8 结构写入：父节点必须在我的逻辑子树内

控件拥有 `Card::body`、`Collapse::content`、`Tabs` 页面容器这类插入点时，
宿主要往里放子节点。如果坚持"父节点 owner == 调用方"，这些容器归控件所有，
宿主永远写不进去，只能给每个容器发明 `Msg::Append`。

因此规则分两层：

```text
属性写入（set_layout / set_visual / set_data / set_text …）：
    owner == me，严格不变。

结构写入：
    目标父节点必须属于调用方的逻辑子树
    （owner 是 me 本身，或 owner 是 me 的逻辑后代）。

remove(node)：
    只能删 owner == me 的结构节点；
    删除控件根请走 Ctx::unmount，不允许用 remove 绕过实例生命周期。

append / insert_before：
    父节点在上述逻辑子树内，且子节点 owner == me。
    移动只重排自己的节点，不允许把兄弟实例的节点搬进来。
```

这样：

- `cx.append(card.body, host_child)` 合法：`card.body.owner` 是 `card`，
  `card` 是宿主的逻辑子实例；
- 往兄弟实例或祖先实例的节点里 append 仍然 panic；
- 宿主可以把普通节点放进 Card body，但不能把兄弟组件的根搬进来；
- 移动节点不改 owner，也不改逻辑父子；逻辑父始终是**挂载调用的发起方**。

**逻辑父 ≠ 视觉父。** 宿主把子节点放进 `Card::body` 后：

- 视觉父是 Card 的 body；
- 逻辑父仍是宿主；
- 事件沿视觉 owner 链先到 Card、再到宿主；
- 命令沿逻辑树从子实例冒泡到宿主，不经过 Card。

这是允许的，也是两棵树存在的意义。`Card` 不能借插入点改写子实例的生命周期。
`remove` 删除节点时，`Removed.owners` 只负责报告"哪些实例的根没了"，不参与
父子推导。

### 3.9 主题同步：两阶段，markup 最后重放

```text
1. 按 WidgetTree 逻辑先序对每个实例调用 sync，只收集 tells / mounts / unmounts
2. 批末 flush（先 mounts，再 tells）
3. markup 在最外层重放 XML 样式与显隐
```

`sync` 不再每个实例结束就 flush。否则宿主的 `SetStyle` 消息会先应用，
随后子控件 `sync` 覆盖它，XML 覆盖顺序无法保证。

逻辑先序与 DOM 先序在"子节点被放进 Card body"时会不同。以逻辑先序为准：
Card 是宿主的逻辑子，宿主注入的节点也是宿主的逻辑子；Card 的 `sync` 只写自己的
容器样式，不会覆盖注入子节点的样式。XML 重放是最终阶段，因此优先级稳定。

### 3.10 句柄与类型化读回

- 控件值句柄装 `WidgetId` + 需要暴露的 `Element`（`root`、`Card::body` 这类插入点）。
- 内部零件（`Button.label`、`Checkbox.boxed`、`InputNumber.input_root`）由实例持有。
- 读内部状态走 `WidgetTree::widget::<T>(id)`；测试探针、锚定浮层、`value()` 读回
  都走这条。
- `Runtime::component_mut::<T>` 语义不变；新增 `Runtime::widget::<T>`（只读）与
  `Runtime::widget_mut::<T>`（**仅限非派发期**）。

### 3.11 虚拟列表与池化

- **只给池内行建 Widget，不给数据行建 Widget**；
- 行内没有内联控件时，行只是节点，`index_of` + 列表控件自己的 `on_event` 判行；
- 行内有内联控件时为该行建实例，池大小固定 ⇒ 实例数恒定；
- 行内控件的点击命令先到该按钮实例，再沿逻辑树冒泡到列表控件，列表用
  `index_of` 或行实例的挂载信息定位逻辑下标。

### 3.12 浮层归属

`Ctx::open_overlay` 以当前实例为 `owner`（`src/widget/ctx.rs:290-295`）。控件成为
实例后，`Select` / `MenuItem` 的浮层天然归控件所有：

- `OverlayDismiss` 的 `target` 是控件 ⇒ 控件自己消费；未消费则沿逻辑树冒泡；
- 浮层内挂载的子实例，逻辑父是控件，进入 WidgetTree 遍历；
- 卸载时按逻辑树递归，并对新发现的 owner 继续筛选浮层，直到没有新增。

### 3.13 Runtime 的实例查询

Runtime 不再直接 `owner_of` 后只问一个实例：

```text
命令起点：      最近 owner（保持事实来源）
事件派发：      视觉 owner 链（已有）
拖动源 / 投放： 视觉 owner 链，取第一个返回 Some / true 的实例
定时器：        始终绑定请求它的实例 id
```

这是"控件成为 owner"后必须补的运行时语义。否则控件节点上的拖动会绕过宿主，
定时器会发到错误的顶层实例。

### 3.14 不变量

```text
I1  视觉树（parent / children / 顺序）唯一真源是 Dom。
I2  逻辑树（实例 children）唯一真源是 WidgetTree；不允许持久保存第二份 parent。
I3  Node.owner 是视觉节点到逻辑实例的绑定；事件从最近 owner 开始沿视觉树冒泡。
I4  属性写权：只写 owner == me 的节点；跨实例属性写入只走 Ctx::tell。
I5  结构写：目标父节点在调用方的逻辑子树内，子节点 owner == me；
    remove 只能删 owner == me 的节点；移动不改 owner/逻辑父。
I6  事件：视觉态处理返回 Pass；Handled 表示停止冒泡。
I7  命令：RawCommand.target 永远是 origin；接收者由路由游标表示；未消费沿逻辑树冒泡。
I8  主题同步：逻辑先序两阶段，先 sync，再批末 tells，最后 markup 重放。
I9  挂载/卸载：批末 flush，顺序 removed → unmounts → mounts → tells；浮层按逻辑树级联。
I10 池化：只给池内行建实例。
I11 失效：Widget 写 DOM 的失效统一进 Dom.pending；原语 effect 另走 Runtime 通道。
I12 Widget 不承担 measure / arrange / paint / hit。
```

---

## 4. 关键协议（伪代码）

### 4.1 挂载控件

```rust
impl Ctx<'_> {
    /// 挂载控件实例：节点归控件，返回轻量值句柄。
    pub(crate) fn mount_control<W: Widget>(&mut self, parent: Element, widget: W) -> WidgetHandle {
        self.mount_any(parent, widget)
    }
}
```

```rust
impl Button {
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: impl Into<Arc<str>>) -> Self {
        let handle = cx.mount_control(parent, ButtonWidget::new(text));
        Self { id: handle.id, root: handle.root }
    }
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: impl Into<Arc<str>>) {
        cx.tell(self.id, ButtonMsg::Label(text.into()));
    }
}
```

### 4.2 逻辑树入表

```rust
struct WidgetSlot {
    widget: Box<dyn Widget>,
    root: Element,
    children: Vec<WidgetId>,
}

fn attach(&mut self, parent: WidgetId, id: WidgetId, widget: Box<dyn Widget>, root: Element) {
    self.widgets.insert(id, WidgetSlot { widget, root, children: Vec::new() });
    self.widgets.get_mut(parent).unwrap().children.push(id);
}

fn parent_of(&self, id: WidgetId) -> Option<WidgetId> {
    self.widgets.iter().find_map(|(owner, slot)| {
        slot.children.contains(&id).then_some(owner)
    })
}
```

`parent_of` 可以按需缓存父映射，但缓存只能由 `attach / detach` 维护，不能成为
第二份可写状态。

### 4.3 属性消息与 flush

```rust
pub fn tell(&mut self, target: WidgetId, msg: impl Any) {
    debug_assert!(self.is_direct_child(target), "只能向直接逻辑子实例发属性消息");
    self.tells.push(PendingTell { target, msg: Box::new(msg) });
}
```

```text
flush(dom, mounts, unmounts, removed, tells):
  for round in 0..MAX_EFFECT_ROUNDS:
      removed  → 移除实例，不重复删 DOM
      unmounts → 递归卸载逻辑子树 + 关浮层
      mounts   → 入表；DOM 根已被同批删除则跳过
      if tells.is_empty(): break

      effects = apply_tells(dom, tells)
      tells = effects.tells
      mounts.extend(effects.mounts)
      unmounts.extend(effects.unmounts)
      removed.extend(effects.removed)
```

`apply_tells` 必须先取 `parent`、`theme`、`reserver`，再 `get_mut` 目标 slot，
避免同时借用 `WidgetTree`：

```rust
let parent = self.parent_of(tell.target);
let theme = Rc::clone(&self.theme);
let reserver = self.widgets.reserver();
let Some(slot) = self.widgets.get_mut(tell.target) else { continue };
let mut cx = Ctx::new(dom, tell.target, parent, theme, sinks, reserver);
slot.widget.apply_msg(&mut *tell.msg, &mut cx);
```

### 4.4 同步两阶段

```text
sync_widgets(dom, theme):
  order = WidgetTree 逻辑先序
  effects = []
  for id in order:
      handle sync(id)，收集 tells / mounts / unmounts
  flush(effects)            // 此时才应用 tells
  markup 重放 XML 样式与显隐
```

### 4.5 命令冒泡

```rust
for command in batch {
    let origin = command.target();
    let mut recipient = origin;
    let mut hops = 0;
    loop {
        let Some(outcome) = app.handle_command(recipient, &command, dom) else { break };
        enqueue(outcome.commands);
        tells.extend(outcome.tells);
        if outcome.consumed || hops >= MAX_COMMAND_HOPS { break }
        let Some(parent) = app.parent_of(recipient) else { break };
        recipient = parent;
        hops += 1;
    }
}
```

`command` 不可变；`with_target` 只用于调用方显式的 `post_to_parent`，不参与冒泡。

### 4.6 卸载与浮层级联

```text
unmount_recursive(id):
  instances = 逻辑子树(id)
  loop:
    overlays = 当前浮层中 owner ∈ instances 且尚未处理
    if overlays 为空: break
    for overlay:
      instances += 逻辑子树(overlay 内的实例)
      instances += Removed.owners
    关闭 overlay
  删除每棵根对应的 DOM 子树
  从 WidgetTree 删除全部实例
```

---

## 5. 与既有决定的冲突与取舍

| 既有决定 | 冲突 | 本方案的处理 |
|---|---|---|
| `WidgetSlot` 不存 children（2026-11-30） | **有** | 改为"逻辑 children 归 WidgetTree"，删除 `parent` 持久字段 |
| DOM 是结构唯一真源 | **有** | 改为"视觉结构归 Dom，逻辑结构归 WidgetTree" |
| `owner` 严格相等（`ctx.rs:312`） | 部分 | 属性写保持严格；结构写的父节点放宽到逻辑子树 |
| 命令单跳、无父级认领（`router.rs:1-5`） | **有** | 改为"未消费沿逻辑树冒泡"，`target` 保持 origin |
| `RawCommand` 只放框架事实 | 有 | 控件属性走独立 `tell`，不复用 `RawCommand` |
| 控件=函数+句柄（`WIDGET-DOM.md` §4.3） | **有** | 改为"函数 + 值句柄 + 隐藏实例" |
| `EventFlow` 语义 | 有 | 明确为"停止冒泡"，视觉态一律 `Pass` |
| `docs/CONTROL-ROUTING.md` 方案 B | 有 | 淘汰；槽位方案不再需要 |
| 旧方案"WidgetTree 成为视觉唯一真源" | **有** | 明确否决；详见 §3.1 / §3.2 |

---

## 6. 改造批次

每批独立提交、可独立回滚；**不保留过渡双路径**（项目纪律第 1 条），
但允许批次之间短暂共存：B0a/B0b 是纯协议改造，B1 起逐控件替换。

### B0a 逻辑树收口（已完成）

范围：

- `widget/tree.rs`：`WidgetSlot.children`、删除 `parent`、`parent_of`、逻辑 DFS；
- `widget/ui.rs`：顶层 `posted` 与 timer 归属修复；
- `widget/tree.rs`：`sync_widgets` / `unmount_recursive` 改用逻辑树；
- `runtime/frame.rs`：拖动源 / 投放的 owner 链查询；
- 浮层级联改为迭代到收敛；
- 结构写入的父子校验改为"父在逻辑子树内"。

验收：

- 现有测试全绿（控件仍手动转发，行为不变）；
- 嵌套实例卸载级联正确；移动节点不改变逻辑父；
- 顶层 mount 期 `post` 不再丢失；`wake_in` 发到请求实例；
- `owned_widgets` 从 DOM 扫描改为逻辑 DFS 后，主题同步不再漏实例。

### B0b 消息与路由协议（已完成）

范围：

- `dom/event.rs`（语义注释）、`widget/ctx.rs`（`tell` / `mount_control` / `apply_msg` 默认实现）；
- `widget/tree.rs`（`apply_tells` / `flush` 签名 / `CommandOutcome.tells` / 两阶段 sync）；
- `widget/router.rs`（命令沿逻辑树冒泡，`target` 不重写）；
- debug 诊断：`route_event` 无人接手时告警。

验收：

- 命令冒泡一/二/三层；`Scroll` 不被父列表误认领；
- `tell` 在 mounts 之后应用；`tell` 类型不匹配不 panic；
- `tell` 目标不是直接逻辑子 → debug panic；
- 结构写入可进 Card body；往兄弟实例节点写入 panic；
- 构造期 `set_label` 不丢失；同步两阶段顺序可观测。

### B1 Button 试点（已完成）

范围：`widget/button.rs` 拆成 `Button`（值）+ `ButtonWidget`（实例）+ `ButtonMsg`；
`Ctx::button` 快捷构造；`examples/widget_demo.rs` 与 `src/markup/control.rs` 的
`Button` 分支；`tests/widget.rs` 的 `forward!` 删除。

验收：

- 不写转发也能 hover；
- 宿主 `on` / `sync` 里不再出现 `button.on_event` / `button.sync`；
- `Click` 仍到达宿主且 `key == button.root`；
- 视觉事件返回 `Pass`，宿主仍能收到同一事件。

### B2 叶子控件（已完成）

`Checkbox` / `Switch` / `Link` / `Tag` / `Badge` / `Loading`。

重点：`Checkbox::set_checked` 走 `CheckboxMsg::Checked`；勾号 icon 的增删仍在控件内。

### B3 含原语状态的控件（已完成）

`TextField` / `InputNumber` / `Slider`。

重点：

- `value()` 读回改走 `tree.widget::<TextFieldWidget>(id)`；
- `InputNumber` 的步进按钮作为行节点，不为两个 28×28 按钮建实例；
- `InputNumber` 内部的 `TextField` 成为逻辑子实例后，事件沿视觉链自然到达，
  删除手工二次转发。

### B4 复合控件（已完成）

`Tabs` / `List` / `RadioGroup` / `Pagination` / `Breadcrumb` / `Collapse` / `Steps`。

重点：

- `index_of(node)` 保留（行是节点不是实例）；
- `Collapse` 自管 `Expand` 命令并**消费**它；
- `Card` / `Collapse` / `Tabs` 的插入点走 §3.8 的结构规则；
- 宿主注入子节点后，逻辑父仍是宿主，Card 卸载不得递归卸载宿主实例。

### B5 浮层控件（已完成）

`Select` / `MenuItem` / `MenuBar`。

重点：`OverlayDismiss` 由控件消费；未消费时沿逻辑树冒泡给宿主；
浮层内子实例进入逻辑树，B0a 的收敛卸载覆盖。

### B6 列表类（已完成）

`Tree` / `VirtualList`。

重点：§3.11 池化规则；`Scroll` 命令的 `target` 保持滚动容器，
父列表按 `cx.widget_id()` 判当前接收者，不按 `target` 重写。

### B7 markup 收尾（已完成）

- 删除 `Control::on_event`（`src/markup/control.rs:262-279`）与 `Control::sync` 的控件分发；
- `markup::style::apply` 对控件根节点改为 `cx.tell(id, SetStyle(attrs))`，
  结构节点（`Baseline`）仍直写；
- 删除宏里生成的转发：`weaveui-macros/src/lib.rs:722-732`、`922-935`、
  `1263-1270`、`1466-1477`。

### B8 清理与文档（已完成）

删"手动转发"惯例、示例重写、`README` 能力边界、
`docs/WIDGET-DOM.md` / `docs/XML-MVVM.md` / `AGENTS.md` 同步。

### B9（可选）改名

`EventFlow::{Pass, Handled}` → `{Bubble, Stop}`；`CommandOutcome.consumed` →
`stop`；`Ctx::post_to_parent` 与命令冒泡的关系写清。

**总成本：≈ 17.5 人日（含缓冲 19–21）**。关键路径是 B0a → B0b → B1 → B4。

实施备注（2026-12-01）：

- `WidgetSlot` 现在只存 `children`，`parent_of` 反查；
- `Ctx::tell` / `StyleMsg` 已落地，构造期消息在 mounts 之后应用；
- `RawCommand::target` 保持 origin，命令沿逻辑树冒泡；
- 结构写入按「自己 + 逻辑后代」校验目标父节点；
- `Button` 已拆成值句柄 + `ButtonWidget`，事件返回 `Pass`，markup 样式改发 `StyleMsg`；
- B2 完成 `Checkbox` / `Switch` / `Link` / `Tag` / `Badge` / `Loading`：勾选与开关状态
  改由宿主持有，经 `Checked` / `On` 消息写入；`Loading` 的 tick 与定时器归实例，
  宿主不再手动驱动；`Link` 的悬停态、`Tag` / `Badge` 的文本更新都由控件实例处理。
- B3 完成 `TextField` / `InputNumber` / `Slider`：文本与滑块值仍以 DOM 原语状态为唯一真相，
  `TextField::value(cx)` / `Slider::value(cx)` 直接读原语，`InputNumber::value(cx)` 从
  输入框文本解析；写值、宽度、禁用、密码模式都走 `tell`。`InputNumber` 内部的
  `TextField` 成为逻辑子实例，宿主不再二次转发事件。
- B4 已完成 `Tabs` / `List` / `RadioGroup` / `Breadcrumb` / `Collapse` / `Steps` /
  `Pagination`：行仍是节点，控件值句柄只保留行/标记句柄与 `index_of`；选中态、悬停态
  移入实例。`Collapse` 自己消费标题点击；选中 / 当前页由宿主持有。
  `Pagination` 的窗口由 `(page, total)` 派生，值句柄的 `page_root` / `index_of` 接受
  当前页参数；markup 的 `Control` 保存一份视图级页缓存，只用于无 `Ctx` 的动作映射，
  不参与控件渲染真相。

---

## 7. 测试策略

### 7.1 新增断言

| 断言 | 钉住的不变量 |
|---|---|
| 不写任何转发，`pointer_move` 到 Button 后样式变化 | G1 / I6 |
| 切主题后控件配色更新（宿主 `sync` 为空） | G2 / I8 |
| `Click` 经控件沿逻辑树冒泡到宿主，`key` 不变 | I7 |
| `Scroll` 从内层容器冒泡时外层 VirtualList 不认领 | I7 / §2.10 |
| `Collapse` 消费展开命令后宿主收不到 | I7 |
| `tell` 在批末生效，且早于布局（同帧读到新文本宽度） | I6 |
| 构造期 `set_label` 在目标入表后生效 | §2.8 |
| `tell` 目标不是直接逻辑子 → debug panic | I4 |
| `cx.append(card.body, host_child)` 合法；`cx.append(兄弟节点, mine)` panic | I5 |
| 宿主注入 Card body 的实例，逻辑父仍是宿主 | I5 / §3.8 |
| 把兄弟组件的根搬进自己的容器被拒绝 | I5 / §3.8 |
| `remove(控件根)` 被拒绝；必须走 `unmount` | I5 / I9 |
| 移动节点到同一实例的另一个容器后逻辑父不变 | I2 / I5 |
| 嵌套浮层在卸载宿主后全部关闭 | I9 |
| 顶层 build 期 `post` 与 `wake_in` 不丢失、归属正确 | §2.6 |
| `VirtualList` 滚动 100 行后实例数不变 | I10 |
| `Widget` trait 不出现 measure/arrange/paint/hit 方法 | I12（编译期/评审） |

### 7.2 现有测试迁移规则

- 含 `forward!` / `sync_one!` 的宿主（`tests/widget.rs`）：删转发，断言不变 ⇒ 更强的回归；
- `runtime.store().get(node)` 探针：保持不变（读不受 owner 限制）；
- 需要内部零件的探针：改 `runtime.widget::<T>(id)`；
- `tests/architecture.rs`：保持"`widget` 不得依赖 `runtime`"等守卫；
  新增守卫"`layout` / `scene` 不得依赖 `widget`"（若未来有人尝试 UIElement 化，
  这条会第一时间拦住）；
- 旧断言"DOM 是唯一结构真源"改为"视觉结构唯一真源 + 逻辑结构唯一真源"。

---

## 8. 风险与护栏

| 风险 | 护栏 |
|---|---|
| R1 `tell` 退化成 `Emit`（万能消息通道） | 限定为控件属性；目标必须是直接逻辑子；批末应用；不公开 |
| R2 控件 `sync` 覆盖宿主写入 | 属性写权严格 + 消息是唯一入口 + 两阶段 sync |
| R3 视觉事件返回 `Handled` 导致宿主漏派发 | 迁移时逐控件审计；B1 起加事件观察测试；诊断只能兜底 |
| R4 命令冒泡放大命令量 | 只沿逻辑树、有界跳数、预算沿用 `MAX_COMMANDS` |
| R5 `tell` 自激 | `MAX_TELL_ROUNDS` 有界；只允许直接子实例 |
| R6 两棵树再次失同步 | `WidgetSlot` 不存 parent；`children` 是唯一逻辑边；DOM 扫描只做报告 |
| R7 宿主注入 Card body 后误把逻辑父改成 Card | 逻辑父 = 挂载调用方；章节 §3.8 与回归测试钉住 |
| R8 为"单树"诱惑把 Widget 做成 UIElement | §3.2 明确非目标；架构守卫禁止 `layout` 依赖 `widget` |
| R9 测试面广（`tests/widget.rs` 87 KB） | 按批次迁移，每批只动本批控件相关用例 |

---

## 9. 成本明细

| 批次 | 内容 | 人日 |
|---|---|---|
| B0a | 逻辑树收口（children / parent_of / 卸载 / timer / 浮层 / owner 链） | 2 |
| B0b | 消息与路由（tell / flush / 命令冒泡 / 两阶段 sync / 诊断） | 2 |
| B1 | Button 试点 | 1 |
| B2 | 叶子 6 个 | 1.5 |
| B3 | 原语类 3 个 | 2 |
| B4 | 复合 7 个 | 3 |
| B5 | 浮层 3 个 | 1.5 |
| B6 | Tree / VirtualList | 1.5 |
| B7 | markup 收尾 | 1.5 |
| B8 | 清理与文档 | 1.5 |
| | **合计** | **17.5** |

不含：用户面门面（`Kid` / `Controls`，另一条线，见 `docs/CONTROL-ROUTING.md` 后续讨论）、
指针态视觉下沉（可叠加）。

---

## 10. 规格与文档变更清单（B0 之前完成）

`docs/WIDGET-DOM.md`：

| 小节 | 改动 |
|---|---|
| §3.2 两棵树 | 改为"视觉树 Dom + 逻辑树 WidgetTree + owner 绑定"；逻辑 children 归 WidgetTree，不存 parent |
| §3.3 数据归属 | 明确逻辑父子、视觉父子、owner 的各自真源 |
| §4.1 Component | `mount` 返回值语义不变；新增 `tell` 说明 |
| §4.2 Ctx | 新增 `tell`；`append` / `insert_before` 注明"父在逻辑子树内，子 owner == me" |
| §4.3 控件形态 | 重写为"值句柄 + 隐藏实例 + 消息枚举" |
| §4.4 事件与命令 | 事件语义改"Handled = 停止冒泡"；命令加"未消费沿逻辑树冒泡，target 保持 origin" |
| §5.2 挂载卸载 | `flush` 顺序补 tells；逻辑树作为卸载级联依据；浮层迭代收敛 |
| §5.4 主题与 DPI | 改为逻辑先序两阶段 + markup 最后重放 |
| §7 风险与护栏 | 新增 R1–R9 |
| §9 偏差记录 | 追加本方案条目 |

`docs/XML-MVVM.md`：markup 不再生成事件转发；`Control` 只剩属性消息与样式重放；
样式重放是同步阶段最后一步。

`AGENTS.md`：控件条目改为"控件是 Widget 实例"；避坑清单加"不要再写转发"、
"DOM 管视觉树，WidgetTree 管逻辑树，不要互相复制结构"。

`README.md`：能力边界更新（控件自动派发、命令冒泡、逻辑/视觉树分工）。

`docs/CONTROL-ROUTING.md`：把方案 C 标记为"已细化为本文"，保留 B/D/E/F 的评估历史，
并记录"WidgetTree 吞并 Dom / Widget=UIElement"已被否决。

---

## 11. 未决问题

| 编号 | 问题 | 建议 |
|---|---|---|
| Q1 | 控件是否需要向下发消息的通知能力（子控件 → 父控件） | 已有 `post_to_parent` + 逻辑树命令冒泡，先不加 |
| Q2 | `InputNumber` 的步进按钮：实例还是行节点 | 行节点（两个 28×28 的实例开销不值） |
| Q3 | 用户自定义控件是否需要公开 `mount_control` | 暂不公开；等真有第三方控件需求再放开 |
| Q4 | `tell` 的类型不匹配：debug 断言还是编译期 | 只能运行期（类型擦除）；靠强类型句柄限缩调用面 |
| Q5 | `EventFlow` 是否改名 | B9，独立提交，机械改动 |
| Q6 | 稳态下每个控件多一个实例的内存/遍历开销 | 实测 37 控件级页面约 10–80 个实例，可忽略 |
| Q7 | 宿主注入 Card body 的子实例，逻辑父是谁 | **挂载调用方**；插入点只影响视觉父，不改逻辑父 |
| Q8 | 视觉父与逻辑父不同时，事件/命令怎么走 | 事件走视觉 owner 链；命令走逻辑树；两者都从 origin 出发 |
| Q9 | 是否将来把 Widget 做成 UIElement | 本方案明确不做；若要做，先独立原型，不能混在控件迁移里 |
| Q10 | 结构写入能否进入逻辑后代的容器 | 允许；父节点 owner 必须是调用方本身或逻辑后代，子节点仍须 owner == 调用方 |
| Q11 | B5 浮层控件的选项行动态创建、关闭即删，句柄无法稳定保存 | **已按固定池落地**：`Select` 的行挂在隐藏 holder 上，打开时移入浮层、关闭时移回；`MenuItem` / `MenuBar` 沿用同一模式 |
| Q12 | `MenuItem` 选中后要向宿主报告 `Selected(item)`，`MenuBar` 还要协调多个子菜单互斥 | **已落地**：`Ctx::notify_parent(action)` → flush 时调用父实例 `Widget::on_child_action`，父实例可继续 `notify_parent`；`ComponentAdapter` 转发给 `Component::on_child_action`。`MenuItem` 上报 `Toggled` / `Selected`，`MenuBar` 据此关闭其它菜单并再上报 `Selected { menu, item }` |
