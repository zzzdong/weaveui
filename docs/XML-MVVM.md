# XML 描述 UI + ViewModel 绑定（`feat/xml-mvvm`）

> 分支：`feat/xml-mvvm`
> 建立日期：2026-11-28
> 状态：**实施中**。与 `docs/WIDGET-DOM.md` 冲突时以本文为准，并在文末「偏差记录」留痕。

---

## 0. 一句话

XML 只在 `build` 期**物化一次**（和 HTML 解析成 DOM 同构），之后所有更新仍由 Component 经
`Ctx` 直写 DOM；VM 的字段变更由生成的 setter 打一个脏位，`flush` 按脏位写回节点。
没有每帧重建、没有全树 diff、没有依赖追踪图。

## 1. 目标与非目标

### 1.1 目标

1. 结构用 XML 声明：标签 = 现有控件的构造函数，属性 = 构造函数参数 / `Style` 字段 / 绑定。
2. **命令用 XML 生成接口**：每个 `on-click` / `on-change` 生成 `{Vm}Commands` 的一个方法，
   实现者只写业务操作；`view.dispatch` 把命令直接派发给实现。
3. `#[view_model]` 在编译期读取 XML，生成：**具名句柄**（每个 `id` 一个字段）、
   **命令 trait**、**动作枚举**（手动模式）、**字段 setter（写值 + 记脏）**、**`flush`**、
   控件事件转发、主题 `sync`。
4. 更新模型四条路都保留（详见 §8）：
   - **VM 外壳**：`#[view_model(..., ui)]` → `impl {Vm}Commands` + `mount({Vm}Ui::new(vm))`，
     零 `Component` 样板；
   - 命令 trait（自己写 `Component`）：`dispatch` → `apply_all`；
   - MVVM：`vm.set_count(3)` → `view.flush(cx, &mut vm)` 只写脏字段；
   - MVP：`view.set_count(cx, 3)` 直接落地，完全由调用方控制时机。
5. 逃生门：任何绑定节点都能拿到 `Element`（`Control::node()`），随时绕过绑定层直写 DOM。

### 1.2 非目标

- 不做 CSS 选择器 / 层叠 / 继承 / 百分比长度（`Length` 只有 `Auto | Px`）。
- 不做每帧 XML 重解析、不做虚拟 DOM、不做全树 Reconciler。
- 不做运行时反射式绑定（`{vm.x.y}` 全部在编译期展开成 Rust 路径）。
- 不做热重载（改 XML 触发重编译，见 §9 第 8 条）。
- 不做"trait 里再生成字段 getter"：绑定仍读 VM 结构体字段，trait 只管命令。

## 2. 与 retained 架构的关系

| 事实 | 位置 | 对绑定层的意义 |
|---|---|---|
| 写入点分类失效（唯一分类表） | `dom/invalidate.rs` `between()` | 绑定只需要调 `Ctx::set_*`，不需要通知机制 |
| 写入幂等、等值短路 | `dom/store.rs` `set_text` / `set_parts` | 全量重放安全；脏位只省格式化开销 |
| 句柄即身份、`owner` 校验 | `dom/store.rs`、`widget/ctx.rs` | XML 的 `id` 直接成为 `Element` 字段 |
| 结构只建一次 | `widget/ctx.rs` `Component::build` | 物化一次即可，静态部分永不 diff |

与 `WIDGET-DOM.md` §1.2 的关系：那条"不做声明式 DSL / 虚拟 DOM"针对的是
**每帧重建声明树 + 全树 reconcile**；本方案是一次性物化 + 显式失效上报，
心智模型是 XAML / WinForms 绑定，不是 React / Slint。§1.2 措辞已同步修订。

## 3. 分层与依赖

```text
用户代码      App(Component) ── 持 VM + 生成的 View
                │
markup（新）  XML 解析 · 控件构造 · 样式属性 → Style · Control 句柄
                │  只用公开 API：Ctx / 控件构造函数 / 控件 setter
weaveui-macros  属性宏：读 XML → 生成 View / setter / flush / action
widget        Ctx · 控件 · UiTheme                    （不变）
dom           写 API · 失效分类 · 句柄                 （+ insert_before）
layout/scene/render/text/platform                     （不变）
```

硬约束：

- `markup` 只依赖 `dom` / `widget`；`widget` / `dom` **不得**依赖 `markup`。
- `weaveui-macros` 不依赖 `weaveui`（只生成 `::weaveui::...` 全路径代码）。
- `markup` 是 feature `markup`（默认关闭），关闭时核心库零宏、零 XML 依赖。

## 4. XML 语法（v1 词表）

```xml
<Column id="root" padding="20" gap="12">
  <Text id="title" font="@font-title-large" color="@text-color-primary" text="{title}"/>

  <Row gap="8" align="center">
    <Button id="inc" label="+1" on-click="Increment"/>
    <Text id="count" text="{count}"/>
  </Row>

  <Input id="name" placeholder="姓名" value="{name}" on-change="Rename"/>
  <Switch  id="running" on="{running}" on-change="Toggle"/>
  <Slider  id="volume" min="0" max="100" value="{volume}" on-change="SetVolume"/>
  <Progress id="bar" value="{ratio}"/>

  <if id="adv" test="{advanced}">
    <Text text="高级选项已展开"/>
  </if>

  <for id="rows" each="{rows}" key="id">
    <Row id="row" gap="6" on-click="Pick">
      <Text id="label" text="{name}"/>
      <Button id="remove" label="删除" on-click="Remove"/>
    </Row>
  </for>
</Column>
```

> 事件属性用连字符（`on-click` / `on-change`），不用 `on:click`：`on:` 是 XML 命名空间前缀，
> 未声明 `xmlns:on` 时解析器会直接报错，换连字符可以免掉每个文件一行声明。

### 4.1 标签

| 分组 | 标签 |
|---|---|
| 容器 | `Div` `Column` `Row` `Grid` `Center` `Scroll` `Card`（子元素进 body） `Collapse`（子元素进 content） |
| 文本 / 展示 | `Text` `Button` `Tag` `Badge` `Avatar` `Link` `Loading` `Progress` `Statistic` `Divider` |
| 反馈 / 空态 | `Alert` `Empty` |
| 复合 / 选择 | `Select` `Tabs` `List` `RadioGroup` `Steps` `Pagination` `Breadcrumb` |
| 表单 | `Input` `InputNumber` `Switch` `Checkbox` `Slider` |
| 媒体 | `Icon`（`name` 取 `dom::Icon` 变体名） |
| 结构 | `if`（显隐，见 §4.4） `for`（重复区，见 §4.5） `Dialog`（浮层，见 §4.6） `Window`（子窗口，见 §4.8） |

未接入的控件（`Tree` `MenuBar` `MenuItem` `Message` `Image`）：用 `Control::node()`
逃生门手写，或等后续阶段。原因分别是——`Tree`/`MenuBar` 的数据结构（`TreeNode` /
嵌套菜单项）XML 表达不了、`Message`/`MenuItem` 是浮层语义、`Image` 需要像素（库内不解码）。
**未知标签在 build 期 panic 并给出标签名 / id**。
对照 `examples/gallery.rs` 与 `examples/xml_gallery.xml` 可以看清两套词表的差集：
XML 版覆盖上表全部标签，未接入的六个控件只在纯代码版里出现。

### 4.2 属性

| 类 | 例子 | 语义 |
|---|---|---|
| 构造参数 | `label` `placeholder` `min` `max` `step` `items` `options` `total` `page` `current` `selected` `kind` `title` `tone` `variant` `size` | 传给控件构造函数 |
| 浮层 | `open="{bool}"`（`<Dialog>`）`mask="true/false"` `dismiss="none/escape/outside/all"` `on-dismiss="Action"` | 见 §4.6 |
| 样式 | `padding` `margin` `gap` `width` `height` `bg` `color` `radius` `font` `border-color` … | 构造后**合并**进 `Style` |
| 自适应 | `fill="viewport"`（根节点填满视口） `grow` `align` `justify` | 见 §4.7 |
| Grid | `columns="78 1fr auto"`（列轨道，最多 12 条） `span="2"` / `span="2x3"`（子项跨列/跨行） `display="grid"` | 见 `docs/WIDGET-DOM.md §4.5`；`gap` 同时给列距和行距 |
| 绑定 | `text="{field}"` `value="{field}"` `current="{field}"` `page="{field}"` `selected="{field}"` `on="{field}"` `checked="{field}"` `disabled="{field}"` `test="{field}"` | 编译期展开 |
| 事件 | `on-click="Action"` `on-change="Action"` | 生成动作枚举项 |
| 提示 | `tooltip="..."` | `Dom::set_tooltip` |

`items` / `options` 用逗号分隔（`items="甲,乙,丙"`）。同一个属性名既是构造参数又是绑定名时，
字面量走构造、`{字段}` 走绑定（`selected="0"` 是初始选中，`selected="{index}"` 是绑定）。
把 `{...}` 写在**不可绑定**的属性上（例如 `placeholder="{x}"`）是**编译错误**，不会被静默忽略。

`<Grid>` 用 `columns` 声明列轨道，子项按 DOM 顺序行优先放置：

```xml
<Grid id="form" width="480" columns="78 1fr" gap="8 6">
  <Text span="2" text="连接信息" />
  <Text text="主机" />
  <Input id="host" />
  <Text span="2" text="端口默认 22" />
</Grid>
```

`span="2"` 跨两列，写成 `span="2x3"` 则跨两列三行；轨道语法为 `px`（裸数字或 `px` 后缀）、
`fr`、`auto`。详细求解规则见 `docs/WIDGET-DOM.md §4.5`。

### 4.3 绑定规则（由字段类型 + 属性名决定，不看标签）

| 属性 | 字段类型 | 生成调用 |
|---|---|---|
| `text` | 任意 `Display` | `Control::set_text(&v.to_string())`（`String` 用 `as_str`） |
| `value` | `String` | `Control::set_str(&v)` |
| `value` | 数值 | `Control::set_number(v as f64)` |
| `current` / `page` / `selected` | 数值 | 同上（`set_number` 按控件解释成下标） |
| `on` / `checked` | `bool` | `Control::set_bool(v)` |
| `disabled` | `bool` | `Control::set_enabled(!v)` |
| `test`（仅 `<if>`） | `bool` | `Control::set_visible(v)` |

支持的标签（其余组合会在 `build` 期 panic，报错里带标签名）：

| 属性 | 可挂的标签 |
|---|---|
| `text` | `Text` `Button`（改文案） `Tag` `Avatar` `Loading` `Statistic` `Alert`（改文案节点） |
| `value`（String） | `Input` |
| `value`（数值） | `Slider` `Progress` `InputNumber` `Badge` |
| `current` | `Steps` |
| `page` | `Pagination` |
| `selected` | `Select` `Tabs` `List` `RadioGroup` |
| `on` / `checked` | `Switch` `Checkbox` |
| `disabled` | `Button` `Input` |
| `test` | `<if>` |

`Control` 在对不上的变体上 **panic**（编程错误，测试覆盖），不做静默套用；
`build` 末尾的全量套用会把这类错误暴露在启动时，而不是某一帧。

**`Collapse` 的 `expanded` 不能绑定**（`expanded="{flag}"` 是编译错误）：展开/收起是控件
自己响应用户点击的状态，写 `expanded="true"` 只决定初始态。要读当前态用
`Control::is_expanded()`。

### 4.3.1 `Ref<T>` 值源：帧末按版本扫描

VM 字段声明为 `weaveui::markup::Ref<T>` 时，绑定从「setter + 脏位」切换为
「版本号 + 帧末扫描」（设计动机见 `docs/dom.md §3.4`）：

```rust
use weaveui::markup::Ref;
use weaveui::view_model;

#[view_model(file = "counter.xml", ui)]
#[derive(Default)]
struct CounterVm {
    count: Ref<i64>,
}

impl CounterVmCommands for CounterVm {
    fn increment(&mut self) {
        self.count.set(self.count.get() + 1); // 不需要 cx，也没有生成的 setter
    }
}
```

- XML 写法不变（`{count}`），**字段类型决定值源**：普通字段走 setter + 脏位，
  `Ref<T>` 走版本扫描；同一 VM 可以混用。
- `text` / `value` / `on` / `checked` / `disabled` / `test`、`<for each>`、
  `<Dialog open>` / `<Window open>` 以及弹层面板绑定都支持 `Ref`。
- `Ref` 字段**不生成 setter、不占 `u32` 脏位**；`set(&self, ...)` 与
  `update(&self, |value| ...)` 只递增版本号。
- 扫描在 `flush` 末尾（命令与 tick 之后、布局之前）执行：版本变了才写 DOM。
  外部持有同一份 `Ref` 克隆改值，下一帧自动生效；手动模式也可以直接调
  `view.scan(cx, &vm)`。
- 同一个 `Ref` 克隆给多个 VM / View 即可跨组件共享，没有状态复制
  （`tests/markup_ref.rs` 有双组件用例）。
- `<if>` 仍只切 `display`，`<for>` 仍由 `ListBinder` 按 key 复用行；结构绑定不重建整棵树。
- 纯代码模式不使用 `Ref`：控件句柄本来就是 `set_xxx(cx, ...)` 直写。

### 4.4 `<if>` 语义：显隐，不增删

`<if id="adv" test="{flag}">…</if>` 编译成：一个包装 `Div`（必须有 `id`），子树**始终存在**，
`flag` 变化时只切 `display`。理由：无结构 churn、无句柄失效、输入状态保留。
需要"延迟构造"是另一个语义，v1 不做，不要混进同一个属性。

### 4.5 `<for>` 语义：按 key 复用行

```xml
<for id="rows" each="{rows}" key="id">
  <Row id="row" on-click="Pick">
    <Text id="label" text="{name}"/>
  </Row>
</for>
```

- `id`：生成的 `ListBinder` 字段名（`<for>` 本身不生成 `Control`，样式属性只在构建期生效）。
- `each="{字段}"`：VM 上的 `Vec<T>`。
- `key="字段"`：数据项 `T` 上用来对齐行的字段（必须 `'static`：整数 / `String` / `Arc<str>`）。
- 只能有**一个**元素子节点作为行模板，模板根元素必须有 `id`。
- 模板内的绑定字段属于 `T`（不是 VM）；`on-click` / `on-change` 生成**带行下标**的动作
  `Action::Name(usize)`。
- 数据项类型对宏不可见：`value` 走 `Control::set_value`（按值类型选字符串/数值分支），
  `text` 走 `Display`，字段写错由 rustc 报"no field"。

对齐规则（[`ListBinder::sync`]）：key 相同 → 复用同一批节点并重放行内绑定；新增 → 建一行；
消失 → 删该行子树；顺序变化 → 只移动位置真的变了的行（`insert_before`），纯 append 零移动。
**行内不需要脏位**：行内写入是幂等的，未变化的字段不产生失效。

v1 不支持：嵌套 `<for>`、模板内的 `Tabs` / `Select` 索引动作（两者都会在编译期报错）。

### 4.6 `<Dialog>` 语义：浮层 + 面板

```xml
<Dialog id="confirm" open="{show}" on-dismiss="Close">
  <Text id="question" text="{question}"/>
  <Row gap="8">
    <Button id="ok" label="确定" on-click="Confirm"/>
  </Row>
</Dialog>
```

- `open="{字段}"`：VM 上的 `bool`，**它是开合的唯一真源**。`flush` 按它处理：
  打开时 `Ctx::open_overlay` 建浮层并把子元素物化进面板，关闭时 `close_overlay` 整棵回收。
- 子元素进一个自动生成的**面板 `Div`**（`id="{id}__panel"`）；`<Dialog>` 上的样式属性
  （`padding` `bg` `width` …）落在面板上，`<Dialog>` 本身不进主树。
- 面板自带一组**卡片默认样式**：`bg="@bg-color-container"`、`radius="@radius-medium"`、
  `padding="24"`、`gap="12"`、`shadow="@shadow-3"`、`min-width="240"`。没有这组默认值，
  对话框就是"内容直接浮在遮罩上"，看起来像背景透明。写同名属性即可覆盖（`padding="8"`）。
- 浮层默认居中、按内容定尺寸（`fit_content`）；`mask="false"` 关掉遮罩（默认模态）。
- `dismiss="none|escape|outside|all"` 决定框架拦什么；**只有写了 `on-dismiss="动作名"`
  才会默认变成 `all`**，否则强制 `none`——拦了却没人处理比不拦更糟。
- 面板内的绑定字段属于 **VM**（不是数据项）；打开期间每次 `flush` 都重放一次（幂等）。

限制（v1）：`<Dialog>` 只能放在主视图里（不能在 `<for>` 行模板或另一个 `<Dialog>` 里）；
关闭再打开会重建面板，面板内的输入态不保留；面板里暂不支持 `<for>`。

### 4.7 自适应尺寸（窗口变化时跟着变）

三件事各管一段，缺一段就会"窗口变大、界面不动"：

1. **根节点 `fill="viewport"`**。顶层组件 的根挂在一层不可见的 DOM 根下：交叉轴（宽度）
   默认 stretch 已经会填满，但**主轴（高度）默认是内容尺寸**——不显式声明就永远撑不满窗口。
   声明后布局把视口的可用空间写成根的确定尺寸；`Runtime::resize` 把根标脏，下一帧按新视口重解。
2. **内容区 `<Scroll grow="1">`** 吃掉剩余高度：窗口变矮时它变矮并出现滚动条，而不是把内容
   顶出屏幕。`Scroll` 的尺寸完全由样式与 flex 决定（`width` / `height` 缺省 `Auto`）。
3. **容器默认 `align-items: stretch`**（与 CSS 的 `normal` 一致）：`Div` / `Column` / `Scroll`
   的子项跟着父容器变宽；想要"内容宽度"就写 `align="start"`。`Row` 仍然是 `align="center"`。

```xml
<Column id="root" fill="viewport" padding="20" gap="12">
  <Text id="title" font="@font-title-large" text="{title}"/>   <!-- 固定不动 -->
  <Scroll id="content" grow="1" gap="12">                       <!-- 剩余高度给它 -->
    …可滚动的内容…
  </Scroll>
</Column>
```

### 4.8 `<Window>` 子窗口实体

平台层本来就支持多窗口（一窗口一份 `Runtime` / `Host`），XML 层现在可以直接声明：

```xml
<Button label="设置…" on-click="OpenSettings"/>
<Window id="settings" open="{show_settings}" vm="SettingsVm"
        title="设置" width="340" height="220"/>
```

- `open="{字段}"`：VM 上的 `bool`。与 `<Dialog>` 对称，但目标是**另一个 OS 窗口**
  而不是本窗口的浮层；`WindowSlot` 记住打开票据，父窗口把 `open` 改回 false 即可关掉它。
- `vm="TypeName"`：子窗口的 VM 类型，必须也是 `#[view_model(..., ui)]`，宏据此引用
  `TypeNameApp` 与 `TypeName::default()`。v1 **不支持内联内容**（把子窗口写进自己的 XML）。
- `title` / `width` / `height` 是字面量（不是绑定），构成 `WindowOptions`。
- 打开请求自带 UI 工厂：`with_builder(|runtime, launcher| { runtime.mount(子 App::build_ui(...)) })`，
  因此不需要全局窗口注册表，多开同一个子窗口也天然成立；关闭按 **ticket** 走，
  即使窗口还没建好也不会丢。
- **关闭是命令，不是反向绑定**：`on-close="Action"` 是外部关窗（点 X / 平台关闭）时
  调用的单元命令，实现者在 `impl {Vm}Commands` 里用 `set_xxx` 修改 VM 状态。
  XML 里写 `closed="{字段}"` 会**编译报错**并提示改用 `on-close`——整套绑定保持单向
  （VM → DOM），没有特例。
- 用户点子窗口 X 关掉它时，平台把 `WindowOptions` 里携带的共享存活标志写成 false；
  父侧 `WindowSlot::is_open()` 因此自愈，`flush` 取走关闭事件并调用 `on-close`，
  下一次 `apply_all` 按 VM 的 `open` 值决定开合。不会出现"必须再点一次关闭才能重开"的僵局。
- 视图上也能直接读状态：`view.settings.is_open()`（`WindowSlot`）。
- `<Window>` 只能出现在主视图（不在 `<for>` 行模板 / `<Dialog>` 里），且需要 launcher：
  `ui` 模式由生成的 `{Vm}App` 自动注入；手动模式调 `view.set_launcher(...)`。
  离屏测试用 `weaveui::window::NoLauncher`。

**窗口应用**：`#[view_model(file = "...", ui, title = "...", width = ..., height = ...)]`
额外生成 `{Vm}App`（实现平台无关的 `WindowApp`），一行启动：

```rust
weaveui::window::run_app(CounterVmApp::new(initial_vm()))?;
```

`run_app` 在无 winit 的构建里返回 `NoPlatform`，所以生成代码始终可编译。

## 5. 运行时 `markup` API

```rust
pub fn build(cx: &mut Ctx<'_>, xml: &str) -> Built;              // 根元素必须自带父节点（create）
pub fn build_in(cx: &mut Ctx<'_>, parent: Element, xml: &str) -> Built; // 行模板 / 弹层面板
pub fn dialog_spec(cx: &Ctx<'_>, mask: bool, escape: bool, outside: bool) -> OverlaySpec;

pub struct Built { /* root + id → Control */ }
impl Built {
    pub fn root(&self) -> Element;
    pub fn node(&self, id: &str) -> Element;      // 动作表用（可重复读）
    pub fn take(&mut self, id: &str) -> Control; // View 字段用（取走所有权）
}

/// XML 里每个元素构造出的句柄：内部按标签持有具体控件（或纯结构节点），
/// 另外记住原始样式声明、显隐三态与主题基线。
pub struct Control { /* inner + style + visible: Option<bool> + baseline */ }
impl Control {
    pub fn node(&self) -> Element;
    pub fn content_parent(&self) -> Element; // 子节点挂哪（Card 是 body）
    pub fn selected_index(&self) -> Option<usize>; // 仅 Pagination 的视图级页缓存
    pub fn row_node(&self, index: usize) -> Option<Element>; // 复合控件的行节点
    pub fn choose(&mut self, cx: &mut Ctx<'_>, index: Option<usize>);
    pub fn is_expanded(&self, store: &Dom) -> Option<bool>;
    pub fn set_text(&mut self, cx: &mut Ctx<'_>, value: &str);
    pub fn set_str(&mut self, cx: &mut Ctx<'_>, value: &str);
    pub fn set_number(&mut self, cx: &mut Ctx<'_>, value: f64);
    pub fn set_bool(&mut self, cx: &mut Ctx<'_>, value: bool);
    pub fn set_enabled(&mut self, cx: &mut Ctx<'_>, enabled: bool);
    pub fn set_visible(&mut self, cx: &mut Ctx<'_>, visible: bool);
    pub fn set_value<V: ControlValue>(&mut self, cx: &mut Ctx<'_>, value: V); // 行模板用
    pub fn sync(&mut self, cx: &mut Ctx<'_>);
}
```

控件事件与命令不再由 markup 转发：已迁移控件由框架直接派发，命令沿逻辑树冒泡。
`Control` 只剩属性绑定、样式重放、显隐与动作映射。

```rust

/// 一条命令的处理结果：业务动作 / 控件自管 / 无关。
pub enum CommandFlow<A> {
    Action(A),
    Consumed,
    Ignored,
}

pub trait ControlValue { fn write(self, control: &mut Control, cx: &mut Ctx<'_>); }
// 实现：String / &str / Arc<str> → set_str；f32/f64/整数 → set_number。bool 故意不实现。

pub trait RowKey: Any { fn same(&self, other: &dyn RowKey) -> bool; } // 通配实现，精确比较
pub trait RowView { fn root(&self) -> Element; }

pub struct ListBinder<V> { /* container + Vec<(key, V)> */ }
impl<V: RowView> ListBinder<V> {
    pub fn new(container: Element) -> Self;
    pub fn len(&self) -> usize;
    pub fn row(&self, index: usize) -> Option<&V>;
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut V>;
    pub fn lookup<R>(&self, node: Element, probe: impl Fn(&V, Element) -> Option<R>) -> Option<(usize, R)>;
    pub fn sync<T, K: RowKey>(
        &mut self, cx: &mut Ctx<'_>, items: &[T],
        key: impl Fn(&T) -> K,
        build: impl Fn(&mut Ctx<'_>, Element) -> V,
        apply: impl Fn(&mut V, &mut Ctx<'_>, &T),
    );
}
```

- **根元素必须是容器**（`Div/Column/Row/Grid/Center/Scroll`）：`Component::build` 没有父节点，
  根必须被 `create` 出来而非 `create_child`。
- 根元素的 `id` 由生成视图的 `view.root: Element` 承载，**不生成 `Control` 字段**，
  也不能承载绑定 / 动作（需要就包一层容器）。根节点的主题基线由
  `Built::root_structural()` 交给生成视图保存，`sync` 时重放。
- **`set_visible` 是三态**：`Control` 内部的 `visible: Option<bool>`。`None` 表示 XML 没
  声明显隐，`sync` 时保留 XML 自己的 `display`（所以 `<Div display="none">` 不会被
  主题切换改成可见）；`Some` 才是 `<if test>` 的显式覆盖。
- 样式属性走"读-改-写"合并；组件面用 `cx.edit_visual` / `edit_layout`，
  `markup` 内部用同样的路径。直接 `cx.set_style(Style::default())` 会抹掉控件构造函数
  写好的默认样式。
- 结构节点（`Div/Column/Row/Grid/Center/Scroll` / `Divider` / `Text`）没有 `Widget` 对象，
  主题切换由 `Baseline` 重算：容器背景、滚动条 token 色、分割线颜色、默认字体与文字色。

## 6. `#[view_model]` 生成物

宏参数：

| 参数 | 作用 |
|---|---|
| `file = "路径"`（必填） | XML 路径，**相对 crate 根目录** |
| `ui` | 额外生成 `{Vm}Ui` 外壳（持有 VM + 视图，代劳全部 `Component` 方法，见 §8.0） |

```rust
#[view_model(file = "ui/counter.xml")]
#[derive(Default)]
struct CounterVm {
    title: String,
    count: i64,
    name: String,
    running: bool,
    volume: f64,
    advanced: bool,
}
```

生成：

```rust
struct CounterVm { …, #[doc(hidden)] __weaveui_dirty: u32 }   // 宏重写结构体、注入脏位

impl CounterVm {
    pub fn set_title(&mut self, v: impl Into<String>);   // 写值 + 记脏
    pub fn set_count(&mut self, v: i64);
    pub fn take_dirty(&mut self) -> u32;                 // 供 flush 取走
}

/// 由 XML 动作生成的命令接口：实现者提供业务操作。
pub trait CounterVmCommands {
    fn increment(&mut self);
    fn rename(&mut self, value: &str);
    fn remove(&mut self, index: usize);
}

pub enum CounterVmAction { Increment, Rename, Toggle, SetVolume, Pick(usize), Remove(usize) }

pub struct CounterVmView {
    pub root: Element,
    pub title: Control, pub count: Control, pub name: Control,
    pub running: Control, pub volume: Control, pub adv: Control,
    inc: Control,                                        // 无绑定但参与动作
    pub rows: ListBinder<CounterVmRowsRow>,              // <for id="rows">
    pub confirm: Option<CounterVmConfirmDialog>,         // <Dialog id="confirm">
    actions: HashMap<Element, CounterVmAction>,
}

// `<for>` 的行视图（每个 for 一组：行结构 + 行的动作枚举）
pub struct CounterVmRowsRow {
    pub row: Control, pub label: Control, pub remove: Control,
    actions: HashMap<Element, CounterVmRowsRowAction>,
}
pub enum CounterVmRowsRowAction { Pick, Remove }
impl RowView for CounterVmRowsRow { /* root() = row.node() */ }

// `<Dialog>` 的浮层视图（打开时才存在）
pub struct CounterVmConfirmDialog {
    handle: OverlayHandle,               // 关闭时用它
    panel: Control,                      // 自动生成的面板 Div
    pub question: Control, pub ok: Control,
    actions: HashMap<Element, CounterVmAction>,
}
impl CounterVmConfirmDialog {
    pub fn root(&self) -> Element;        // = handle.root（OverlayDismiss.key）
    pub fn panel(&self) -> Element;
    fn build(cx) -> Self;                // open_overlay + build_in(panel)
    fn apply(&mut self, cx, vm: &CounterVm);  // 面板绑定（每次 flush 重放）
    fn action_for(&self, cmd) -> Option<CounterVmAction>; // 含 OverlayDismiss
}

impl CounterVmView {
    pub fn build(cx: &mut Ctx<'_>, vm: &CounterVm) -> Self;   // 建树 + 全量套用一次
    pub fn flush(&mut self, cx: &mut Ctx<'_>, vm: &mut CounterVm); // 只写脏字段
    /// 命令 → trait 方法（推荐入口）；控件自管的命令在这里被消费。
    pub fn dispatch<M: CounterVmCommands>(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>, vm: &mut M) -> bool;
    /// 手动入口：拿回动作枚举自己处理。
    pub fn handle_command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> CommandFlow<CounterVmAction>;
    /// 纯映射，不含控件自管。测试 / 特殊场合用。
    pub fn action_of(&self, cmd: &RawCommand) -> Option<CounterVmAction>;
    pub fn sync(&mut self, cx: &mut Ctx<'_>);                 // 主题：重放样式
}
```

约定：

- 字段名 = `id` 把 `-` 换 `_`；重名 / 非法标识符是编译错误。
- **每个 `id` 都生成一个 `Control` 字段**（根元素除外）；`sync` 统一重放样式与显隐。
- 动作名必须能转成 `PascalCase` 枚举项（`"Increment"` → `Increment`）。
- `on-change` 在 `Input` 上等价于 `TextChanged` 命令；在 `Switch/Checkbox` 上是 `Click`。
- 复合控件（`Tabs`/`Select`）的点击 key 是行节点，`action_of` 用 `index_of` 解析成
  `Action::Pick(usize)`（动作名里带 `Pick` 时）。
- `<for>` 生成 **binder 字段**（不生成 `Control`）；模板里每个 `id` 生成行视图的 `Control` 字段。
- 行内动作是**独立枚举**（`{Vm}{ForId}RowAction`），`action_of` 先查主动作表，再逐行查，
  命中即映射成 VM 级 `Name(行下标)`。
- `#[view_model]` 必须写在 `#[derive(...)]` 之前：宏要重写结构体并注入脏位字段。

## 7. 脏位与 flush 语义

- 一个 VM 字段一个 bit（按 XML 中首次出现顺序编号，最多 32 个字段；超出是编译错误）。
- setter 只在值真的变化时置位（`==` 比较；浮点按 `!=`，NaN 视为变化，文档写明）。
- **例外**：`each` 字段的 setter 不比较（`Vec<T>` 未必实现 `PartialEq`），永远置位。
  代价是列表每次 `set_rows` 都会跑一次对齐；对齐本身按 key 复用，不会重建行。
- `flush` 进入即 `mem::take(dirty)`，只写置位字段，结束后不残留 → 天然可重复调用。
- `flush` 未被调用时界面不动（这是特性不是 bug：更新时机完全由调用方掌握）。
- 忘记 flush 的兜底：`CounterVmView::build` 末尾做一次全量套用；`handle_command` 的典型
  用法是同一函数内 `flush`，示例与文档都按这个形状写。

## 8. 使用模式

### 8.0 VM 模式：`#[view_model(file = "...", ui)]`（最省事）

加了 `ui` 之后，宏额外生成 `{Vm}Ui`：它持有 VM 与视图，把 `Component` 的**全部**样板
（`build` / `on_event` / `on_command` / `sync` / 每帧 `tick` 刷新）都代劳。宿主只剩三件事：

```rust
#[view_model(file = "ui/counter.xml", ui)]
#[derive(Default)]
struct CounterVm { count: i64 }

impl CounterVmCommands for CounterVm {
    fn increment(&mut self) { self.count += 1; }
}

fn main() {
    run(|runtime: &mut Runtime| {
        runtime.mount(CounterVmUi::new(CounterVm::default()));
    }, opts)?;
}
```

生成的外壳：

```rust
pub struct CounterVmUi { vm: CounterVm, view: Option<CounterVmView> }
impl CounterVmUi {
    pub fn new(vm: CounterVm) -> Self;
    pub fn vm(&self) -> &CounterVm;
    pub fn vm_mut(&mut self) -> &mut CounterVm;   // 用 set_xxx 才会记脏
    pub fn view(&self) -> Option<&CounterVmView>; // 逃生门
    pub fn view_mut(&mut self) -> Option<&mut CounterVmView>;
    pub fn refresh(&mut self, cx: &mut Ctx<'_>);  // 立即写回脏字段
}
impl Component for CounterVmUi where CounterVm: CounterVmCommands { /* 全转发 */ }
```

- `on_command` 内部就是 `dispatch` + `apply_all`，所以命令 trait 是这个模式的硬前提；
  **XML 里没有动作时不加该约束**，纯展示视图照常可用。
- `tick` 每帧 `flush` 一次：在壳外用 `vm_mut().set_xxx()` 改状态，下一帧就会出现在界面上。
- 需要同一个 VM 被多处持有 / 自定义 `Component` 行为时，不要开 `ui`，直接用 `View`
  （下面的 8.1 / 8.2 就是这种方法）。

### 8.1 命令 trait（自己写 `Component`）

XML 的动作直接生成**接口**，业务只写 impl：

```rust
#[view_model(file = "ui/counter.xml")]
#[derive(Default)]
struct CounterVm { count: i64, name: String }

impl CounterVmCommands for CounterVm {
    fn increment(&mut self) { self.count += 1; }
    fn rename(&mut self, value: &str) { self.name = value.to_owned(); }
}

impl Component for App {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        self.view = CounterVmView::build(cx, &self.vm);
        self.view.root
    }
    fn on_event(&mut self, e: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        self.view.on_event(e, cx)
    }
    fn on_command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if !self.view.dispatch(cmd, cx, &mut self.vm) {
            return false;
        }
        // 命令改了哪些字段是黑盒 → 重放一次绑定（幂等，未变化不产生失效）
        self.view.apply_all(cx, &self.vm);
        true
    }
    fn sync(&mut self, cx: &mut Ctx<'_>) { self.view.sync(cx); }
}
```

方法签名由**动作所在的控件**决定：

| 位置 | 生成的签名 |
|---|---|
| 普通 `on-click`（按钮等） | `fn name(&mut self)` |
| `on-change` 在 `Input` / `InputNumber` | `fn name(&mut self, value: &str)` |
| `on-change` 在 `Slider` | `fn name(&mut self, value: f64)` |
| 行模板 / `Tabs`/`Select`/`List`/`RadioGroup`/`Pagination` | `fn name(&mut self, index: usize)` |
| 行模板里的文本框 | `fn name(&mut self, index: usize, value: &str)` |
| `on-dismiss`（`<Dialog>`） | `fn name(&mut self)` |

命名：动作名转 `snake_case`（`PickList` → `pick_list`）；两个动作撞到同一个方法名是编译错误。

要点：
- **`dispatch` 自己不重放绑定**（它是泛型的，拿不到具体 VM 类型），所以调用方必须跟一次
  `apply_all`。少写这一步的表现是"点了没反应"而不是报错。
- 命令实现里想省掉全量重放也行：用 `set_xxx`（会置脏）改字段，然后 `flush(cx, &mut vm)`
  代替 `apply_all`。两条路都对，前者更省心、后者更省格式化开销。
- `dispatch` 只调 trait，控件自管的命令（`Collapse` 展开、`<Dialog>` 关闭）在它内部就被
  消费，不会进 trait。
- `InputNumber` 的 `on-change` 同时覆盖手输文本与 `+/−` 步进：点步进按钮时控件先按 `step`
  改值并夹到 `min/max`，绑定层再把结果归一化成 `TextChanged` 调同一个方法（`value` 是新值文本）。

### 8.2 手动模式（动作枚举）

不想写 trait、或者要按命令做很特殊的事时，用 `handle_command` 拿回枚举自己 match：

```rust
let action = match self.view.handle_command(cmd, cx) {
    CommandFlow::Action(action) => action,
    CommandFlow::Consumed => return true,
    CommandFlow::Ignored => return false,
};
match action {
    CounterVmAction::Increment => self.vm.set_count(self.vm.count + 1),
    CounterVmAction::Rename => {
        let v = cx.value(self.view.name.node()).unwrap_or_default();
        self.vm.set_name(v);
    }
    _ => {}
}
self.view.flush(cx, &mut self.vm);
true
```

### 8.3 MVP（纯 setter）

```rust
self.vm.count += 1;
self.view.set_count(cx, self.vm.count);   // 或直接
cx.set_text(self.view.count.node(), "3"); // 逃生门
```

## 9. 关键约定与坑

1. **样式属性必须合并**，不能 `set_style(default)` 覆盖控件默认样式（§5 读-改-写）。
2. 主题切换顺序：先 `Control::sync`（按新主题重建基线），再重放 XML 样式覆盖。所以
   样式覆盖必须可重放 → 每个 `Control` 保留自己的**原始样式属性对**，`sync` 时重新
   解析并合并（解析发生在构建期与换主题时，不在帧内）。
3. `Text` 控件默认 `inherit_color = true`，XML 显式写 `color` 时必须同时关掉继承。
4. `NodeData::TextInput.initial` 只是种子、不产生失效；写值必须走 `Ctx::set_value`。
5. `Length` 无百分比；`width="50%"` 不支持。
6. `Text/Icon/Image` 不参与命中（穿透到父节点），可点图标必须包 `Div`。
7. 控件 setter 是纯写入，不投递命令，因此"VM → UI"不会回声。
8. XML 依赖追踪靠生成代码里的 `include_str!`（改 XML 触发重编译）。
9. 根元素必须是容器（`Component::build` 无父节点）。
10. 宿主的 `on_command` 要接 `view.dispatch`（或 `handle_command`），别只接 `action_of`：
    `Collapse` / `Select` / 菜单这类自管命令由控件消费，不会再到达宿主。
11. `dispatch` 之后必须 `apply_all`（见 §8.1）：漏了这一步不会报错，只是界面不动。
12. 控件的自管状态（`Collapse` 展开、`Select` 下拉、`Tabs` 选中）不进 VM；VM 只存业务值。
    宿主自己维护选中态并通过 setter 写入；`Collapse` 展开态用 `is_expanded(store)` 读。

## 10. 实现状态

| 阶段 | 内容 | 状态 |
|---|---|---|
| 0 | 本文 + `WIDGET-DOM.md` §1.2 修订 | 已完成 |
| 1 | `Dom::insert_before`、`Ctx::set_tooltip` | 完成 |
| 2 | `src/markup`：XML 解析、`Control`、样式属性合并、`<if>` | 完成 |
| 3 | `weaveui-macros`：`#[view_model]`（结构体重写 + setter + action + flush + 事件转发） | 完成 |
| 4 | 测试：`tests/markup.rs`（结构/绑定/动作/脏位/主题/样式合并/真实点击）+ `style.rs` 单测 | 完成 |
| 5 | `examples/xml_counter.rs` / `examples/xml_gallery.rs` 端到端样例 + README 说明 | 完成（四个示例两两对照） |
| 6 | `for` 重复区（key 对齐复用 + 移动 + 行下标动作） | 完成（`tests/markup_list.rs`） |
| 7a | 展示 / 复合标签：`Alert` `Card` `Empty` `List` `RadioGroup` `Steps` `Pagination` `Breadcrumb` + `content_parent` / `selected_index` / `row_node` / `choose` | 完成（`tests/markup_tags.rs`） |
| 7b-1 | 命令收口（`View::handle_command` / `Control::on_command` / `CommandFlow`）+ `Collapse` 标签 | 完成（`markup_tags.rs` 的 `collapse_toggles_itself_and_reports_consumed`） |
| 7b-2 | `<Dialog>` 浮层绑定（`open` / `mask` / `dismiss` / `on-dismiss` + 弹层子视图） | 完成（`tests/markup_dialog.rs`） |
| 7c | `Menu` / `Tree` / `Message` / `Image` 标签（菜单是锚定浮层，其余需要新数据语法或像素输入） | **未支持**：这些标签不在 `build.rs` 的标签表里；需要时用 `Component` 逃生门手写 |
| 7d | 命令 trait：XML 动作 → `{Vm}Commands` 接口，`View::dispatch` 直接调实现 | 完成（`tests/markup_commands.rs`） |
| 7e | VM 外壳：`#[view_model(..., ui)]` 生成 `{Vm}Ui`，省掉全部 `Component` 样板 | 完成（`tests/markup_ui.rs`，示例已改用它） |
| 7f | 自适应尺寸：`fill="viewport"` + 容器默认 stretch + `<Scroll>` 尺寸交给 flex | 完成（`tests/markup_resize.rs`） |
| W0 | 跨平台 `window` 概念：`WindowOptions` + 工厂 / `WindowTicket` / `WindowLauncher` / `WindowSlot` / `NoLauncher`；winit 按票据开关窗 | 完成（`src/window/mod.rs`） |
| W1 | 生成的 `{Vm}App`（`WindowApp`）+ `with_launcher` + `run_app`；宏参数 `title/width/height` | 完成（`tests/window_app.rs`） |
| W2 | XML `<Window>` 实体：`open` / `vm` / 尺寸，按票据开合 | 完成（`tests/markup_windows.rs`） |
| W3 | 主窗口打开/关闭独立设置窗口 | 完成（`tests/markup_windows.rs`；示例已精简，不再单独演示子窗口） |
| R1 | `Ref<T>` 值源 + 帧末版本扫描（§4.3.1） | 完成（`tests/markup_ref.rs`：全部绑定种类、跨组件共享、弹层面板） |

## 11. 验证

```bash
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo check --no-default-features --all-targets
cargo check --examples --all-features
cargo run --example counter                          # 最小纯代码样例（需图形环境）
cargo run --example xml_counter --features markup    # 最小 XML 样例（需图形环境）
cargo run --example gallery                          # 全控件画廊（纯代码，需图形环境）
cargo run --example xml_gallery --features markup    # 全控件画廊（XML，需图形环境）
```

必须钉住的断言（`tests/markup*.rs` 覆盖）：

1. XML 物化出的是真控件：按钮高度仍是 `comp-M`，`bg` 只改背景。
2. 容器递归建子节点（嵌套 `<Row>` 的子节点不能丢）。
3. `flush` 只写脏字段：同值 setter 不置脏，`flush` 后脏位归零。
4. 样式属性叠加后控件默认高度/圆角仍在（合并而非覆盖）。
5. `<if>` 切显隐不改变子节点数量、不复建子树。
6. 动作 key 映射到正确枚举项（含 `Click` 的 `key: None` 返回 `None`）。
7. 真实指针点击走完 `Runtime → on_command → 动作 → flush → 文本变化`。
8. 主题切换后覆盖样式重放且 token 色来自新主题。
9. `<for>` 按 key 复用节点：改文本不换节点、新增追加、删除只删那一行、重排只移动。
10. 行内按钮点击拿到正确的行下标；清空列表后容器为空且旧节点被回收。
11. `Alert` 的 `text` 绑定只改文案节点，不增删节点；`Card` 的子元素落在 `body` 上。
12. `List` / `RadioGroup` 点击载荷是行下标；宿主 `choose` 之后 `selected_index` 跟着变。
13. `Steps current` / `Pagination page` 的数值绑定真的写进了控件。
14. `Collapse` 点标题自己展开（`handle_command` 返回 `Consumed`），不被当成业务动作。
15. `<Dialog>` 按 `open` 开合并整棵回收；打开期间面板绑定重放；面板内的按钮点击走动作；
    Esc 走 `dismiss` → `on-dismiss` 动作；关闭时主树里没有面板节点。
16. 命令 trait：点击 / 打字 / 拖滑块 / 点行分别把 `()` / `&str` / `f64` / `usize` 传进
    实现；控件自管的命令不进 trait；`dispatch` 之后 `apply_all` 把结果写回节点。
17. `ui` 模式：不写任何 `impl Component` 也能挂载；命令到达 trait 并写回 DOM；
    壳外 `vm_mut().set_xxx()` 在下一帧自动出现（`tick` 刷新）。
18. 自适应：`fill="viewport"` 的根等于视口尺寸；`resize` 后根与内部 `grow` 的子项都跟着变
    （窗口变矮 → 滚动容器变矮、宽度跟随新视口）。
19. `<Window>`：`open` 变 true 时发出带工厂的打开请求（标题/尺寸正确、只发一次）；
    变 false 时按票据关闭；工厂可在新 `Runtime` 上挂出子窗口 UI。
20. 子窗口被外部 X 关掉后（共享存活标志变 false）：`on-close` 命令被调用、VM 用 setter
    自己归位 `open`、视图状态变 false；父侧再点"打开"能立刻重开。

## 12. 偏差记录

- **2026-11-28**：`#[derive(ViewModel)]` 改为属性宏 `#[view_model]`。原因：Rust 的 derive
  不能给已定义的结构体注入脏位字段，而把脏位推给用户手写三个字段（`dirty`/常量/`take`）
  是明显的胶水。属性宏可以重写结构体并注入 `__weaveui_dirty`，用户侧只剩一个属性。
  绑定也不再需要 `#[bind(...)]` 标注：种类由**属性名 + 字段类型**推导（§4.3），
  XML 是绑定的唯一声明处。
- **2026-11-28**：v1 的 `<if>` 定为"显隐"而非"增删"（§4.4），避免结构 churn 与句柄失效。
- **2026-11-28**：`for` 落地（阶段 6）。三处兑现方式：
  1. 行模板在**编译期重新序列化**成 XML 字面量，逐行用 `build_in(cx, parent, xml)` 物化——
     运行时不必认识 `<for>` 的内部结构，也不必把整份文档按路径反复定位。
  2. `Dom::insert_before` 改成 `before: Option<Element>` 并**先摘后插**（追加/移动/排序共用一条
     路径），`attach` 收敛为 `insert_before(..., None)`；否则移动一个已挂载节点会让它在
     `children` 里出现两次。
  3. 行内 `value` 绑定的字段类型对宏不可见 → 用 `Control::set_value` + `ControlValue` trait
     按值类型分支；`each` 字段的 setter 不比较相等（`Vec<T>` 未必 `PartialEq`），永远置位。
- **2026-11-28**：事件属性从 `on:click` 改成 `on-click`。`on:` 是 XML 命名空间前缀，
  roxmltree（与所有合规解析器）在未声明 `xmlns:on` 时会直接报错；换连字符后 XML 文件
  不必写额外声明。
- **2026-11-28**：根元素 id 由 `view.root: Element` 承载，不生成 `Control` 字段，
  也不允许挂绑定 / 动作（宏在编译期报错）。否则 `id="root"` 会和生成字段冲突。
- **2026-11-28**：没有引入 `trybuild`。编译期错误路径靠宏内 `Error` 返回（未命中时
  只做人工验证），避免为一个开发期依赖拉长构建时间；后续要加再加。
- **2026-11-28**：`<for>` 的样式属性只在构建期应用一次（不随主题重放），因为 `<for>`
  不生成 `Control`（它生成的是 `ListBinder`）。需要跟随主题的样式请写在模板根元素上。
- **2026-11-28**：模板 `id` 与主视图 `id` 是**两个作用域**，可以重名（每行都有自己的
  `label`）；`<for>` 自身的 `id` 与主视图其他 id 仍共享一个命名空间（它是字段名）。
- **2026-11-28**（7a）：`<Card>` 的子元素挂到 `body` 而不是根节点——引入
  `Control::content_parent()`，容器递归统一用它（`<if>` / `<for>` 的包装层、其它控件都是根）。
- **2026-11-28**（7b-1）：`Collapse` 接入前先补了**命令收口**。原来只有"命令 → 动作"一条
  通道，而 `Collapse::on_command` 自己消费 `Click`（toggle），直接接入会得到一个"点了没反应"
  的标签。现在生成 `View::handle_command`：先遍历所有 `Control::on_command`（控件自管 →
  `CommandFlow::Consumed`），再查行动作，最后 `action_of`。`action_of` 保留为纯映射。
- **2026-11-28**（7b-1）：`Collapse` 的 `expanded` 不做绑定。展开态归控件（用户点击就会变），
  VM 里再存一份必然与控件打架；需要读就用 `Control::is_expanded()`。这与 `Select` 的
  下拉开合是同一类"控件自管状态"。
- **2026-11-28**（7b-2）：`<Dialog>` 的子元素进**自动生成的面板 `Div`**（`id="{id}__panel"`）
  而不是直接挂在浮层根上。理由：对话框需要一个能承载背景/圆角/内边距的盒子，而
  `<Dialog>` 自身的属性正好是它的样式；同时 `build_in` 要求单一根元素。
- **2026-11-28**（7b-2）：`<Dialog>` 的字段不进 `flush` 的普通分支，而是"打开就重放、
  关闭就回收"。面板绑定的字段仍占脏位（否则不生成 setter），但只在 `flush` 里触发放开
  的弹层整体重放——省掉一套"弹层字段 → 弹层控件"的脏位映射。
- **2026-11-28**（7b-2）：`dismiss` 与 `on-dismiss` 绑定：写了动作才默认 `all`，否则强制
  `none`。关不关由 VM 决定（`on-dismiss` 动作里改 `open`），框架只负责拦与报告。
- **2026-11-28**（7b-2）：主树物化时**跳过** `<Dialog>`（`is_deferred`），弹层只在打开时
  由生成的代码建到浮层根下；因此关闭状态下主树里没有它的节点。
- **2026-11-28**（7d）：命令从"宿主 match 枚举"改成"XML 生成 trait"。`#[view_model]` 现在
  额外生成 `{Vm}Commands`（一个动作一个方法），`View::dispatch` 泛型实现直接调它。
  保留 `handle_command` + 动作枚举作为手动模式（两者并存，测试分别覆盖）。
- **2026-11-28**（7f）：新增 `LayoutStyle::fill_viewport` + XML `fill="viewport"`。顶层根挂在
  不可见的 DOM 根下，交叉轴 stretch、主轴按内容——之前没有任何方式让根"恰好等于视口"。
  普通子项上写 `fill` 没有效果（只在布局里对 DOM 根的子节点生效）。
- **2026-11-28**（7f）：markup 的 `<Scroll>` 不再走 `Scroll::build`（那是固定 200×120 的
  控件构造），改成直接建 `Scroll` 节点 + 容器默认样式，尺寸交给 `width`/`height`/`grow`。
  否则"自适应"在滚动容器处断掉。
- **2026-11-28**（7f）：markup 的 `Div`/`Column`/`Scroll` 默认 `align-items: stretch`
  （CSS `normal` 语义），子项跟着父容器变宽；`Row` 仍默认 `center`。手写控件的
  `Column::build` 没有这个默认值，两边的差别在文档里写明。
- **2026-11-28**（W0-W3）：窗口分派选了"**工厂随 `WindowOptions` 走**"而不是
  "`kind` + 全局 AppHandler 注册表"。前者不需要预先列出所有窗口类型，也不会退化成手写枚举；
  代价是 `WindowOptions` 不再是 `PartialEq`（闭包不可比较），目前没有用到它的等值比较。
- **2026-11-28**（W0-W3）：关窗走 **ticket** 而不是 `WindowId`。opener 在投递 `Open` 时
  就分配票据并立即返回，父窗口可以立刻持有它；平台侧维护 `ticket → WindowId`，
  关闭请求早于建窗到达时先记入 `closed_tickets`，建好后立刻关。
- **2026-11-28**（W0-W3）：`WindowApp::build_ui(self, ...)` 消费自身，子窗口 VM 不需要
  `Clone`；每次 `open` 都新建一份 VM/视图（独立实例）。父子窗口的 VM 不共享状态。
- **2026-11-28**：曾短暂加入 `closed="{字段}"` 反向绑定（唯一一个 DOM→VM 方向），
  随后按"不做特例"的要求移除：关窗统一走 `on-close` 命令，由命令实现用 setter 改 VM。
  绑定层重新变成严格的单向 VM→DOM；XML 里写 `closed=` 会得到明确编译错误与迁移提示。
- **2026-11-28**（修复）：子窗口被 X 关掉后父槽仍持有旧票据，导致"再点打开无效、要先点关闭"。
  没有选"把跨窗口关闭事件回投到父 VM"（那需要 `Runtime::push_command` 与新的命令变体），
  而是在 `WindowOptions` 里放一个 `Arc<AtomicBool>`：父槽 `open` 时置 true，平台 `remove_window`
  时置 false，`WindowSlot::is_open()` 读它、`open()` 顺手回收失效票据。这样不改命令路由，
  离屏测试也能用 `NoLauncher` 模拟 X 关闭。
- **2026-11-28**（W0-W3）：`<Window>` 暂不支持内联子内容，必须 `vm="TypeName"` 指向另一个
  `#[view_model(..., ui)]`。内联内容需要给"子视图的 VM"定义归属（共享父 VM 还是另建），
  先不做，避免引入跨 Runtime 的可变共享。
- **2026-11-28**（修复）：`<Dialog>` 面板原来是一个没有任何样式的 `Div`，所以对话框
  内容直接浮在遮罩上（被当成"背景透明"的 bug）。现在面板注入一组卡片默认样式，
  用户写同名属性即可覆盖。断言见 `markup_dialog.rs::the_panel_gets_a_card_background_by_default`。
- **2026-11-28**（7e）：VM 外壳是**显式开关**（`ui`），不是默认生成。原因：外壳的
  `on_command` 必须调 `dispatch`，而 `impl Component for {Vm}Ui where {Vm}: {Vm}Commands`
  是"平凡约束"，在**结构体定义处**就会校验——默认生成会让"只想用绑定、不写命令"的应用
  直接编译失败。开 `ui` 即表示接受这个契约（必须实现命令 trait）；XML 里没有动作时不加约束。
- **2026-11-28**（7e）：外壳的 `tick` 每帧 `flush` 一次（脏位为 0 时立即返回），
  这样壳外用 `vm_mut().set_xxx()` 改状态也会在下一帧出现，不需要手动 `refresh`；
  `refresh` 只是"同帧立即生效"的快捷方式。
- **2026-11-28**（7d）：`dispatch` **不自己重放绑定**。原因：`dispatch` 写成
  `fn dispatch(&mut self, ..., vm: &mut CounterVm) where CounterVm: Commands` 会在
  结构体定义处就校验这个"平凡约束"，没实现 trait 的应用直接编译失败（display-only 视图
  也被迫写 `impl X for X {}`）。改成泛型 `M: Commands` 后约束在使用处才生效，
  代价是拿不到具体 VM 类型、无法在内部调 `apply_all`，因此约定"dispatch 之后跟一次
  `apply_all`"，并在示例、测试、§8.1 三处都按这个形状写。
- **2026-11-28**（7a）：`selected` / `current` / `page` 都归到数值绑定，由 `Control::set_number`
  按控件解释成下标（`Tabs`/`Select`/`List`/`RadioGroup` → `select`，`Steps` → `set_current`，
  `Pagination` → `set_page`）。这样"选中项"既可以是构造参数（字面量）也可以是绑定。

- **2026-11-30**：**结构节点有了主题基线**。`Control` 增加 `Baseline`
  （`Div` / `Column` / `Row` / `Center` / `Scroll` / `Divider` / `Text`），
  `sync` 顺序固定为「基线 → 控件 sync → 重放 XML → 显隐」。此前 `Inner::Node` /
  `Inner::Text` 不在 `sync` 分支里，换主题后容器背景、滚动条 token 色、分割线颜色、
  默认字体与文字色都停在旧主题。根元素不生成 `Control` 字段，它的基线由
  `Built::root_structural()` 交给生成视图保存并重放。
- **2026-11-30**：**显隐改成三态**。`Control.visible: Option<bool>`：`None` = XML 没声明，
  `sync` 时保留 XML 自己的 `display`（`<Div display="none">` 不再被主题切换改成可见）；
  `Some` = `<if test>` 的显式覆盖，优先级高于 XML `display`。
- **2026-11-30**：**根/嵌套物化路径统一**。根 `<Column>` 原来手写 `cx.create(Div)` +
  `container_defaults`，嵌套走 `Column::build`，两者 `align-items` 不一致；现在两条路径
  都走 `container_defaults`，根节点用 `Control::structural` 带上基线。
- **2026-11-30**：**与主 crate 同步：业务面句柄改为 `Element`**。`Built::root()` /
  `Built::node()` / `Control::node()` / `Control::row_node()` / `RowView::root()` /
  `ListBinder` 的容器与行参数全部从 `NodeId` 改为不透明的 `Element`；
  `#[view_model(..., ui)]` 生成的 `{Vm}Ui` 实现 `Component`（方法名 `on` / `command`），
  挂载入口从 `Runtime::mount_widget` 改为 `Runtime::mount`。