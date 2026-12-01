# 控件作为 Widget：设计与改造计划

> 状态：**已选定方向，尚未实现**。本文细化 `docs/CONTROL-ROUTING.md` 的方案 C。
> 权威规格仍是 `docs/WIDGET-DOM.md`：**落地前必须先按 §10 改规格，再改代码**
> （项目纪律：实现决策与规格冲突时先改文档）。
> 文档、注释、提交信息一律用中文。

## 0. 一句话

**让控件成为 `WidgetTree` 里的一等实例（`WidgetId` + 节点 `owner` 指向它），
跨实例的属性写入降级为消息而不是共享 `&mut`；写出权限保持严格。**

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

### 1.2 非目标

- **不做** 声明式 spec 树与跨帧 diff（`docs/CONTROL-ROUTING.md` 方案 E / 旧 `view`+`reconcile`）。
- **不做** 节点级闭包回调（方案 F，已否决）。
- **不做** 把指针态视觉下沉到 `dom`（那是另一条独立方向，可与本文叠加，但**不是本方案的前提**）。
- **不做** 放宽 `owner` 为"子树可写"。本文的结论是：跨实例写入改走消息，写权保持严格。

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

这条是 `docs/CONTROL-ROUTING.md` §2 的核心约束，也是 3.2 那次尝试失败的直接原因
（宿主 / markup / 测试到处直写控件节点）。**本文不动它，改的是"宿主怎么写控件"。**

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
只有**顶层** mount 丢。本文新增的属性消息通道与它同源，B0 必须一并修好，
否则"build 期设的初始属性"会静默丢失。

---

## 3. 目标架构

### 3.1 树的形状不变，只是实例表里多了控件

```text
Dom（唯一结构真源）
  ├─ 宿主节点 …… owner = 宿主 WidgetId
  ├─ 控件节点 …… owner = 控件 WidgetId   ← 新增：控件自己创建自己的节点
  └─ 普通节点 …… owner = 最近创建它的实例

WidgetTree（实例表，仍然不存 children）
  WidgetSlot { widget: Box<dyn Widget>, root: Element, parent: Option<WidgetId> }
```

- 结构、几何、样式仍只有 `Dom` 一个真源；`WidgetTree` 仍不存 children
  （`src/widget/tree.rs:72-102` 的 `owned_widgets` 逻辑继续用，且**自动包含控件**）。
- 控件的父子关系由"宿主 `mount_control` 时传入的 parent 实例"决定，
  与组件完全一致。

### 3.2 控件形态：值句柄（身份 + 零件）+ 实例（状态机）

```rust
// 宿主手里拿到的：轻量值，可 Copy，不含状态
pub struct Button { id: WidgetId, root: Element }

// 实例表里的：状态机 + 结构
pub(crate) struct ButtonWidget { root: Element, label: Element, hovered: bool, pressed: bool, /* … */ }
impl Widget for ButtonWidget { fn build(..) -> Element { .. } fn on_event(..) { .. } fn sync(..) { .. } }
```

宿主调用形状**几乎不变**：

| 操作 | 现在 | 之后 |
|---|---|---|
| 建造 | `Button::build(cx, root, "OK")` | 不变 |
| 读根节点 | `button.root` | 不变 |
| 改文案 | `button.set_label(cx, "x")` | 不变（内部变成消息） |
| 转发事件 | `button.on_event(event, cx)` | **删除** |
| 转发主题 | `button.sync(cx)` | **删除** |

这就是本方案最有价值的一条：**宿主代码只减不增**。

### 3.3 事件：沿 DOM 祖先链 → 最近 owner → 继续冒泡

`route_event` 一行不改。差别只在于控件成为节点 owner，于是：

```text
命中 Checkbox 的方框（owner = CheckboxWidget）
  → CheckboxWidget::on_event（写 hover 样式，返回 Pass）
  → 宿主 Component::on（宿主仍能看到事件，用于业务）
```

**语义澄清（不改类型，只改约定）**：`EventFlow::Handled` 的含义是"**停止冒泡**"，
不是"我处理了"。因此：

- 控件处理**视觉态**一律返回 `Pass`（否则宿主失去观察机会，等价于新的漏派发）；
- 只有"这件事到此为止"（例如容器把滚轮吃满、模态吞掉点击）才返回 `Handled`。

这条要在 B0 加 debug 诊断兜底：`route_event` 沿链返回 `false`（无人接手）且命中节点
非文本叶子时打一条日志——`Runtime` 现在把返回值直接丢弃（`src/runtime/frame.rs:1013`）。
将来可把 `EventFlow::{Pass, Handled}` 改名 `{Bubble, Stop}`（可选，B9）。

### 3.4 命令：单跳 + 未消费冒泡

控件成为 owner 后，原语上报的命令 `target` 会变成控件
（`PrimitiveCtx.widget` = 节点 owner）。宿主因此收不到 `Click`——这是**必须解决**的
代价，`docs/CONTROL-ROUTING.md` 漏记了这一项。

`src/widget/router.rs:1-5` 明确写着"不存在父级认领子级命令的协议"，本方案把它改为：

```text
route(cmd):
  target = cmd.target()
  loop:
    outcome = tree.handle_command(target, cmd)
    if outcome == None (target 已卸载): 丢弃
    drain outcome.commands / timers / tells / mounts
    if outcome.consumed: break
    target = tree.parent_of(target)   // None 则丢弃
    cmd = cmd.with_target(target)     // 已有方法，src/dom/event.rs:475
```

约束：

- **只上行**，树上无环；预算沿用 `MAX_COMMANDS` / `MAX_PENDING`（`router.rs:11-14`）；
- `consumed` 语义从"是否处理"升级为"**到此为止**"；
- 控件默认**不消费** `Click`（Button 只管视觉），所以宿主行为与今天完全一致；
- 自管语义的控件才消费：`Collapse`（展开收起）、`Select`（打开浮层）、`MenuItem`（开菜单）。

### 3.5 属性写入：`Ctx::tell`，批末应用，不放宽 owner

这是本方案的第二个核心决策。

```rust
// 宿主 / markup 侧（同步、立即返回，无帧延迟）
button.set_label(cx, "已保存");     // 内部：cx.tell(self.id, ButtonMsg::Label(text.into()))

// 框架侧
pub(crate) struct PendingTell {
    pub target: WidgetId,
    pub msg: Box<dyn Any>,          // 每个控件一个 msg 枚举
}
```

应用时机：**批末 `flush`**，与挂载/卸载同一处收口，此时目标实例未被借出。

```text
派发（build / on_event / on_command / tick / sync）
  → Ctx 收集 PendingTell
  → flush：先应用 tells，再入表 mounts，再处理 unmounts
  → 帧内统一 drain 失效（frame.rs 步骤 2）
```

为什么不是别的三条路：

| 方案 | 否决理由 |
|---|---|
| 放宽 `owner` 为子树可写，宿主直写控件节点 | 控件 `sync` 会用它自己的（陈旧）字段覆盖宿主写入的样式——`set_disabled` / `set_checked` / `select` 全部失效 |
| `Rc<RefCell<Props>>` 共享 | 旁路状态通道，且变更无法上报失效（只能每帧轮询） |
| 复用 `RawCommand` 加业务变体 | 会把"框架事实"与"控件属性"混成一个枚举；`Emit`/`CustomEvent` 正是因此被删 |
| 直接 `&mut` 拿实例（`widget_mut::<T>`） | 派发期实例表已被借出，借用检查不允许 |

`tell` 的三条护栏（缺一不可）：

1. **目标必须是调用方的子实例**（`parent` 链能到 `cx.widget_id()`，或就是子挂载点的实例），
   debug 断言；
2. **类型不匹配是 debug 断言**，release 下忽略（`apply_msg` 返回 `false`）；
3. **只在批末应用**，禁止在派发中途重入目标实例（避免"自己 tell 自己"时的借用与重入）。

### 3.6 `Widget` 契约扩展

```rust
pub trait Widget: Any + 'static {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;
    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow { EventFlow::Pass }
    fn sync(&mut self, cx: &mut Ctx<'_>) {}
    fn on_command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> bool { false }
    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>) {}

    /// 新增：解释一条属性消息。返回是否消费。
    fn apply_msg(&mut self, _msg: &mut dyn Any, _cx: &mut Ctx<'_>) -> bool { false }

    fn drag_payload_at(..) -> Option<DragPayload> { None }
    fn accepts_drop_at(..) -> bool { false }
}
```

`ComponentAdapter` 一行转发即可（`src/widget/component.rs:64-92`），业务组件不实现它。

### 3.7 结构写入的例外：父必须归我，子可以归别人

`Card` 的 body、`Collapse` 的 content、`Tabs` 的页面容器都是**控件创建的插入点**，
宿主要往里放子节点。若坚持"两端都必须归我"，就只能给每个容器发明 `Msg::Append`。

折中规则（只放宽结构，不放宽属性）：

```text
Ctx::append / insert_before / remove：
  父节点必须 owner == me          （结构写在谁的容器里，就由谁负责）
  子节点不限归属                  （移动不改 owner，DOM 仍是一棵树）
```

这样 `<Card><Button/></Card>` 与 `cx.append(card.body, child)` 都合法，且不引入
"容器消息"这一批样板。这条要写进 `WIDGET-DOM.md` §4.2。

### 3.8 主题同步顺序

`WidgetTree::sync_widgets` 已按 **DOM 先序**（父先子）遍历，控件进表后自动获得正确顺序：

```text
宿主 sync（写自己的容器样式）
  → 控件 sync（按 props 重算自己的样式）
  → 后辈实例 sync
  → markup 在最外层重放 XML 样式与显隐（宿主最后写，覆盖在前）
```

这正是 `docs/XML-MVVM.md` 里"基线 → 控件 sync → XML 重放"的顺序，**不需要新增排序**。

### 3.9 句柄与类型化读回

- 控件值句柄只装 `WidgetId` + 需要暴露的 `Element`（`root`，以及 `Card::body` 这类插入点）。
- 内部零件（`Button.label`、`Checkbox.boxed`、`InputNumber.input_root`）由控件实例持有，
  需要读时走 `WidgetTree::widget::<T>(id)`（新增，与 `component_mut` 同构）：
  测试探针、锚定浮层、`value()` 读回都走这条。
- `Runtime::component_mut::<T>` 语义不变；新增 `Runtime::widget::<T>`（只读）与
  `Runtime::widget_mut::<T>`（**仅限非派发期**，与 `component_mut` 同样的借用约束）。

### 3.10 虚拟列表与池化

- **只给池内行建 Widget，不给数据行建 Widget**：`VirtualList` 的行池是可数的，
  每行一个 `RowWidget`，`rebind` 时只换数据不改实例身份；
- 行内若没有内联控件，行就只是节点（owner = 列表控件），按 `index_of(target)` 判悬停；
- 行内有内联控件（如每行一个删除按钮）时为该行建一个实例，池大小固定 ⇒ 实例数恒定。

### 3.11 浮层归属

`Ctx::open_overlay` 以当前实例为 `owner`（`src/widget/ctx.rs:290-295`）。控件成为实例后，
`Select` / `MenuItem` 的浮层天然归控件所有：

- `OverlayDismiss` 的 target 是控件 ⇒ 控件自己消费；未消费则冒泡给宿主；
- 卸载宿主时 `unmount_recursive` 按 owner 级联关闭（`src/widget/tree.rs:289-323`），已覆盖。

### 3.12 不变量（改造完成后必须成立）

```text
I1  结构与几何的唯一真源仍是 Dom；WidgetTree 仍不存 children。
I2  Node.owner = 创建它的实例；事件派发 = 沿 DOM 祖先链找最近 owner。
I3  属性写权：只写 owner == me 的节点。跨实例的属性写入只走 Ctx::tell。
I4  结构写：父必须归我，子不限归属。
I5  事件：视觉态处理一律返回 Pass（继续冒泡）；Handled 表示停止冒泡。
I6  命令：单跳起步，未消费冒泡到父实例，只上行，预算沿用 MAX_COMMANDS。
I7  主题同步：DOM 先序（父先子）；宿主/XML 覆盖在控件之后写。
I8  挂载/卸载：批末 flush；结构删除经 Removed.owners 上报；浮层按 owner 级联。
I9  池化：只给池内行建实例。
I10 失效：谁写谁上报，Dom.pending 是唯一累加器。
```

---

## 4. 关键协议（伪代码）

### 4.1 挂载控件

```rust
// widget/ctx.rs
impl Ctx<'_> {
    /// 挂载一个控件实例：节归属控件，返回轻量值句柄。
    pub(crate) fn mount_control<W: Widget>(&mut self, parent: Element, mut widget: W) -> WidgetHandle {
        self.mount_any(parent, widget)      // 现有实现，owner 换到子实例
    }
}
```

控件构造函数：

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

`set_label` 取 `&self` 即可（不再需要 `&mut`），因为状态不在值句柄里。

### 4.2 属性消息

```rust
// widget/ctx.rs
pub fn tell(&mut self, target: WidgetId, msg: impl Any) {
    debug_assert!(self.is_child_instance(target), "只能向自己的子实例发属性消息");
    self.tells.push(PendingTell { target, msg: Box::new(msg) });
}

// widget/tree.rs
fn apply_tells(&mut self, dom: &mut Dom, tells: Vec<PendingTell>) -> Vec<PendingTell> {
    let mut next = Vec::new();
    for tell in tells {
        let Some(slot) = self.widgets.get_mut(tell.target) else { continue };
        let mut cx = Ctx::new(dom, tell.target, slot.parent, ..);   // 目标自己的 Ctx
        slot.widget.apply_msg(&mut *tell.msg, &mut cx);             // 内部再产生的 tell 进 next
    }
    next
}
```

`flush` 的形态变为：

```text
flush(dom, tells, mounts, unmounts, removed):
  for round in 0..MAX_TELL_ROUNDS:            // 有界，防止 tell 自激
      tells = apply_tells(dom, tells)
      if tells.is_empty() break
  removed → 清实例
  unmounts → 递归卸载
  mounts → 入表（DOM 根已删则跳过，现有逻辑）
```

### 4.3 派发的副作用收口

`CommandOutcome` 增加 `tells` 字段，与现有 4 条通道并列
（`sync_one` / `handle_command` / `handle_event` / `tick` 四处都要收，
`AGENTS.md` 的避坑清单已提醒"新增通道必须同步，否则批末产物被静默丢弃"）。

```rust
pub struct CommandOutcome {
    pub consumed: bool,
    pub commands: Vec<RawCommand>,
    pub timers: Vec<TimerRequest>,
    pub tells: Vec<PendingTell>,     // 新增
    pub mounts: Vec<PendingMount>,
    pub unmounts: Vec<PendingUnmount>,
}
```

### 4.4 命令冒泡

```rust
// widget/router.rs
for command in batch {
    let mut current = command.target();
    let mut hops = 0;
    loop {
        let Some(outcome) = app.handle_command(current, &current_command, dom) else { break };
        self.enqueue(outcome.commands);
        tells.extend(outcome.tells);
        if outcome.consumed || hops >= MAX_COMMAND_HOPS { break }
        let Some(parent) = app.parent_of(current) else { break };
        current = parent;
        current_command = current_command.clone().with_target(current);
        hops += 1;
    }
}
```

`MAX_COMMAND_HOPS` 只是防御（正常深度 < 10），不参与预算。

---

## 5. 与既有决定的冲突与取舍

| 既有决定 | 冲突 | 本方案的处理 |
|---|---|---|
| `WidgetSlot` 不存 children（2026-11-30） | 无 | 保持；控件进表后 `owned_widgets` 自动覆盖 |
| `owner` 严格相等（`ctx.rs:312`） | **有** | 保持严格；跨实例属性写入改消息，结构写入放宽"子"的一端 |
| 命令单跳、无父级认领（`router.rs:1-5`） | **有** | 改为"未消费则冒泡"，并删掉那句注释同时更新 `WIDGET-DOM.md` §4.4 |
| `RawCommand` 只放框架事实（`Emit` 已删） | 有 | 属性走**独立**的 `tell` 通道，不复用 `RawCommand` |
| 控件=函数+句柄（`WIDGET-DOM.md` §4.3） | **有** | 改为"函数 + 值句柄 + 隐藏实例"，§4.3 重写 |
| `EventFlow` 语义 | 有 | 语义澄清为"停止冒泡"，视觉态一律 `Pass`（改名留到 B9） |
| `docs/CONTROL-ROUTING.md` 方案 B（ControlSlot） | 有 | 淘汰；理由：`tell` 已解决跨实例写入，槽位不再需要 |

---

## 6. 改造批次

每批独立提交、可独立回滚；**不保留过渡双路径**（项目纪律第 1 条），
但允许批次之间短暂共存（旧控件仍手动转发，新控件已自动派发），
因为 B0 是纯增量、B1 起逐控件替换。

### B0 协议层（不改任何控件）

范围：`dom/event.rs`（语义注释）、`widget/ctx.rs`（`tell` / `mount_control` 雏形 / 结构例外）、
`widget/tree.rs`（`apply_tells` / `flush` 签名 / `CommandOutcome.tells`）、
`widget/router.rs`（命令冒泡）、`widget/ui.rs`（修 §2.6 的 `posted` 丢弃）、
`widget/ctx.rs` 的 `Widget::apply_msg` 默认实现。

验收：

- 现有测试全绿（控件仍手动转发，行为不变）；
- 新增单测：命令冒泡一/二/三层；`tell` 批末应用；`tell` 类型不匹配不 panic；
  结构写入"子可归别人"；顶层 mount 期 `post` 不再丢失；
- debug 诊断：`route_event` 无人接手时告警。

回滚：整批删除，不影响现有行为（除 `posted` 修复与冒泡默认生效——两者都应保留）。

### B1 Button 试点（1 人日）

范围：`widget/button.rs` 拆成 `Button`（值）+ `ButtonWidget`（实例）+ `ButtonMsg`；
`Ctx::button` 快捷构造；`examples/widget_demo.rs` 与 `src/markup/control.rs` 的
`Button` 分支；`tests/widget.rs` 的 `forward!` 删除。

验收：`migrated_controls_write_hover_styles_from_events` 改写成**不转发也能 hover**；
宿主 `on`/`sync` 里不再出现 `button.on_event` / `button.sync`；
`Click` 仍到达宿主且 `key == button.root`。

回滚：还原 `button.rs` 与调用点，B0 保留。

### B2 叶子控件（1.5 人日）

`Checkbox` / `Switch` / `Link` / `Tag` / `Badge` / `Loading`。
重点：`Checkbox` 的 `set_checked` 走 `CheckboxMsg::Checked`；勾号 icon 的增删仍在控件内。

### B3 含原语状态的控件（2 人日）

`TextField` / `InputNumber` / `Slider`。
重点：`value()` 读回改走 `tree.widget::<TextFieldWidget>(id)`；
`InputNumber` 的步进按钮成为它的子控件或行节点（二选一，建议行节点 + 内部转发，
避免为两个 28×28 按钮建实例）。

### B4 复合控件（3 人日）

`Tabs` / `List` / `RadioGroup` / `Pagination` / `Breadcrumb` / `Collapse` / `Steps`。
重点：`index_of(node)` 保留（行是节点不是实例）；`Collapse` 自管 `Expand` 命令并**消费**它;
`Card` / `Collapse` / `Tabs` 的插入点用 §3.7 的结构例外，不发明容器消息。

### B5 浮层控件（1.5 人日）

`Select` / `MenuItem` / `MenuBar`。重点：`OverlayDismiss` 由控件消费；
未消费时冒泡给宿主（宿主可能要先弹确认框）。

### B6 列表类（1.5 人日）

`Tree` / `VirtualList`。重点：§3.10 池化规则；`Scroll` 命令仍由列表控件消费。

### B7 markup 收尾（1.5 人日）

- 删除 `Control::on_event`（`src/markup/control.rs:262-279`）与 `Control::sync` 的控件分发；
- `markup::style::apply` 对控件根节点改为 `cx.tell(id, ...)`（消息：`SetStyle(attrs)`），
  结构节点（`Baseline`）仍直写；
- 删除宏里生成的转发：`weaveui-macros/src/lib.rs:722-732`、`922-935`、`1263-1270`、`1466-1477`。

### B8 清理与文档（1.5 人日）

删 `Widget::on_event` 的"手动转发"惯例、示例重写、`README` 能力边界、
`docs/WIDGET-DOM.md` / `docs/XML-MVVM.md` / `AGENTS.md` 同步。

### B9（可选）改名

`EventFlow::{Pass, Handled}` → `{Bubble, Stop}`；`Ctx::post_to_parent` 与命令冒泡合并。

**总成本：≈ 15 人日（含缓冲 16–18）**。关键路径是 B0 → B1（协议验证）→ B4（复合控件）。

---

## 7. 测试策略

### 7.1 新增断言

| 断言 | 钉住的不变量 |
|---|---|
| 不写任何转发，`pointer_move` 到 Button 后样式变化 | G1 |
| 切主题后控件配色更新（宿主 `sync` 为空） | G2 |
| `Click` 经控件冒泡到宿主，`key` 不变 | I6 |
| `Collapse` 消费展开命令后宿主收不到 | I6 |
| `tell` 在批末生效，且早于布局（同帧读到新文本宽度） | I4 |
| `tell` 目标不是子实例 → debug panic | I3 |
| `cx.append(card.body, host_child)` 合法；`cx.append(别家节点, mine)` panic | I4 |
| 卸载宿主后控件实例与浮层一并消失 | I8 |
| `VirtualList` 滚动 100 行后实例数不变 | I9 |

### 7.2 现有测试迁移规则

- 含 `forward!` / `sync_one!` 的宿主（`tests/widget.rs`）：删转发，断言不变 ⇒ 更强的回归；
- `runtime.store().get(node)` 探针：保持不变（读不受 owner 限制）；
- 需要内部零件的探针：改 `runtime.widget::<T>(id)`；
- `tests/architecture.rs`：把"`widget` 不得依赖 `runtime`"等守卫保持不变；
  新增守卫"控件的构造函数不得返回内部状态字段"（可选，靠 review）。

---

## 8. 风险与护栏

| 风险 | 护栏 |
|---|---|
| R1 `tell` 退化成 `Emit`（万能消息通道） | 限定为**控件属性**；目标必须是子实例；批末应用；禁止向下游发 |
| R2 控件 `sync` 覆盖宿主写入 | 宿主不直写控件节点（写权严格）+ 消息是唯一入口 |
| R3 视觉态返回 `Handled` 导致宿主漏派发 | B0 的 debug 诊断；`migrated_controls...` 覆盖 9 个控件 |
| R4 命令冒泡放大命令量 | 只上行、有界跳数、预算沿用 `MAX_COMMANDS` |
| R5 `tell` 自激（apply 里再 tell 自己） | `MAX_TELL_ROUNDS` 有界；debug 断言检测 |
| R6 测试面广（`tests/widget.rs` 87 KB） | 按批次迁移，每批只动本批控件相关用例 |
| R7 复合控件行既非实例也非控件，事件语义模糊 | 明确"行是节点"：`index_of` + 控件自己的 `on_event` 判行 |

---

## 9. 成本明细

| 批次 | 内容 | 人日 |
|---|---|---|
| B0 | 协议层（tell / 冒泡 / 结构例外 / 诊断 / posted 修复） | 2 |
| B1 | Button 试点 | 1 |
| B2 | 叶子 6 个 | 1.5 |
| B3 | 原语类 3 个 | 2 |
| B4 | 复合 7 个 | 3 |
| B5 | 浮层 3 个 | 1.5 |
| B6 | Tree / VirtualList | 1.5 |
| B7 | markup 收尾 | 1.5 |
| B8 | 清理与文档 | 1.5 |
| | **合计** | **15.5** |

不含：用户面门面（`Kid`/`Controls`，另一条线，见 `docs/CONTROL-ROUTING.md` 后续讨论）、
指针态视觉下沉（可叠加）。

---

## 10. 规格与文档变更清单（B0 之前完成）

`docs/WIDGET-DOM.md`

| 小节 | 改动 |
|---|---|
| §3.2 两棵树 | 实例表新增"控件实例"，重申仍不存 children |
| §3.3 数据归属 | "视觉状态"一行改为"控件实例字段 → `Node.style`，宿主经 `tell` 写入" |
| §4.1 Component | `mount` 返回值语义不变；新增 `tell` 说明 |
| §4.2 Ctx | 新增 `tell`；`append`/`insert_before` 注明"子可归别人" |
| §4.3 控件形态 | 重写为"值句柄 + 隐藏实例 + msg 枚举" |
| §4.4 事件与命令 | 事件语义改"Handled = 停止冒泡"；命令加"未消费冒泡" |
| §5.2 挂载卸载 | `flush` 顺序补 `tells` |
| §7 风险与护栏 | 新增 R1–R5 |
| §9 偏差记录 | 追加本方案条目 |

`docs/XML-MVVM.md`：markup 不再生成事件转发；`Control` 只剩属性消息与样式重放。
`AGENTS.md`：控件条目改为"控件是 Widget 实例"，避坑清单加"不要再写转发"。
`README.md`：能力边界更新（控件自动派发、命令冒泡）。
`docs/CONTROL-ROUTING.md`：把方案 C 标记为"已细化为本文"，保留 B/D/E/F 的评估历史。

---

## 11. 未决问题

| 编号 | 问题 | 建议 |
|---|---|---|
| Q1 | 控件是否需要向下发消息的通知能力（子控件 → 父控件） | 已有 `post_to_parent` + 命令冒泡，先不加 |
| Q2 | `InputNumber` 的步进按钮：实例还是行节点 | 行节点（两个 28×28 的实例开销不值） |
| Q3 | 用户自定义控件是否需要公开 `mount_control` | 暂不公开；用户用 `Component` + `Ctx::mount`，等真有第三方控件需求再放开 |
| Q4 | `tell` 的类型不匹配：debug 断言还是编译期 | 只能运行期（类型擦除）；靠"构造函数返回强类型值句柄"限缩调用面 |
| Q5 | `EventFlow` 是否改名 | B9，独立提交，机械改动 |
| Q6 | 稳态下每个控件多一个实例的内存/遍历开销 | 实测：37 控件级页面约 10–80 个实例，可忽略；顺带获得 `sync`/`tick` 的自动覆盖 |
