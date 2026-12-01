# 控件身份与事件派发：困境与方案评估

> 状态：**设计评估，不是已实现契约**。当前实现仍以 `docs/WIDGET-DOM.md` 为准。
> 本文记录 2026-12-01 围绕 Button hover 失效展开的架构讨论；任何方案落地前都要先
> 修改 `docs/WIDGET-DOM.md`，再改代码。
>
> **后续**：方案 C（控件作为 Widget）已细化为 [`docs/CONTROL-AS-WIDGET.md`](CONTROL-AS-WIDGET.md)，
> 包含协议、批次、成本与规格变更清单。本文保留 A–F 的评估历史；其中两项评估需修正：
> §4 C 的"待解决"应加第 6 条（命令落点迁移），§2 约束 5（虚拟列表池化）对本文问题不成立。

## 1. 现状

当前分层：

```text
Component = WidgetTree 中的实例
Button / Select / TextField / Tabs = 普通 Rust 句柄
DOM 节点 owner = 创建它的 Component 的 WidgetId
```

`Button::build` 只是宿主 `Component::build` 里的辅助函数：

- 节点挂在宿主的 DOM 子树上；
- 节点 owner 是宿主 Widget；
- Button 的 `hovered` / `pressed` / `variant` 等状态在业务组件的结构体里。

Runtime 的事件链是：

```text
DOM 命中 → 沿祖先链 → dom.owner_of(node) → WidgetTree::handle_event(owner)
```

所以 Runtime 能把事件交给宿主 Component，但不知道宿主结构体里还有一个 Button。
这就是 lieterm 里 Button hover 不生效的根因：`Button` 本身的状态机正确，但没人调用
`button.on_event(event, cx)`。

## 2. 核心困境

要同时满足：

1. **事件自动派发**：宿主不需要逐项转发叶子控件事件；
2. **结构真源唯一**：父子关系只在 DOM 里维护，WidgetTree 不存第二份 children；
3. **owner 写入边界**：跨 Widget 写 DOM 不能静默失控；
4. **主题同步顺序**：控件基线与 XML/业务覆盖值的优先级必须稳定；
5. **虚拟列表池化**：控件数量不能随数据行数增长；
6. **模态 / 浮层**：overlay 是独立根，mask 是命中屏障，不能靠普通 z-index 替代。

## 3. 已尝试但回退的方案

### 3.1 ControlSlot（已回退）

做法：WidgetTree 增加 `Element → ControlSlot` 映射；控件状态与 `on_event` 放槽位；
Runtime 沿 DOM 祖先链派发时先查槽位，再给 owner Widget。

优点：

- 不需要提升控件为 Widget；
- 节点仍归宿主，setter 没有 owner 问题；
- 虚拟列表天然兼容；
- 自动 hover 很快能跑通。

问题：

- 引入第二套“控件身份”机制，和 WidgetTree 语义重叠；
- 控件状态 split：句柄里一份快照，槽位里一份真相；
- 需要在 `flush` 里按 `dom.contains(root)` 清理槽位；
- 主题同步要额外排序：控件基线先于 XML 覆盖；
- 根本问题没解决：DOM 仍然解析不出“这个节点对应哪个 Widget”。

结论：可以作为过渡补丁，但不是目标架构。已回退。

### 3.2 把 Button 改成完整子 Widget + 严格 owner（已回退）

做法：

- `Button::build` 内部 `mount_any(ButtonWidget)`；
- Button root 的 owner 变成 ButtonWidget 的 WidgetId；
- 事件沿 DOM owner 自动派发；
- 句柄与 Widget 通过 `Rc<Cell<...>>` 共享状态。

问题：

- 宿主 / markup / 测试大量直接写 button 节点，严格 owner 校验全部失败；
- 要么给 `Ctx` 加目标 Widget 写入入口，要么放宽 owner 为“DOM 子树内可写”；
- Button 实现体量明显增大；
- 共享 `Rc<Cell>` 虽非回调，但仍是句柄与实例之间的旁路状态通道。

结论：方向对，但一上来就大改 Button 和 owner 契约，成本过高。已回退。

## 4. 候选方向

### A. 保持手动转发（当前临时状态）

- 宿主在 `on` 里逐个调用 `button.on_event(...)`；
- `sync` 同样逐项调用。

优点：零框架改动。缺点：易漏、样板多、lieterm 已证明会漏。**只适合现状维持**。

### B. ControlSlot 作为正式机制

把 3.1 收敛为稳定契约：

- WidgetTree 只存 `Element → ControlSlot`，不存结构；
- ControlSlot 是轻量控件实例，不是完整 Widget；
- Runtime 派发时先控件、后 Widget。

适合不想动 owner 契约的阶段；但要接受“控件不是 Widget”的概念分叉。

### C. 控件作为子 Widget，DOM 记录 WidgetId（目标方向）

核心判断：**WidgetTree 不需要层级，只需要 `WidgetId → Widget 实例`**。
层级只存在 DOM 里；DOM 节点 owner 指向创建它的 Widget。

```text
Button::build
  → mount_any(ButtonWidget)
  → root.owner = ButtonWidget 的 WidgetId
  → 事件沿 DOM 祖先链自动到达 ButtonWidget
```

WidgetTree 仍然不存 children；逻辑层级从 DOM 的 `parent + owner` 推导。

待解决：

1. 跨 Widget 写入：父 Widget 是否可写子 Widget 的 DOM 子树；
2. setter 语义：同步写 DOM、定向命令、还是句柄共享状态；
3. 主题同步顺序：叶子 Widget 应先同步，父 Widget / markup 覆盖后同步；
4. 公共控件迁移顺序：Button → Select → TextField → 复合控件；
5. 虚拟列表：只给池内控件建 Widget，不给数据行建 Widget。

这是最贴近“从 DOM 得到 Widget”的方案。

### D. DOM 额外记录 `widget_id` 字段

不是改 `owner`，而是给 Node 增加独立字段：

```text
node.owner       = 创建者 Widget
node.widget_id   = 该节点代表的控件 Widget
```

优点：owner 语义不变，父仍可写节点；事件按 `widget_id` 优先派发。
缺点：DOM 里出现两个 WidgetId，必须定义覆盖规则；容易变成第二套真值。
除非 C 的 owner 语义完全不可行，否则不建议。

### E. 完整声明树 + visible

一次建好所有页面 / tab / modal 子树，用 `visible` 切显隐：

- 控件句柄稳定；
- 状态不随切页销毁；
- 更像 XAML / Vue 的心智模型。

它解决的是“树的稳定性”，不解决“事件如何找到控件”。可与 B/C 组合。
modal 仍应保留 overlay root / Layer 语义，不能只靠 `display:none`。

### F. 节点级闭包回调（明确否决）

在 Node 上挂 `Rc<RefCell<dyn Fn>>` 做事件回调：

- 违反现有“业务事件走命令、不做节点闭包”的约定；
- 易重入、借用冲突、生命周期混乱；
- 与 retained + DOM 直写架构相悖。

## 5. 推荐路线

1. **短期**：保持当前手动转发，确保功能不回退。
2. **中期**：若要去掉手动转发，优先把 ControlSlot 收敛为正式轻量机制，避免大改 owner。
3. **长期**：走 C。先写清跨 Widget 写入协议，再以 Button 做最小验证；随后迁 Select / TextField。
4. 所有方案落地前先更新 `docs/WIDGET-DOM.md §4.4`，并在偏差记录留痕。

## 6. 当前仓库状态

- weaveui：已回退到 `7aa9530`，无 ControlSlot、无子 Widget Button 改造；编译通过。
- lieterm：保留原有手动 Button 事件转发；`cargo test` 36 passed。
- 本文件只做方案记录，不代表已采纳。
