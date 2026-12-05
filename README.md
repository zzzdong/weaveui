# weaveui

纯 Rust、CPU 渲染优先的轻量 GUI 库，`v0.0.2` 发布准备中。

WeaveUI 从 zzzui 的 XML-MVVM 与 retained widget 分支孵化而来，提供两条用户入口：

- **Retained Component API**：业务组件实现 `Component`，通过 `Ctx` 持有并更新不透明的
  `Element` 句柄；`NodeId` / `NodeData` / `Style` 这类 DOM 词汇只在写自定义控件时才出现；
- **XML View（`markup` feature）**：业务用户写 XML 视图与 `#[view_model(..., ui)]`，
  只需实现生成的 `{Vm}Commands` 动作 trait，连 `Element` 都不用碰。

架构是**全 retained：组件直接写 DOM**（类似 Win32 / 浏览器 DOM，而不是 React 的每帧重建）。

## 文档

| 文档 | 内容 |
|---|---|
| [`docs/DESIGN.md`](docs/DESIGN.md) | 唯一设计文档：分层、`Component` / `Ctx` / `Element` 契约、事件与命令、失效与损伤、布局 / 文本 / 渲染、XML + ViewModel |
| [`RELEASE.md`](RELEASE.md) | 发布门禁与能力边界 |
| [`AGENTS.md`](AGENTS.md) | 仓库开发约定（工作原则、依赖约束、避坑清单） |

## 分层

```text
Component（业务状态 + 不透明 Element 句柄）   ← 用户唯一实现面
   ↓ Ctx：唯一写入口（自动填 owner + 校验 + 写入即上报失效）
DOM（NodeData / Style / 原语状态 / 几何的唯一真源）  ← 只有自定义控件才下沉到这里
   ↓ 只读
Runtime（事件路由、焦点、捕获、失效聚合、布局、渲染上屏）
   ↓
geom / layout / text / render / scene / platform
```

没有 `ViewTree`、没有 `Reconciler`、没有 key 派生：`Element` 就是节点句柄（内部是带代际
的 `NodeId`），组件在 `build` 里建一次结构，之后在命令 / tick 里直接改节点。
运行时只认内部契约 `Widget`，框架用 `ComponentAdapter` 把每个 `Component` 包成
`Widget`——只有一套生命周期；视觉结构归 `Dom`，逻辑实例树归 `WidgetTree`，
两者各自只有一份真源。

## 最小用法

```rust
use weaveui::dom::{Element, Length, RawCommand};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::{Component, Ctx};

struct Counter {
    count: usize,
    label: Element,
    button: Element,
}

impl Component for Counter {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.div();
        cx.edit_layout(root, |layout| {
            layout.width = Length::px(200.0);
            layout.height = Length::px(80.0);
        });
        self.label = cx.text(root, "0").root;
        self.button = cx.button(root, "+1").root;
        root
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        if let RawCommand::Click { key: Some(node), .. } = command
            && *node == self.button
        {
            self.count += 1;
            cx.set_text(self.label, self.count.to_string());
            return true;
        }
        false
    }
}

fn main() {
    let mut runtime = Runtime::new(320, 120);
    let handle = runtime.mount(Counter {
        count: 0,
        label: Default::default(),
        button: Default::default(),
    });

    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016); // 首帧：布局 + 光栅化
    assert!(runtime.run_frame(&mut host, 0.016).is_idle()); // 静止帧零开销
    assert!(runtime.component_mut::<Counter>(handle.id).is_some());
}
```

`WidgetHandle` 同时给出实例身份 `id` 和 DOM 根 `root`（`Element`）。子组件用
`cx.mount(parent, component)` 内嵌到自己的节点下；子实例由父级生命周期托管，
可用 `cx.post_to_parent(cmd)` 显式通知父级，`cx.unmount(handle)` 在批末卸载。

节点级输入事件（`UiEvent`：进入/离开、按下/抬起、移动、滚轮、焦点等）沿 DOM 视觉祖先链
路由到控件实例或 `Component::on`，`target` 是不透明的 `Element`，返回
`EventFlow::Handled` 可停止冒泡。内置控件自己写 hover/pressed/focused 样式，宿主不需要
再手动转发；DOM 不保存交互状态，绘制层也不做状态联动。

命令从 `target` 指向的实例开始，未消费时沿 `WidgetTree` 逻辑父链冒泡；
`RawCommand::target` 始终保持最初落点，父级不会被误当成来源。控件需要向宿主上报业务
动作时走 `Component::on_child_action`，不把载荷塞进 `RawCommand`。

需要自绘（终端、画布、图表）时用 `Ctx::create` / `set_data` 这组原语写面，
`Ctx` 仍然只接受 `Element`，不会把节点表暴露给业务。

## 示例

四个入口，Counter 与 Gallery 各有纯代码 / XML 两版（均需图形环境）：

| 示例 | 命令 | 内容 |
|---|---|---|
| Counter · 纯代码 | `cargo run --example counter` | 最小 `Component`：一个按钮改写文本节点 |
| Counter · XML | `cargo run --example xml_counter --features markup` | 同一界面：VM 字段 + 一个命令方法 |
| Gallery · 纯代码 | `cargo run --example gallery` | 全部公开控件与交互 |
| Gallery · XML | `cargo run --example xml_gallery --features markup` | markup 支持的全部标签、绑定与重复区 |

markup 尚未接入 `Space` / `VirtualList` / `Tree` / `MenuBar` / `MenuItem` / `Message`，
这六个只在纯代码 Gallery 中演示；XML 版的对应位置改用 `Row` / `Column` / `<if>` 等标签。

控件列表（41 个，命名对齐 TDesign）：

`Text` / `Button` / `Column` / `Row` / `Grid` / `Center` / `Space` / `Divider` / `Tag` /
`Progress` / `Checkbox` / `Switch` / `RadioGroup` / `Tabs` / `List` / `VirtualList` /
`Tree` / `TreeSelect` / `Select` / `Drawer` / `TagInput` / `MenuItem` / `MenuBar` / `Slider` /
`Scroll` / `Message` / `Loading` / `Alert` / `Avatar` / `Badge` / `Breadcrumb` / `Card` /
`Collapse` / `Empty` / `Link` / `Pagination` / `Statistic` / `Steps` / `Input` / `InputNumber` /
`Table`。

## XML 视图 + ViewModel（feature `markup`）

结构可以用 XML 描述（标签 = 现有控件），**XML 里的每个动作生成命令接口的一个方法**，
业务只写实现；VM 字段变更由生成的 setter 记脏位，`flush` 只写脏字段——仍是"直写 DOM"，
没有每帧重建。重复区（`<for>`）按 `key` 复用行，`<Dialog>` 按 `open` 开合浮层。
规格见 [`docs/DESIGN.md` §9](docs/DESIGN.md#9-xml-视图与-viewmodel)。

```xml
<Column id="root" fill="viewport" padding="16" gap="8">
  <Text id="count" text="{count}"/>
  <Button id="inc" label="+1" on-click="Increment"/>
  <for id="rows" each="{rows}" key="id">
    <Row id="row" on-click="Pick"><Text id="label" text="{name}"/></Row>
  </for>
</Column>
```

```rust
use weaveui::view_model;

#[view_model(file = "ui/counter.xml", ui)]   // 必须写在 #[derive] 之前
#[derive(Default)]
struct CounterVm { count: i64 }

// XML 里的 on-click="Increment" 生成了这个方法。
impl CounterVmCommands for CounterVm {
    fn increment(&mut self) { self.count += 1; }
}

// 一行启动：build / 事件 / 命令 / 主题 / 每帧刷新都由生成的 CounterVmUi 代劳。
run_app(CounterVmApp::new(CounterVm::default()))?;
```

XML 里 `<Window id="settings" open="{show}" vm="SettingsVm" title="设置" width="340" height="220"/>`
会打开一个**独立窗口**（自己的 `Runtime` 与 VM），父窗口改回 `open=false` 即按票据关闭。
平台层本来就支持多窗口；宏把 `WindowOpener` 注入到视图里，不需要自己写窗口分派。

字段也可以声明成 `weaveui::markup::Ref<T>`，绑定就改用帧末版本扫描：命令里
`self.count.set(self.count.get() + 1)`，不需要 `cx`，也不需要生成的 setter；同一个
`Ref` 克隆给多个 VM 即可跨组件共享。两种值源按字段类型自动选择，详见
[`docs/DESIGN.md` §9.4](docs/DESIGN.md#94-reft-值源)。

去掉 `ui` 则只生成 `View`：自己实现 `Component`，`command` 里
`view.dispatch(cmd, cx, &mut vm)` 之后跟一次 `view.apply_all(cx, &vm)`。

运行命令见上表；`xml_counter` 与 `xml_gallery` 都需要 `markup` feature。

## 设计要点

- **单一写入路径**：`Dom` 的属性写方法内部用同一张失效分类表判定 `layout` / `visual` /
  `shape`，并累积到 `Invalidations`；帧末 Runtime 取走，静止帧零开销。
- **句柄即身份**：命令带 `target: WidgetId` 与 `key: Element`；复合控件把行存成 `Vec<Element>`，
  点击直接比较句柄，不再有 `child_key` / 槽位算术。`target` 是 origin，冒泡时由路由游标
  表示当前接收者。`NodeId` 只存在于 `Dom` 内部的 slotmap 里，业务面只出现不透明的 `Element`。
  每个控件值句柄都有 `handle(cx) -> WidgetHandle`（`id` 由根节点归属反查，不另存一份）：
  给任意控件配浮层用
  `cx.open_overlay_for(button.handle(cx).id, OverlaySpec::anchored(button.root))`，
  卸载用 `cx.unmount(button.handle(cx))`。
- **控件自动派发**：全部公开控件（含 `Button` / `Input` / `Tabs` / `Select` / `MenuBar` /
  `VirtualList` / `Tree` / `Drawer` / `TagInput` / `TreeSelect` / `Table` / `Link` / `Message`，
  以及 `Card` / `Row` / `Column` / `Grid` / `Scroll` 等容器）都是 `WidgetTree` 实例，
  事件与主题同步由框架派发；宿主只维护业务状态并调用 setter。
- **原地改，不重建**：展开/收起、增删行都是 `Ctx` 的结构变更，DOM 在写入点记损伤。
- **过渡动画（enter-only）**：控件 hover 进入时 0.2s 淡入，离开瞬时恢复；
  `Button` / `Checkbox` / `Switch` / `Tabs` 都走这套规则。
  静止帧零开销——没有活跃 `Transition` 时 `run_transitions` 零 damage。
- **拖放负载**：`DragPayload` 四个变体——`Text`（业务 id 或文本）/ `Url`（URL）/
  `NodeId`（内部 WidgetId，Tree 重排）/ `File`（文件路径）；运行时只 pass-through，
  业务控件按需 `match`。
- **子控件动作通道**：`LinkAction::Clicked` / `TreeAction::Selected` / `TabsAction::Changed` 等
  统一走 `Ctx::notify_parent` + `Component::on_child_action`，不把载荷塞进 `RawCommand`。
- **底座职责单一**：`layout`（Taitank flex）、`text` / `editor`（独占 Parley）、
  `render`（场景 IR + vello_cpu 区域渲染）、`scene`（DOM → 场景）、`platform`（窗口与上屏）。
