# DOM 直写改造方案与计划

> 状态：**待执行**（2026-12-02）。
> 设计依据：`docs/dom.md`（DOM 原语层 + Widget 封装，目标形态）。
> 现行实现规格：`docs/WIDGET-DOM.md`、`docs/XML-MVVM.md`（改造期间以本文为准，落地后回写规格）。
> 分支：`feat/dom-direct-write`（`main` 停在 `7122fb6`，文档提交不落 main）。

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
- 测试不引用 `tell` / `StyleMsg`（`grep` 在 `tests/` 为 0），说明测试都是行为断言，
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

## 3. 分批计划

**每一批都必须独立可编译、可回滚**；按文件分片（一个控件一个文件），避免互相踩行。

### B0 分支（已完成）

- `feat/dom-direct-write` 承载文档提交；`main` 回到 `7122fb6`（尚未推送，无远端影响）。

### B1 写入权放宽（不改任何调用点）· 1 人日

范围：

- `widget/ctx.rs`：`assert_owned` / `assert_visual_write` / `assert_structure_parent` 合为
  `assert_write`（逻辑子树白名单），删除 Text 特例；
- `set_layout_external` / `set_visual_external` 合并进 `set_layout` / `set_visual`
  （调用点只有 `container.rs:177-178`、`grid.rs:170`）；
- `append` / `insert_before` / `remove` 保持现有结构校验，`remove` 对控件根的拒绝逻辑不变。

验收：

- 现有测试全绿（此时所有 setter 仍走消息，行为不变）；
- 新增 debug 断言测试：父写子控件节点合法 / 写兄弟节点 panic / 写祖先节点 panic；
- `cargo check --no-default-features --all-targets` 通过。

风险：把断言放宽后，任何原本被静默拦住的越界写入会变成 debug panic。用全量测试兜底，
逐条确认 panic 是「本来就该允许」的写入。

### B2 纯数据控件改直写 · 2.5 人日

范围（13 个，全部 `*Msg` 只有文本 / 数值 / 静态配置）：

`Text`、`Link`、`Tag`、`Badge`、`Avatar`、`Statistic`、`Divider`、`Progress`、`Empty`、
`Alert`、`Card`（`set_title`）、`Button`（`set_label` / `set_width` / `set_border` / `set_tooltip`）、
`Container`（`Column` / `Row` / `Grid` / `Center` / `Space` 的共用底座）。

做法：

- 句柄补上要写的节点字段（`label` / `value` / `title` 等），`build` 时从根节点子序列取；
- 删该控件的 `*Msg` 枚举与 `apply_msg`；
- `build` 把初值写进节点，控件实例不再存文本 / 数值；
- 控件 `sync` 从整份 `set_layout` / `set_visual` 改成 `edit_*`，只碰自己算出来的字段。

验收：`tests/widget.rs` / `tests/tdesign_widgets.rs` 对应断言不变；主题切换后配色仍更新。

风险：`Button::set_icon` 需要新增节点，句柄要保证插在文本前（顺序断言）。

### B3 复合与状态控件 · 3.5 人日

分两组，先易后难：

**B3a 选中 / 值类（句柄持行节点，纯样式函数）**

`Tabs`、`RadioGroup`、`List`、`Breadcrumb`、`Steps`、`Pagination`、`Slider`、`TextField`、
`Select`（触发器文案）、`InputNumber`（值 / 步进）。

- 选中态改为「按行句柄写样式」，句柄已有 `index_of` / 行节点缓存；
- `InputNumber` 的 `min/max/step` 是构造期配置，允许句柄持有副本（不是可变状态）；
  值从内部输入框节点读回（`cx.value(input)`），夹值后写文本；
- 步进按钮的点击仍产生 `Click` 命令给宿主，宿主调 `set_value`，控件不再自管。

**B3b 结构 / 池类（需要先决定语义落点）**

`Checkbox`、`Switch`、`Collapse`、`Select`（浮层开合）、`MenuItem` / `MenuBar`、
`Loading`、`Tree`、`VirtualList`、`Message`。

- 勾选 / 开关：改成「标记节点存在与否 + `PointerEvents`」，控件 `sync` 读节点现状；
- 折叠：展开 = 内容容器 `display` 切换，句柄直写；
- 浮层：开合仍由实例处理（`OverlayDismiss` 是命令），句柄只提供 `open()` / `close()` 直写入口；
- 行池（`VirtualList` / `Tree`）：`select(index)` 这类需要重绑窗口的 API **本轮不做直写**，
  在文档里标注为「需要实例参与，保留命令路径」；
- `Loading` 的 tick 与 `Message` 的定时器归实例不变。

验收：`tests/widget.rs` 的勾选 / 单选 / 折叠 / 下拉 / 树 / 虚拟列表用例全绿；
实例字段只剩 `hovered` / `pressed` / `focused` 与池状态。

风险：B3b 是唯一可能推翻「无消息」承诺的一批。若某控件确实需要实例参与，
允许保留**该控件内部**的私有方法，但**不恢复 `tell` 通道**、不恢复类型擦除消息。

### B4 markup 收口 · 1 人日

范围：

- `markup/control.rs:418-433`（`set_visible` 的 tell 分支）→ `edit_layout`；
- `markup/style.rs:36-47`（样式重放）→ `set_layout` / `set_visual`；
- `markup/build.rs:628-636`（主题基线）→ 同上；`build.rs:513-517` 的 tooltip 守卫随之简化；
- `Control::sync` 里解释 `StyleMsg` 的分支删除；
- 确认宏（`weaveui-macros`）不生成 `tell` / `StyleMsg`（当前 grep 为 0，改造后回归验证）。

验收：`cargo test --all-features`（含 markup）、`cargo run --example xml_counter --features markup`。

### B5 删除消息通道 · 1 人日

范围：

- `widget/ctx.rs`：删 `tell`、`EffectSink.tells`；
- `widget/tree.rs`：删 `PendingTell`、`apply_tells`、各处 `tells` 向量与 flush 参数；
- `widget/component.rs`：删 `apply_msg` 转发；
- `widget/mod.rs`：删 `StyleMsg` 导出；
- 全仓 grep 收口。

验收：§0 的 grep 归零；`cargo test --all-features` 全绿。

### B6 测试与文档 · 1 人日

新增断言（钉住不变量）：

| 断言 | 钉住的规则 |
|---|---|
| 宿主写子控件根 → 不 panic，样式生效 | 写入权 I3 |
| 写兄弟实例节点 → debug panic | 写入权 I3 |
| 控件 `sync`（换主题）后，宿主写入的 `width` / 文案仍在 | 托管字段清单 |
| `set_label` 后同帧布局读到新宽度 | 直写立即生效 |
| 删除 pass-through 的 `tell` 后行为不变 | 回归 |

文档：

- `docs/WIDGET-DOM.md` §4.2 / §4.3 / §4.4 按新写入权与「无消息」重写；
- `docs/CONTROL-AS-WIDGET.md` 标注被本文取代（保留历史）；
- `AGENTS.md` 避坑清单：删「不要再写转发」相关表述里的消息通道，补「控件 `sync` 只 `edit_*`」；
- `README.md` 能力边界同步。

## 4. 关键决策（需确认）

| 编号 | 决策 | 建议 |
|---|---|---|
| D1 | 写入权白名单 | 直接复用 `subtree_ids`（自己 + 逻辑后代），不新增第二份白名单 |
| D2 | 控件托管字段 | 每个控件在 `WIDGET-DOM.md` 列一张「`apply` 写的字段」表；宿主写这些字段会被覆盖，写其它字段安全 |
| D3 | 结构 / 池类控件 | `VirtualList::select`、`Tree` 展开等需要实例重排的 API 本轮不做直写，保留命令路径并在文档标注 |
| D4 | `Ref` 绑定 | 不在本轮；单独立项，见 `docs/dom.md` §3.4 |

## 5. 风险与护栏

| 风险 | 护栏 |
|---|---|
| R1 主题 `sync` 覆盖宿主写入 | D2 托管字段表 + B6 回归测试 |
| R2 写入权放宽后跨实例误写 | debug 断言 + 兄弟 / 祖先 panic 测试 |
| R3 控件状态拆分遗漏（勾选、选中、展开） | B3 逐控件 checklist，每控件提交一次 |
| R4 批次过大难回滚 | 每批独立提交、按文件分片；B1–B5 都能单独回滚 |
| R5 直写绕过失效上报 | 所有写入仍只经 `Ctx`，不新增旁路 |

## 6. 工作量

| 批次 | 内容 | 人日 |
|---|---|---|
| B0 | 分支与基线 | 0.2 |
| B1 | 写入权放宽 | 1 |
| B2 | 纯数据控件 13 个 | 2.5 |
| B3 | 复合 / 状态控件 19 个 | 3.5 |
| B4 | markup 收口 | 1 |
| B5 | 删除消息通道 | 1 |
| B6 | 测试与文档 | 1 |
| | **合计（含缓冲 12–13）** | **10.2** |

不含：`Ref` 响应式绑定（B7，另行评估）。

## 7. 提交规范

- 每批一个或数个提交，标题用中文 conventional commit：
  `refactor(widget): 写入权放宽到逻辑子树`、`refactor(widget): Button 改直写 DOM`；
- 只 `git add -u`（避免把构建产物带进提交）；
- 只提交不推送；推送前先跑 §0 的全部门禁。
