# DOM 原语层再出发：DOM 给节点，Widget 给语义

> 状态：**设计草案**（2026-12-02）。本文回答「为什么这样分层、用户面长什么样」；
> 实现契约见 `docs/WIDGET-DOM.md`（架构规格）、`docs/CONTROL-AS-WIDGET.md`（控件实例协议）、
> `docs/XML-MVVM.md`（XML 与 ViewModel）。与实现冲突时以实现规格为准，本文负责把
> 「控件为什么不是一个函数」讲清楚。

## 0. 一句话

界面只有两层：**DOM 提供节点与写入原语**（div / text / image / scroll …），
**Widget 是节点的语义封装**（button / tabs / table …）。用户手里拿的是持有节点句柄的
**值句柄**，改控件就是直接写 DOM；控件在运行时还是实例，用来收事件、做主题同步。

---

## 1. 第一层：DOM 树

### 1.1 节点原语

DOM 只有少数几种节点，其它一切都是组合出来的：

| 原语 | 说明 |
|---|---|
| `Div` | 通用容器（对应 HTML 的 `div`），布局与绘制的基本盒子 |
| `Text` | 静态文本，不参与命中（点击穿透到父节点） |
| `TextInput` | 可编辑文本，自带光标 / 选区 / IME / 滚动 |
| `Scroll` | 滚动容器，自带偏移、惯性、滚动条 |
| `Slider` | 滑块，自带拖拽与值 |
| `Image` / `Icon` | 位图与矢量图标 |

节点结构：

```rust
pub struct Node {
    data: NodeData,          // 原语载荷
    layout_style: LayoutStyle,
    visual: VisualStyle,
    state: State,            // 原语状态：滚动偏移 / 输入文本 / 光标 / 滑块值
    layout: Layout,          // 几何：只有布局引擎写
    parent: Option<Element>,
    children: Vec<Element>,  // 顺序即绘制序
    owner: Option<WidgetId>, // 归属：谁创建、谁有权写
    tooltip: Option<Arc<str>>,
}
```

`Element` 是节点身份（不透明句柄，`Copy`），只能在 `Ctx` 里产生、原样传回。
`Node` 字段不对外，拿不到 `&mut Node`，因此「改了但没上报失效」在语法上就不可能。

### 1.2 写入原语

```rust
impl Ctx<'_> {
    fn create(&mut self, data: NodeData) -> Element;                    // 未挂载
    fn create_child(&mut self, parent: Element, data: NodeData) -> Element;
    fn append(&mut self, parent: Element, child: Element);
    fn insert_before(&mut self, parent: Element, child: Element, before: Option<Element>);
    fn remove(&mut self, node: Element);

    fn set_layout(&mut self, node: Element, layout: LayoutStyle);       // 只重排
    fn set_visual(&mut self, node: Element, visual: VisualStyle);       // 只重绘
    fn set_data(&mut self, node: Element, data: NodeData);              // 换载荷
    fn set_text(&mut self, node: Element, text: impl Into<Arc<str>>);
    fn set_value(&mut self, node: Element, value: &str);
    fn set_slider(&mut self, node: Element, value: f64);
    fn set_tooltip(&mut self, node: Element, text: Option<Arc<str>>);

    fn edit_layout(&mut self, node: Element, edit: impl FnOnce(&mut LayoutStyle));
    fn edit_visual(&mut self, node: Element, edit: impl FnOnce(&mut VisualStyle));
}
```

四条硬规则：

1. **DOM 是结构 / 样式 / 原语状态 / 几何的唯一真源**：没有声明树、没有每帧重建、没有
   diff、没有 key 体系；
2. **写入即上报失效**：`set_layout` 只产生重排、`set_visual` 只产生重绘，分类表只有
   `dom::invalidate` 一处；
3. **寻址用句柄**：点击、悬停、浮层、列表行，全部用 `Element` 比较；
4. **改已有节点只有三条路**：`set_layout` / `set_visual` / `edit_*`（读-改-写），
   整份 `Style` 只能用于新建节点。

### 1.3 事件发命令，不调用函数

```xml
<div on-click="OnClick">
  <text>click me</text>
</div>
```

`on-click` 不是回调注册，而是一次命令投递：运行时确认指针抬起后产生

```rust
RawCommand::Click { target: WidgetId, key: Some(node) }
```

`target` 是命中节点的归属实例，`key` 是被点中的节点。业务侧按 `key` 认领，写完业务状态后
由 `Ctx` 把结果写回 DOM —— 没有 `Rc<RefCell<dyn Fn>>` 这类节点级闭包（易重入、借用冲突）。

---

## 2. 第二层：Widget 是 DOM 的封装

### 2.1 三个身份，不要混

| 身份 | 类型 | 谁看得到 | 回答什么 |
|---|---|---|---|
| 节点 | `Element` | 用户面 | 这个盒子 / 这段文本在哪 |
| 实例 | `WidgetId` | 框架内部 | 谁拥有这棵子树、谁收事件、谁做主题同步 |
| 值句柄 | `Button { root, label }` | 用户面 | 我改哪个节点（直接写） |

`Node.owner` 是节点到实例的绑定；`WidgetId` 由实例表发号，不出现在业务签名里。
句柄里的 `root` 就是控件的视觉入口，不再引入第三个 id（早期草稿里的 `view() -> ElementId`
就是这个 `root`）。

### 2.2 Widget 契约

```rust
pub trait Widget: Any + 'static {
    /// 只调用一次：建自己的 DOM 子树，返回根节点。
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element;

    /// 节点级输入事件：沿视觉祖先链自动投递，返回是否停止冒泡。
    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow { EventFlow::Pass }

    /// 幂等重写：换主题 / 改缩放时重算自己托管的样式（不重写宿主写入的数据）。
    fn sync(&mut self, cx: &mut Ctx<'_>) {}

    /// 语义命令：返回是否消费（消费 = 停止冒泡）。
    fn on_command(&mut self, cmd: &RawCommand, cx: &mut Ctx<'_>) -> bool { false }

    fn tick(&mut self, dt: f64, cx: &mut Ctx<'_>) {}
}
```

**Widget 不是视觉原语**：没有 `measure` / `arrange` / `paint` / `hit_test`。
布局、绘制顺序、命中、裁剪仍归 DOM；Widget 只负责「身份 + 生命周期 + 行为 + 主题基线」。
需要新的视觉能力时扩展 `NodeData` / 原语行为，不要往 Widget 上加绘制接口。

### 2.3 Button：句柄直接写 DOM

```rust
// 用户面：持有它要写的节点；没有状态机，也没有消息枚举
pub struct Button {
    pub root: Element,
    label: Element,
}

// 实例表：只放瞬时交互态
pub(crate) struct ButtonWidget {
    root: Element,
    hovered: bool,
    pressed: bool,
}
```

```rust
impl Button {
    pub fn build(cx: &mut Ctx<'_>, parent: Element, text: &str) -> Self {
        let handle = cx.mount_control(parent, ButtonWidget::new());
        // 内部零件从根节点子序列取（`Card` 同法）
        let label = cx.node(handle.root).expect("根节点存在").child_nodes()[0];
        cx.set_text(label, text); // 文案由宿主写，控件不缓存
        Self { root: handle.root, label }
    }

    /// 改文案：一次 `set_text`，立即生效。
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.set_text(self.label, text);
    }

    /// 改宽度：只动自己关心的布局字段。
    pub fn set_width(&self, cx: &mut Ctx<'_>, width: f64) {
        cx.edit_layout(self.root, |layout| layout.width = Length::px(width));
    }
}

impl Widget for ButtonWidget {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.create_child(root, NodeData::Text { .. }); // 文案等宿主来写
        self.root = root;
        self.apply_style(cx);
        root
    }

    fn on_event(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        match event.kind { .. } // 只改 hovered / pressed
        self.apply_style(cx);
        EventFlow::Pass // 视觉态不阻止宿主观察同一事件
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        self.apply_style(cx);
    }
}
```

`apply_style` 只用 `edit_layout` / `edit_visual` 改**自己托管的字段**（背景、边框、文字色、高度），
所以宿主写进来的宽度、文案、tooltip 不会被 hover 或换主题擦掉。

需要跨事件存活的语义也一样住 DOM，不住实例：禁用写成 `PointerEvents::None`（不可命中，
自然收不到事件），勾选写成一个可见的标记节点，展开写成内容容器的显隐。控件在 `sync` 里
按节点现状重算样式，任何时候读回来的都是真值。

宿主调用形状：

```rust
let btn = Button::build(cx, page, "提交");   // 建
btn.set_label(cx, "已提交");                 // 改：直接写节点
btn.set_width(cx, 120.0);                    // 改：只重排
// 不写 btn.on_event(...)、不写 btn.sync(...)：框架自动派发
```

### 2.4 容器控件：不存 children，也不转发事件

容器（`Column` / `Row` / `Grid` / `Scroll` / `Card`）只做两件事：建自己的布局盒子、
提供插入点。**不保存子控件列表**——子控件的视觉位置在 DOM，逻辑父子在实例表：

```rust
// 视觉父：Column 的根节点；逻辑父：挂载它的实例
let col = Column::build(cx, page, 8.0);
let btn = Button::build(cx, col.root, "OK");   // 视觉上是 Column 的孩子
```

两条边各归各的：

| 关系 | 真源 | 谁维护 |
|---|---|---|
| 视觉父子 / 顺序 | `Node.parent / children` | `Ctx::append / insert_before / remove` |
| 逻辑父子 | 实例表的 `children` | `Ctx::mount` / `Ctx::unmount`，批末入表 |

事件**不靠容器转发**：命中 `Button` 的节点后沿视觉祖先链自动到达 `ButtonWidget`，再继续到
宿主。容器只在语义上拦截时才返回 `Handled`（`Scroll` 吃滚轮、模态吞点击）；只做视觉处理的
一律 `Pass`，否则宿主失去观察机会。

插入点（`Card::body`、`Collapse::content`）暴露成 `Element`，宿主往里建节点；控件卸载时
按逻辑树递归，宿主注入的节点随视觉子树一起消失，但不会连带卸载宿主实例。

### 2.5 写入权：自己 + 直接子实例的根子树

控件节点归控件实例（事件 / 主题 / 定时器按归属自动到达），但宿主必须能改它——否则每个
setter 都要退化成消息。因此写入权分两档：

| 目标节点 | 允许？ |
|---|---|
| `owner(node) == me` | 允许 |
| `owner(node)` 是 `me` 的**逻辑子树内的实例**（自己或逻辑后代） | 允许（父写子根，含其子树） |
| `owner(node)` 是 `me` 的祖先 / 兄弟 | 禁止（debug panic） |
| 删除控件根 | 禁止，必须走 `Ctx::unmount` |

配套两条纪律：

1. **控件不缓存可被宿主写的数据**（文案、值、tooltip、宽度…）。DOM 是这些值的唯一真源，
   实例需要时读回；否则宿主的写入会在下一次 `sync` 被实例的旧字段覆盖。
2. **控件写自己托管的样式一律 `edit_*`**，只碰它算出来的字段，宿主写的其它字段因此能存活。
   反过来，宿主直接写控件托管的字段（例如 `background`）会在 hover / 换主题时被重算覆盖 ——
   与 CSS 里 `:hover` 优先于自定义规则同理，要定制外观请用控件 setter。

### 2.6 既然能直写，为什么还需要实例

只有 DOM + 构造函数也能拼出界面，但有两件事没法解决：

| 做法 | 结果 |
|---|---|
| 宿主 `on` 里逐项调 `btn.on_event(..)` | 漏一个就 hover 失效（lieterm 的真实故障） |
| 宿主 `sync` 里逐项调 `btn.sync(..)` | 漏一个就换主题停在旧配色 |
| `Element → 控件状态` 的槽位表 | 第二套控件身份，与实例表语义重叠，已回退 |
| 控件自己占一个 owner | **采用**：事件 / 主题 / 定时器都按归属自动到达 |

实例只承担三件事：**收事件、算主题样式、被卸载时级联清理**。它不持有业务状态与持久配置，
所以「读旧字段覆盖新值」这类问题不会发生。

### 2.7 浮层：开层即声明归属

浮层的归属（`root` 的 `owner`）决定三件事，缺一不可：

1. **关闭命令的落点**：`OverlayDismiss { key }` 投给浮层根的归属实例；
2. **卸载级联**：归属实例被卸载 / 删除时，它的浮层一并关闭；
3. **内容写入权**：往浮层根里写节点，按「自己的逻辑子树」校验。

因此浮层不是「谁调 API 就归谁」，而是**开层时显式指定归属**：

```rust
impl Ctx<'_> {
    /// 归自己（宿主 / 组件自管浮层）。
    pub fn open_overlay(&mut self, spec: OverlaySpec) -> OverlayHandle;

    /// 代逻辑子树内的实例开层：dismiss 仍回投给该实例。
    pub fn open_overlay_for(&mut self, owner: WidgetId, spec: OverlaySpec) -> OverlayHandle;
}

pub struct OverlayHandle { pub key: Element, pub root: Element, pub owner: WidgetId }
```

`open_overlay(spec)` 就是 `open_overlay_for(自己, spec)`。有了它，`Select` 的下拉、`MenuItem`
的菜单可以由**句柄**直接开合，而 `OverlayDismiss` 仍然落在控件实例上——不需要把浮层句柄
搬进实例，也不需要「代开」这种隐式规则。

两条配套一致性：

- **关层不等于删实例**：`close_overlay` 只清理浮层内容里挂载的子实例，浮层根自己的 owner
  不算「随结构删除而消失」（否则代开后再关，会把控件实例一起判死）。
- **浮层内容可以混挂**：控件把选项行移进浮层、宿主往浮层里放节点都走 `append`，父节点在
  各自逻辑子树内即可。

四类浮层的归属对照：

| 场景 | 谁开 | `owner` | 关闭由谁处理 |
|---|---|---|---|
| 下拉（`Select`） | 控件句柄或实例 | 控件实例 | 实例 `on_command(OverlayDismiss)`；句柄也可直接 `close` |
| 悬停气泡（tooltip） | `Runtime` | 无（不属于任何实例） | `Runtime` 自己；非交互，不产生 dismiss |
| 右键菜单（控件自管，如 `List`） | 控件实例 | 控件实例 | 实例；宿主收到 `Click` 后调句柄 `close` |
| 右键菜单（全局） | 宿主 | 宿主 | 宿主 `on_command`，`RawCommand::ContextClick` 自带坐标 |
| 导航菜单（`MenuBar` / `MenuItem`） | 子项实例 | `MenuItem` 实例 | 子项自己；`MenuBar` 通过 `notify_parent` 做互斥 |

一句话：**浮层是「有主的独立根」**，归属跟着实例走，句柄只是代它开合的手。

### 2.8 浮层控件：Dialog 与右键菜单

浮层本身只是机制（独立根 + 栈序 + 遮罩），**要不要做成控件取决于三件事是否都需要跨开合存活**：
内容状态、主题同步、焦点归还。三条都占，就该是控件。

#### Dialog：壳归控件，内容归宿主

```rust
pub struct Dialog {
    pub root: Element,    // 主树里的隐藏持有根（display: none）
    pub body: Element,    // 内容槽：宿主往里建，开合之间不重建
    pub footer: Element,  // 按钮槽
}

Dialog::build(cx, parent, title) -> Self;
dialog.open(cx);
dialog.close(cx);
dialog.is_open(cx);
dialog.set_title(cx, "…");
```

开合是**节点搬迁**，不是重建：

```text
close 态：root(hidden) ├─ body ├─ footer
open  态：overlay.root ├─ panel ├─ header(title) ├─ body ├─ footer
```

搬迁的是同一批节点，逻辑父子不变，宿主内容里的控件实例与状态全部保活。这跟 `Select` 把选项
行搬进浮层、`MenuItem` 把菜单行搬进浮层是同一种手法。

三条配套：

- **归属**：`open_overlay_for(self.id, spec.centered().mask(MaskActive).dismiss(policy))`，
  `OverlayDismiss` 回投 Dialog 实例 → 转成 `DialogAction::Dismissed` 通知宿主，由宿主决定
  是否真的关（确认框可以否决）。
- **焦点**：打开前记下当前焦点，关闭后归还。`Runtime` 里一个 `modal_focus: Option<Element>`
  就够，条件挂在 `mask_changed` 上——遮罩出现即失焦、遮罩消失即归还。
- **主题**：面板 chrome 是 Dialog 自己建的，`sync` 时重算；宿主内容各控件 `sync` 各管一段。

为什么不是「宿主直接 `open_overlay` + 自己建面板」：内容每次打开都会重建（`Option<Dialog>`
一 `take` 状态全丢）、浮层根不在任何实例的子树里所以没有 `sync` 轮到它、焦点也没人归还。
这三条正是 markup 版 `<Dialog>` 现在的三个缺陷。markup 侧改成薄壳——生成的 `XxxDialog`
只持一个 `Dialog` 句柄，`vm.open` 变化时调 `open/close`，内容仍 `build_in(cx, dialog.body, ..)`。

不做：开合动画、滚动锁定（遮罩已拦命中）、多窗口。多层叠加已由 `overlays` 栈 +
`top_modal_root()` 支持，焦点只在最上层循环。

#### 右键菜单：编辑动作是「事件」，不是属性写入

编辑能力在 DOM 原语层已经完整：`EditAction::{Cut, Copy, Paste, SelectAll, Undo, Redo}` 由
`RawEventKind::Edit(action)` 投递，快捷键与鼠标入口走**同一套实现**；剪贴板经
`Host::clipboard` → `Effect::Clipboard` → `Env::clipboard`。

控件要做的只有两件事：开一个定位菜单、把点击翻译成编辑动作。后者不能直接调原语——编辑
需要 `Env`（剪贴板、插入符几何），那些只在事件派发期才有。所以加一条**事件队列**：

```rust
impl Ctx<'_> {
    /// 请求对某个输入框执行程序化编辑；帧首由 Runtime 转成 `RawEventKind::Edit`。
    pub fn request_text_edit(&mut self, node: Element, action: EditAction);
}
```

它和「属性消息」不是一类东西：编辑是**一次动作**（可能改文本、可能写剪贴板），有语义先后，
必须回到有 `Env` 的派发期；属性写入是幂等状态。所以入口叫 `EditAction` 而不是 setter。

两条规则保证点击能落地：

- **浮层内的按压不改主树焦点**：否则点「粘贴」会先把输入框失焦，动作无处可投。实现上是
  `focus_target` 返回 `None` 且命中在浮层里时保持当前焦点。
- **菜单行点击 → `request_text_edit(输入框, op)` → 关闭菜单**；菜单非模态、不含可聚焦节点，
  输入框在整个过程中保持焦点与光标。

`TextField` 默认自带 4 项（剪切 / 复制 / 粘贴 / 全选），`set_context_menu(false)` 关闭；
开关写在 `NodeData::TextInput { context_menu }` 上，与其它持久语义一样住 DOM，句柄保持 `Copy`。

不做：无选区 / 空剪贴板时的灰显（对应动作本来就是 no-op），右键选中词（需要另加命中→偏移）。

---

## 3. 用户面：XML + derive

### 3.1 XML 只在 build 期物化一次

```xml
<column padding="20" gap="12">
  <text text="计数器"/>
  <row gap="8" align="center">
    <button id="btn" on-click="BtnClicked" text="点我"/>
    <text id="count" text="{count}"/>
  </row>
</column>
```

XML 在 `build` 期被翻译成第 1、2 层的调用，之后**永不重解析**；字段变化由生成的 setter
打脏位，`flush` 只写脏字段。没有每帧重建、没有全树 diff、没有依赖追踪图。

标签词表与控件一一对应（当前实现用 TDesign 风格大写标签：`Column` / `Button` / `Text`；
本文示例用 HTML 小写，只是书写风格差异，落地时以现有词表为准）。

### 3.2 derive 生成 View 与命令 trait

```rust
// 宏按 XML 生成：每个 id 一个具名句柄
struct IndexView {
    btn: Button,      // <button id="btn">
    count: Text,      // <text id="count">
}

// 业务状态 + 命令：宏读取 XML，生成 {Vm}Commands trait 与 {Vm}Ui 外壳
#[view_model(file = "index.ui", ui)]
struct MyVm {
    count: i64,
}

impl MyVmCommands for MyVm {
    fn btn_clicked(&mut self) {   // 由 on-click="BtnClicked" 生成
        self.count += 1;          // 改业务状态（打脏位），flush 时写回节点
    }
}
```

- `id` → View 上的具名句柄（`Element` 或控件值句柄）；
- `on-click` / `on-change` → 命令 trait 的一个方法，参数由控件决定（文本框给 `&str`、
  滑块给 `f64`、列表行给下标）；
- `{field}` → 一条绑定：现状是「VM 字段 + 生成 setter + 脏位」，可选方案见 §3.4；
- 逃生门：任何绑定节点都能拿到 `Element`，随时绕过绑定层直写 DOM。

细节（标签词表、绑定语法、多窗口）见 `docs/XML-MVVM.md` §4。

### 3.3 一次点击的完整链路

```text
PointerUp（命中 button 的根节点）
  → 原语确认「同一节点按下 + 抬起」→ RawCommand::Click { target: ButtonWidget, key: root }
  → ButtonWidget::on_command 不消费（按钮自己不处理点击语义）
  → 命令沿逻辑树冒泡到宿主 / 生成的 View
  → 命令 trait 的 btn_clicked_command 改 VM
  → flush 写回 <text> 节点
  → 布局（若尺寸变化）→ 绘制
```

控件自管语义时才消费命令：`Collapse` 吃标题点击、`Select` / `MenuItem` 吃触发器点击；
`EventFlow::Handled` 与 `on_command -> true` 的统一含义都是「到此为止」。

### 3.4 响应式绑定：`Ref` + 帧末扫描（已落地）

`{count}` 可以不是「字段 + 生成 setter」，而是展开成一条绑定：只要 VM 字段声明为
`weaveui::markup::Ref<T>`，宏就为它生成版本扫描而不是 setter 与脏位。值源是单线程内的可观察值：

```rust
/// 单线程 UI 内的可观察值：Rc 共享 + 版本号，不跨线程。
pub struct Ref<T> {
    value: Rc<RefCell<T>>,
    version: Rc<Cell<u64>>,
}

impl<T: Clone> Ref<T> {
    pub fn get(&self) -> T {
        self.value.borrow().clone()
    }

    pub fn set(&self, value: T) {
        *self.value.borrow_mut() = value;
        self.version.set(self.version.get() + 1);
    }
}
```

绑定表由 derive 生成：每个 Ref 字段一个 `Cell<u64>` 的 `seen`，字段对应的每条绑定
（含 `<if>` / `<for>` / `<Dialog>` / `<Window>` 的打开态）记下写回动作。扫描时版本号
变了才重放该字段的全部写入：

```rust
// 生成代码形态（按字段分组展开，不额外堆分配闭包）
let version = vm.count.version().get();
if version != self.__weaveui_ref_seen_count.get() {
    self.__weaveui_ref_seen_count.set(version);
    self.count.set_text(cx, &vm.count.get().to_string());
}
```

`Ref` 字段**不生成 setter、不占 `u32` 脏位**；普通字段仍是 setter + 脏位。两种值源
由字段类型决定，同一 VM 可以混用。VM 外部拿到同一份 `Ref` 克隆即可跨组件共享。

刷新时机固定在**命令与 tick 之后、布局之前**，所以同一帧里读到的文本宽度就是新值：

```text
事件 → 命令（改 Ref）→ 绑定扫描（版本变了才写 DOM）→ 布局 → 渲染
```

为什么是扫描而不是推送：`Ref::set` 发生在命令里，此刻只有 `&mut VM`，没有 `&mut Dom`；
让 `Ref` 持有写 DOM 的闭包，会把「谁能在什么时候写 DOM」打散，还会引入重入。扫描把写入
收回到有 `Ctx` 的那一步，`Ref` 只负责记版本。

与字段脏位方案对比：

| 维度 | 字段脏位（现状） | `Ref` + 扫描（本文） |
|---|---|---|
| 单次改动 | O(1) 写一个 bit | O(1) 版号 +1，帧末 O(绑定数) 整数比较 |
| 宏生成 | 每个字段一个 setter + 刷新分支 | 每条绑定一个 `apply`，字段无 setter |
| 跨组件共享 | 需要显式传值 | 克隆同一个 `Ref` 即可 |
| 额外开销 | 无 | 每个 `Ref` 一次堆分配 |

绑定归 VM 还是 View：推荐 **`Ref` 放在 VM 里**（业务状态本来就归 VM），View 只持绑定表与
控件句柄；如果希望 `view().count` 也能读写，View 里放同一份 `Rc` 的克隆即可，没有状态复制。
命令里 `self.count.set(self.count.get() + 1)` 不需要 `cx`。

结构绑定也按版本变化触发，但走各自的写入路径：`<if test>` 只切 `display`（子树保留），
`<for each>` 由 `ListBinder` 按 key 做行复用；两者都不重建整棵树，也不进通用的
`Control::set_*` 绑定表。

**纯代码模式不使用 `Ref`**：不写 XML 时直接 `btn.set_label(cx, "已提交")`。`Ref` 只服务
绑定层，控件与运行时都不知道它的存在。

---

## 4. 不变量速查

| 编号 | 不变量 |
|---|---|
| I1 | 视觉结构（父子、顺序）唯一真源是 DOM；逻辑父子唯一真源是实例表，不另存 parent |
| I2 | `Node.owner` 是节点到实例的绑定，不是第三棵树 |
| I3 | 写入权 = 自己的逻辑子树（自己 + 全部逻辑后代）；子写父、兄弟互写禁止 |
| I4 | 结构写入的父节点必须在调用方逻辑子树内；删除控件根必须走 `unmount` |
| I5 | 事件沿视觉 owner 链自动派发；`Pass` 继续，`Handled` 停止 |
| I6 | 命令的 `target` 永远是 origin，接收者由路由游标表示；未消费沿逻辑树冒泡 |
| I7 | 主题同步按逻辑后序（子先父）：控件先 `sync`，XML 样式最后重放，保证覆盖顺序稳定 |
| I8 | Widget 不承担 measure / arrange / paint / hit；扩展视觉能力只加 `NodeData` |
| I9 | 浮层内的按压不改主树焦点，除非命中的节点本身就是输入框 |
| I10 | 程序化编辑只有一个入口 `Ctx::request_text_edit`，帧首回到派发期执行，与快捷键同实现 |

---

## 5. 与当前实现的差异（待落地项）

| 项 | 本文愿景 | 当前实现 | 处理 |
|---|---|---|---|
| 标签风格 | HTML 小写 `<button>` | TDesign 大写 `<Button>` | 保留现状，词表大小写只是写法 |
| 事件订阅 | `cx.emit_event(root, Event::Hover)` 声明兴趣 | 运行时对 owner 派发全部节点事件 | 可作为性能优化后加，不是正确性前提 |
| 控件身份 | `WidgetId` 内部 + `root: Element` | 同左 | 已一致 |
| 属性写入 | 句柄直写 DOM（`set_text` / `edit_*`） | `tell` + `apply_msg` + `StyleMsg` 消息通道 | **确认删除**：markup 写控件根样式也改 `edit_*` |
| 控件状态 | 实例只持瞬时交互态（hover / pressed） | 实例缓存 `disabled` / `variant` / `checked` 等 | **需改造**：持久语义归还 DOM 或业务状态 |
| XML 绑定 | `Ref` + 帧末扫描（§3.4） | 两种值源并存：普通字段脏位 / `Ref<T>` 版本扫描 | 已实现，按字段类型自动选择 |
| 容器 | 不存 children | 同左（行是节点、逻辑子归实例表） | 已一致 |

结论：第 1、2 层的用户面形态基本落地；与本文的差距集中在**写入通道**——去掉消息、
让句柄直写 DOM，并把持久语义从实例字段搬回 DOM。这样「改控件」= 一次 `Ctx` 写入，
不需要每个控件再定义一套 `Msg` 枚举。
