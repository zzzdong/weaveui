# AGENTS.md

本文件是**开发约定与操作速查**。架构细节统一见 [`docs/DESIGN.md`](docs/DESIGN.md)，
不要在本文件重复维护设计正文。

---

## 工作原则（最高优先级）

1. **早期阶段，允许破坏性变更。** 不为旧 API / 旧调用点 / 旧测试保留兼容层、
   `deprecated` 包装、双路径分支或默认哨兵值；一次改干净，并同步调用点、测试与文档。
2. **要干净的架构，不是“能跑就行”。** 分层边界、依赖方向、单一真源、显式数据流
   优先于局部便利；宁可搬模块、改接口，也不在上层加胶水绕开下层约束。
3. **先改结构，不打补丁。** 出现以下信号先停下来改结构：
   - 事后回填 / 覆盖调用方字段、哨兵值 + 框架强制改写；
   - 用数组下标、魔法 key 区间、字符串标签跨层传递身份；
   - 下游靠“比较前后快照”反推上游本该直接报告的变化；
   - 先产生错误中间态再事后修正（例如先布局到原点再平移子树）；
   - 交互策略、失效判定、坐标换算散落在主循环里；
   - 为规避借用限制克隆整份状态、加 `Option` 兜底、`unwrap_or` 静默退化。
4. **失效由改变状态的一方直接报告。** 谁写状态谁产出 `damage` / `layout_dirty` /
   结构变化等影响，不要求下游重新推导。
5. **测试是护栏不是枷锁。** 架构变化允许改写 / 删除 / 迁移测试，但每条被删断言都要在
   新架构里有等价或更强的替代。
6. **文档纪律。** 唯一权威规格是 `docs/DESIGN.md`；实现与规格冲突时**先改文档再改代码**。
   文档、注释、提交信息一律中文。旧架构计划、审查与设计提案不再保留。
7. **验证纪律。** 每次改动后至少跑：
   `cargo test --all-features`、`cargo clippy --all-targets --all-features -- -D warnings`、
   `cargo fmt --check`；涉及 feature 边界补 `cargo check --no-default-features --all-targets`
   与 `cargo check --examples --all-features`。

---

## 事实来源

1. [`docs/DESIGN.md`](docs/DESIGN.md) —— 唯一设计文档（架构、契约、机制、XML/VM、限制）。
2. [`README.md`](README.md) —— 当前能力边界与最小用法。
3. [`RELEASE.md`](RELEASE.md) —— 发布门禁与发布顺序。

`docs/` 下不再保留旧计划 / 审查 / 提案；不要引用已删除的文件。

---

## 仓库速览

Workspace：主 crate `weaveui`（`src/` + `tests/`）与 proc-macro crate `weaveui-macros`；
stable 工具链，MSRV 1.92，不 pin toolchain。

```text
Component（业务状态 + 不透明 Element 句柄 + 主题 token）   ← 用户唯一实现面
   ↓ Ctx（唯一写入口：owner 校验 + 失效上报）
dom（Node / 写 API / 原语行为 / 命中）
   ↓ 只读
layout / scene / hit / runtime（焦点、捕获、损伤、上屏）
   ↓
geom / text / render / platform
```

- **全 retained、DOM 直写**：`Dom` 是结构 / 样式 / 状态 / 几何唯一真源；
  没有声明树、reconcile、key 或每帧 diff。
- 用户实现 `Component`（`build` 一次 / `on` / `sync` / `command` / `tick` /
  `on_child_action` / 拖放谓词）；运行时内部契约 `Widget` 不导出。
- 视觉结构归 `Dom`，逻辑实例树归 `WidgetTree`；`NodeId` 只在 `Dom` 内部，
  业务面统一用不透明 `Element`。
- 控件都是「值句柄 + 隐藏实例 + 直写 DOM」；持久语义（disabled / checked /
  expanded / selected）住 DOM，实例只保留 hover / pressed / focus。
- 控件（命名对齐 TDesign，42 个）：`Text` / `Button` / `Column` / `Row` / `Grid` /
  `Center` / `Space` / `Divider` / `Tag` / `Progress` / `Checkbox` / `Switch` /
  `RadioGroup` / `Tabs` / `List` / `VirtualList` / `Tree` / `TreeSelect` / `Select` /
  `Dialog` / `Drawer` / `TagInput` / `MenuItem` / `MenuBar` / `Slider` / `Scroll` /
  `Message` / `Loading` / `Alert` / `Avatar` / `Badge` / `Breadcrumb` / `Card` /
  `Collapse` / `Empty` / `Link` / `Pagination` / `Statistic` / `Steps` / `Input` /
  `InputNumber` / `Table`；另有 `MessageHost` 统一管理多条消息、`CustomWidget`
  承接 markup 自定义标签。
- 模块：`geom`、`id`、`dom`、`layout`、`text`、`editor`、`render`、`scene`、
  `runtime`、`widget`、`markup`（feature）、`window`、`platform`。
- `widget/` 根是框架（`component` / `ctx` / `shortcuts` / `tree` / `ui` / `router` /
  `theme` / `arena` / `mailbox`）；`widget/controls/` 是具体控件，一个控件一个文件，
  `controls/mod.rs` 统一重导出。
- 示例：`counter` / `xml_counter`（最小）、`gallery` / `xml_gallery`（全控件）。
- 测试：`tests/widget_core.rs`、`widget_events.rs`、`widget_layout.rs`、
  `widget_lifecycle.rs`、`widget_permissions.rs`、`widget_overlays.rs` 共享
  `tests/common/mod.rs`；另有 `markup_*`、`tdesign_widgets`、`virtual_list`、
  `architecture` 等。

---

## 常用命令

```bash
cargo test --all-features                        # 全部测试
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo check --no-default-features --all-targets  # 无窗口 / 无宏
cargo check --examples --all-features
cargo run --example counter
cargo run --example xml_counter --features markup
cargo run --example gallery
cargo run --example xml_gallery --features markup
```

---

## 依赖方向（硬约束，`tests/architecture.rs` 守卫）

- `geom`：零跨模块依赖；逻辑坐标（kurbo `f64`）唯一边界。
- `id.rs`：叶子模块（`NodeId` / `WidgetId`），不引用其它 crate 模块。
- `text`：只依赖 `geom`，独占 parley；不得依赖 `dom` / `layout` / `render` / `scene`。
- `editor`：编辑底座，复用 parley 是明确豁免。
- `layout`：只依赖 `dom` 与 `geom`；测量经 `MeasureProvider` 注入，不得依赖 `text`。
- `render`：纯 IR + 后端；只依赖 `geom` 与 `text` IR，不得依赖 `dom` / `layout` /
  `runtime` / `widget` / `scene`。
- `dom`：结构真源；不得依赖 `layout` / `scene` / `runtime` / `widget` / `platform`。
- `widget`：不得依赖 `runtime` / `platform` / `scene`。
- `runtime`：组合根；不得依赖 `platform`。
- `scene`：读 DOM 构建 Scene 并区域光栅化。
- `platform`：只做窗口事件翻译与上屏。

新增反向依赖必须先改 `tests/architecture.rs` 白名单与 `docs/DESIGN.md`，再改代码。

---

## 开发契约（必须遵守）

- **唯一写入口**：业务经 `Ctx`；写入权 = 自己的逻辑子树（自己 + 全部逻辑后代）。
  子写父、兄弟互写 panic；删自己的根被断言拒绝，卸载走 `Ctx::unmount`。
- **四条数据流**：事件、命令、消息（跨线程入口）、tick；没有旁路。帧顺序固定为
  `事件 → 消息 → 命令 → tick → 布局 → 布局后回调 → 渲染`。
- **失效与损伤**：写入点经 `dom::invalidate` 分类；`Invalidations` / `Effect` 汇入同一
  `Damage` / `layout_dirty`。损伤是单个物理像素并集矩形，逻辑矩形先 `to_physical`。
- **结构删除闭环**：`Removed { nodes, owners }` + `Invalidations.removed` →
  级联关闭浮层 → 移除实例 / 残留 DOM 根 → Runtime 清理死指针。
- **浮层是句柄**：独立根 + 独立 Layer；遮罩只是命中屏障；归属由 `root.owner` 解析；
  关不关由控件收到 `OverlayDismiss` 后决定。
- **主题顺序**：结构节点 `Baseline` → 控件 `sync` → 重放 XML 样式 → 显隐。
- **`Auto == Undefined == NaN`**：尺寸判定走 `Length::is_defined()`。
- **几何唯一来源**：`layout.bounds()`；`Layout.subtree` 只用于命中剪枝。
- **文本单向回流**：测量排版 → `TextState.shape` → 绘制复用；绘制期不重排。
- **静止帧零开销**：`Damage::take() == None` 时不建场景、不光栅化、不上屏。

---

## 常见坑（按主题）

### 写入与结构

- 改已有节点样式只有三条路：`set_layout` / `set_visual` / `edit_layout` /
  `edit_visual`；公开面没有整份覆盖入口，`Style` 只用于新建节点。
- 控件 `sync` 一律 `edit_*`，只碰自己托管的字段，否则会擦掉宿主写入。
- `Ctx::remove` 不能删自己的根；`insert_before` 同时校验容器与子节点归属。
- `ctx.mount` 返回**预留** `WidgetId`：发号当场可得，入表在批末；同一批里不要用
  `component_mut` 读刚挂上的实例，卸载后用 `contains` 判定。
- 派发产物必须同步收口 `commands` / `timers` / `mounts` / `unmounts`；
  新增副作用通道必须同步四处（`handle_command` / `handle_event` / `sync_one` / `tick`）。
- `Ctx` 只能由 `WidgetTree` 在派发期构造；向下驱动只有 `post` 与 `post_to_parent`。

### 事件与命令

- 事件沿 DOM 视觉祖先链，按实例去重；命令沿 `WidgetTree` 逻辑父链冒泡。
- 向上业务动作走 `Ctx::notify_parent` + `on_child_action`，不要编码进 `RawCommand`。
- `PointerEnter/Leave` 的 `target` 是命中节点，不能按实例链差过滤；同一控件内换子项
  也要收到进入 / 离开。
- 指针离开窗口 / 捕获松手必须让旧目标收 `PointerLeave`；否则悬停样式残留。
- 模态浮层打开时焦点陷阱只拦模态外事件；模态内输入框必须能收到按键 / IME。
- 两条定时通道不要混用：`Ctx::wake_in`（命令路由）与
  `WindowContext::wake_in`（宿主定时帧）。
- 后台线程给界面喂数据走 `Ctx::mailbox()` 拿 `Mailbox`（可跨线程），帧内
  「事件之后、命令之前」直落归属实例；不要自建 rev 计数器 + tick 快照 diff。

### 布局 / 渲染 / 损伤

- 布局脏边界内整棵子树重建；`layout::dirty::lift` 把脏节点提升到最近两轴已定祖先。
- 场景剔除只能跳图元、不能跳子树；判据与区域渲染同源。
- `render_scene_region` 的 `viewport` 必须是整窗物理尺寸，否则场景会整体缩放。
- `FrameBuffer` 全透明，`blit` 覆盖不是混合；`set_scale` / `resize` 后必须整窗损伤。
- vello 画布边长钳到 `u16::MAX` 且静默截断；超限在根因处断言。
- 图标路径用 `Arc<BezPath>` 共享，缩放 / 平移走 `SceneNode.transform`；
  不要每帧复制路径。
- `NodeData` 新增绘制期输入时必须同步 `dom::invalidate::between`，否则“数据变了画面不动”。

### 文本 / 输入

- 输入框换行宽度只有一个写入点：布局写回的 `TextEditor::set_wrap_width`。
- 插入符是渲染期叠加：聚焦 / 失焦 / 切焦点必须把旧焦点盒子登记损伤；
  `Runtime::blur` 走 `apply_focus(None)`，让原语与控件都收到失焦。
- IME 提交会改文本，必须带测量引擎；窗口默认关 IME，聚焦输入框才开。
- `Text` / `Image` / `Icon` 不参与命中；需要点击的图标要包一层 `NodeData::Div`。
- CJK 文本会触发 parley 缺断行数据警告；做中文前先解决 segmentation 数据。

### 浮层 / 主题

- 浮层按归属开：自己用 `open_overlay`，替逻辑子树实例用 `open_overlay_for(owner, spec)`。
- 值句柄统一暴露 `handle(cx)`；句柄只存 `root`，实例 id 由 `Node.owner` 反查。
- `z_index` 只同级生效；跨容器层级走 `Scene::push_layer`。
- Tooltip 是节点属性（`Dom::set_tooltip`），Runtime 统一做延时与锚定气泡。
- Message 用 filled 图标；`MessageHost` 统一管理多条消息的入列 / 堆叠 / 回收。

### XML / ViewModel

- 事件属性用连字符（`on-click`），不用 `on:click`（命名空间前缀）。
- 根元素必须自带父节点，`id` 由 `view.root` 承载，不能挂绑定 / 动作。
- 样式属性是“读-改-写”合并；不要用 `Style::default()` 覆盖已有节点。
- `<if>` 只切 `display`；`<for>` 按 key 复用行；`<Dialog>` 开合是浮层，不是重建主树。
- `dispatch` 不重放绑定；调用方必须跟 `apply_all` 或 `flush`。
- `Ref<T>` 字段没有 setter，改值用 `set` / `update`；版本扫描在 `flush` 末尾。
- `InputNumber` 的 `on-change` 同时覆盖手输与 `+/−` 步进；分页器箭头也走 `index_of`。
- 子窗口不与父窗口共享 VM；关闭按 `WindowTicket`，跨窗口数据显式传递。

### 平台

- 平台键翻译里 `NamedKey::Space` 必须带可打印文本；被动捕获面默认关 IME。
- 滚轮符号：Runtime 约定“正 = 内容上移”，winit 相反，平台层取负。
- WSLg 同时给 Wayland / X11 时，平台层检测到 `DISPLAY` 强制 X11。
- 整帧像素内容走 `Runtime::set_background_image`；不进 DOM、不参与布局。
- 宿主在 `AppHandler::on_frame` 改了界面状态要 `WindowContext::invalidate()`。

---

## 提交与验证

- 提交信息用中文，格式 `type(scope): 摘要`，正文列关键改动。
- 不主动推远端；合并 / 重置等破坏性操作先确认。
- 测试数变化不等于覆盖下降：删测试必须在新架构里有等价或更强的断言。
