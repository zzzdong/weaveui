# DOM 直写改造方案与计划

> 状态：**已完成**（2026-12-02）。S1–S6 全部落地：写入权放宽到逻辑子树、37 个控件改为
> 句柄直写、浮层按归属开合、`Ctx::tell` / `PendingTell` / `apply_tells` /
> `Widget::apply_msg` / `StyleMsg` 已删除，规格与 AGENTS 已回写。
> 设计依据：`docs/dom.md`（DOM 原语层 + Widget 封装，目标形态）。
> 现行实现规格：`docs/WIDGET-DOM.md`、`docs/XML-MVVM.md`（落地后回写规格）。
> 分支：`feat/dom-direct-write`（`main` 停在 `7122fb6`，文档提交不落 main）。

**执行方式**：这是以**分支为单位**的一次性重构。按 `AGENTS.md` 原则，不保留兼容层、
过渡双路径与 `deprecated` 包装；下面的 S1–S5 只是工作切分，**不要求每阶段独立编译或
独立回滚**——中间态可以编译不过、测试可以红，合入前一次性通过门禁即可。

## 0. 目标与完成判据

把「控件属性消息」整套去掉，让控件句柄直接写 DOM：

1. 删 `Ctx::tell` / `PendingTell` / `Widget::apply_msg` / `StyleMsg`；
2. 写入权从「严格 owner」放宽到「自己的逻辑子树」（与现有结构写入同一白名单）；
3. 控件实例只保留瞬时交互态（hover / pressed / focus），持久语义（禁用、勾选、选中、展开）住 DOM；
4. 控件 `sync` 只用 `edit_*` 改自己托管的字段，不重写宿主写入的数据。

完成判据（缺一不可）：

```bash
grep -rn 'cx\.tell\|apply_msg\|StyleMsg\|PendingTell' src/            # 必须为 0
cargo test --all-features                                             # 全绿
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo check --no-default-features --all-targets
cargo check --examples --all-features
```

## 1. 现状盘点

| 项 | 数量 | 位置 |
|---|---|---|
| 控件消息枚举（`*Msg`） | 30 | `src/widget/*.rs` |
| `Widget::apply_msg` 实现 | 34 | `src/widget/*.rs` + `component.rs` 转发 |
| `cx.tell(..)` 调用点 | 71 | `src/widget/*.rs`、`src/markup/*.rs` |
| `StyleMsg` 引用 | 71（含 import / downcast） | 同上 |
| 写入断言 | 3 套 | `ctx.rs`：`assert_owned` / `assert_visual_write` / `assert_structure_parent` |
| 已放宽的先例 | 1 处 | `ctx.rs:161-173`：Text 叶子允许子树内写样式 |
| 结构写入白名单 | 逻辑子树 | `tree.rs` 的 `subtree_ids(id)`；`ctx.rs:131-137` |

关键事实：

- `Ctx` 构造时就带着 `structure_owners`（= 自己 + 逻辑后代），结构写入已经在用它；
  属性写入还卡在 `assert_owned`，这就是消息通道存在的唯一理由。
- `Text` 叶子早就走 `assert_visual_write` 放行（`ctx.rs:161-170`），说明「宿主写子控件节点」
  在语义上已经成立，只是范围太小。
- 测试不引用 `tell` / `StyleMsg`（`tests/` 里 grep 为 0），说明测试都是行为断言，
  协议删除不会直接打穿测试。

## 2. 目标形态

```rust
// 属性写入：自己的逻辑子树内一律可写
fn assert_write(&self, node: Element) {
    let owner = self.dom.owner_of(node);
    debug_assert!(
        owner == Some(self.owner)
            || owner.is_some_and(|owner| self.structure_owners.contains(&owner)),
        "只能写自己逻辑子树内的节点"
    );
}

// 控件句柄：直写，不等批末
impl Button {
    pub fn set_label(&self, cx: &mut Ctx<'_>, text: &str) {
        cx.set_text(self.label, text);
    }
}

// 控件实例：只改托管字段
fn apply_style(&self, cx: &mut Ctx<'_>) {
    cx.edit_visual(self.root, |visual| {
        visual.background = if self.pressed { /* … */ } else { /* … */ };
    });
}
```

## 3. 改造阶段

**执行顺序**：先放宽写入权（可编译、可测），再逐控件迁移（每个控件一次性删掉自己的消息），
最后删掉通道本身。这样排序不是留兼容层——每个控件迁移后它的 `*Msg` 立即删除，不存在双路径；
只是让每一步都能被现有测试验证，避免整棵分支长期处于不可验证的红状态。最终状态与
「一次性重构」完全相同。

### S1 写入权放宽（不改任何调用点）· 1 人日

范围：

- `widget/ctx.rs`：`assert_owned` / `assert_visual_write` / `assert_structure_parent` 合为
  `assert_write`（逻辑子树白名单，复用 `structure_owners`），删 Text 特例；
- `set_layout_external` / `set_visual_external` 合并进 `set_layout` / `set_visual`
  （调用点只有 `container.rs:177-178`、`grid.rs:170`）；
- 保留 `tell` / `apply_msg` / `StyleMsg`，此时所有 setter 仍走消息，行为零变化。

验收：`cargo test --all-features` 全绿；新增三条 debug 断言测试（父写子合法、兄弟 panic、
祖先 panic）。

### S2 控件直写迁移 · 5 人日

32 个控件全部改成「句柄持有要写的节点 + setter 直写 + 实例只留瞬时态」。
波次只是工作顺序；每个控件切换完整（删自己的 `*Msg` + 改 `apply_msg`），提交时保持可编译。

**波次 1 纯数据（13）**：`Text`、`Link`、`Tag`、`Badge`、`Avatar`、`Statistic`、`Divider`、
`Progress`、`Empty`、`Alert`、`Card`、`Button`、`Container`（`Column` / `Row` / `Grid` /
`Center` / `Space` 的共用底座）。

**波次 2 选中 / 值（10）**：`Tabs`、`RadioGroup`、`List`、`Breadcrumb`、`Steps`、`Pagination`、
`Slider`、`TextField`、`Select`（触发器文案）、`InputNumber`（值 / 步进）。

**波次 3 结构 / 池（9）**：`Checkbox`、`Switch`、`Collapse`、`MenuItem`、`MenuBar`、`Loading`、
`Tree`、`VirtualList`、`Message`。

每个控件的固定动作：

1. 删 `*Msg` 枚举与 `apply_msg`；
2. 句柄补上要写的节点字段（`label` / `value` / `title` / 行节点…），`build` 时从根节点子序列取；
3. 初值在 `build` 里直接写进节点，实例不再缓存文本 / 数值 / 配置；
4. `sync` 从整份 `set_layout` / `set_visual` 改成 `edit_*`，只碰自己算出来的字段；
5. 步进按钮、行点击这类交互仍产生命令，宿主调句柄 setter 回写。

### S3 markup 与宏收口 · 1 人日

- `markup/control.rs:418-433`（`set_visible` 的 tell 分支）→ `edit_layout`；
- `markup/style.rs:36-47`（样式重放）→ `set_layout` / `set_visual`；
- `markup/build.rs:628-636`（主题基线）→ 同上；`build.rs:513-517` 的 tooltip 守卫随之简化；
- `Control::sync` 里解释 `StyleMsg` 的分支删除；
- `weaveui-macros` 确认不生成 `tell` / `StyleMsg`（当前为 0，改造后回归验证）。

### S4 状态语义落点 · 1.5 人日

持久语义一律离开实例字段，落到 DOM 或业务状态。逐控件对照表：

| 控件 | 语义 | 落点 |
|---|---|---|
| `Button` | disabled | `PointerEvents::None` + 禁用色（控件托管字段） |
| `Checkbox` / `Switch` | checked / on | 标记节点存在与否；`sync` 读节点现状 |
| `Collapse` | expanded | 内容容器 `display` |
| `Tabs` / `RadioGroup` / `List` | selected | 行样式，句柄按行节点写 |
| `InputNumber` | value | 输入框原语状态（`cx.value` 读回） |
| `Select` / `MenuItem` | open | 浮层句柄归实例，开合走命令（**例外**） |
| `VirtualList` / `Tree` | selected / expanded | 行池重绑需要实例参与（**例外**，保留命令路径） |
| `Loading` / `Message` | 帧与定时 | 实例自带 `tick` / `wake_in`，不涉及写入 |

例外项只允许保留控件**内部**的私有方法，不恢复 `tell` 通道、不恢复类型擦除消息。

### S5 删除消息通道 · 0.5 人日

所有控件迁完后，通道本身没有用户了：

- `widget/ctx.rs`：删 `tell`、`EffectSink.tells`；
- `widget/tree.rs`：删 `PendingTell`、`apply_tells`、各处 `tells` 向量与 flush 参数；
- `widget/component.rs`：删 `apply_msg` 转发；
- `widget/mod.rs`：删 `StyleMsg` 导出与相关 import。

验收：§0 的 `grep` 归零。

### S6 门禁、测试与文档 · 1 人日

新增断言（钉住不变量）：

| 断言 | 钉住的规则 |
|---|---|
| 宿主写子控件根 → 不 panic，样式生效 | 写入权 I3 |
| 写兄弟实例节点 → debug panic | 写入权 I3 |
| 控件 `sync`（换主题）后，宿主写入的 `width` / 文案仍在 | 托管字段清单 |
| `set_label` 后同帧布局读到新宽度 | 直写立即生效 |
| 勾选 / 折叠 / 下拉 / 树 / 虚拟列表行为与改造前一致 | 回归 |

文档回写：

- `docs/WIDGET-DOM.md` §4.2 / §4.3 / §4.4 按新写入权与「无消息」重写；
- `docs/CONTROL-AS-WIDGET.md` 标注被本文取代（保留历史）；
- `AGENTS.md` 避坑清单：删消息通道相关表述，补「控件 `sync` 只 `edit_*`」「持久语义住 DOM」；
- `README.md` 能力边界同步。

### S7 浮层控件：Dialog 与右键菜单 · 1.5 人日

设计与判据见 `docs/dom.md` §2.8。拆三小步，顺序固定（后两步依赖前一步的协议）：

| 步骤 | 内容 | 验收 |
|---|---|---|
| S7a | 浮层内按压不改主树焦点：`Dom::in_overlay` + `focus_target` 返回 `None` 时的分支 | 点下拉 / 菜单行，焦点仍在原输入框 |
| S7b | `Ctx::request_text_edit` + `PendingEdits` 队列（`WidgetTree` 持有，`Runtime` 帧首取走并转成 `RawEventKind::Edit`）；`wants_clipboard` 覆盖排队中的 Paste | 宿主调 `request_text_edit`，下一帧文本变化 / 剪贴板写入 |
| S7c | `Dialog` 控件（隐藏持有根 + `body` / `footer` 搬迁 + dismiss 通知 + 焦点归还） | 连续开合两次，内容状态不丢；关闭后焦点回到打开它的输入框 |
| S7d | `TextField` 内置右键菜单（剪切 / 复制 / 粘贴 / 全选），`NodeData::TextInput { context_menu }` 开关 | 右键→粘贴改文本；点外部关闭；右键不失焦 |
| S7e | markup `<Dialog>` 改薄壳（生成的 `XxxDialog` 持 `Dialog` 句柄，内容建在 `dialog.body`） | 与 S7c 同一套生命周期；`tests/markup_dialog.rs` 按「内容常驻」重写 |

S7a–S7e 全部落地：

- `Dialog` 在 `widget/controls/dialog.rs`，右键菜单在 `widget/controls/text_field.rs`；
- markup 的 `XxxDialog` 现在只是一个薄壳：视图 `build` 时建好 `Dialog`，`vm.open` 只切浮层，
  内容建在 `dialog.body` 里、关闭时不回收；
- 语义变化已同步到测试：`tests/markup_dialog.rs` 改为「开合切浮层、内容常驻、关闭仍跟 VM 更新」，
  原「关闭后整棵子树被删」的断言换成「面板搬回持有根」。

## 4. 关键决策（需确认）

| 编号 | 决策 | 建议 |
|---|---|---|
| D1 | 写入权白名单 | 直接复用 `subtree_ids`（自己 + 逻辑后代），不新增第二份白名单 |
| D2 | 控件托管字段 | 每个控件在 `WIDGET-DOM.md` 列一张「`apply` 写的字段」表；宿主写这些字段会被覆盖，写其它字段安全 |
| D3 | 结构 / 池类控件 | `VirtualList::select`、`Tree` 展开等需要实例重排的 API 不做直写，保留命令路径并在文档标注。浮层类控件已解决：`Ctx::open_overlay_for(owner, spec)` 让句柄代实例开层，`OverlayDismiss` 与卸载级联仍归实例；`OverlayHandle` 带 `owner`，关闭时不会把 owner 误判成「随结构删除而消失」 |
| D4 | `Ref` 绑定 | 已落地（markup 侧演进）：`markup::Ref<T>` + 帧末版本扫描，见 `docs/dom.md` §3.4 / `docs/XML-MVVM.md` §4.3.1 |

## 5. 风险与护栏

| 风险 | 护栏 |
|---|---|
| R1 主题 `sync` 覆盖宿主写入 | D2 托管字段表 + S6 回归测试 |
| R2 写入权放宽后跨实例误写 | debug 断言 + 兄弟 / 祖先 panic 测试 |
| R3 控件状态拆分遗漏（勾选、选中、展开） | S4 对照表逐控件核对 |
| R4 中间态不可编译 / 不可运行 | 以分支为单位开发，中间不发布、不合入；合入前一次性过 §0 门禁 |
| R5 直写绕过失效上报 | 所有写入仍只经 `Ctx`，不新增旁路 |

## 6. 工作量

| 阶段 | 内容 | 人日 |
|---|---|---|
| S1 | 写入权放宽 | 1 |
| S2 | 控件直写迁移 32 个 | 5 |
| S3 | markup 与宏收口 | 1 |
| S4 | 状态语义落点 | 1.5 |
| S5 | 删除消息通道 | 0.5 |
| S6 | 门禁、测试与文档 | 1 |
| S7 | 浮层控件（Dialog / 右键菜单） | 1.5 |
| | **合计（含缓冲 12–13）** | **11.5** |

`Ref` 响应式绑定（D4）已作为 markup 侧演进单独落地，不计入本轮工作量。

## 7. 提交规范

- 每个提交保持可编译：先放宽写入权，再逐个控件切换（一个控件一次性删干净自己的消息），
  最后删通道本身；允许 WIP，但优先让 `cargo test` 能跑。
- 一个控件或一组相关文件一个提交，标题用中文 conventional commit：
  `refactor(widget): 放宽节点写入到逻辑子树`、`refactor(widget): Button 改直写 DOM`。
- 只 `git add -u`（避免把构建产物带进提交）；只提交不推送。
- 合入前可整体 squash，或按用户要求保留阶段提交。
