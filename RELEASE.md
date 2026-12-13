# weaveui 发布清单

当前版本：`0.0.4`。发布模型：主 crate `weaveui` + 配套 proc-macro crate `weaveui-macros`；
`weaveui-macros` 由 `markup` feature 可选依赖，必须随主 crate 同版本发布。

## 发布前门禁

```bash
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo check --no-default-features --all-targets
cargo check --examples --all-features
# release 也要过类型检查：debug_assert! 的条件在 release 仍编译，只靠 debug 检查会漏。
cargo check --release --all-features --all-targets
cargo package -p weaveui-macros --allow-dirty   # 实际打包并编译验证
cargo package -p weaveui --list --allow-dirty   # 校验包内容（首次发布用）
```

`--all-features` 同时覆盖 `winit` / `clipboard` / `markup`；`--no-default-features`
验证无窗口 / 无宏的离屏路径仍然编译。

**新版本发布顺序的固有限制**：主 crate 依赖 `weaveui-macros = { version = "0.0.4" }`，
在对应版本的 macros 上传到 crates.io 之前，`cargo package -p weaveui` 与
`cargo publish -p weaveui --dry-run` 会在解析依赖时失败（`no matching package`）。
所以主 crate 只能先用 `--list` 校验内容，再按文末顺序发布；宏 crate 可见后再补完整的
`cargo publish --dry-run` 门禁。

## 必须随包分发

- `src/`、`examples/`、`tests/`
- `README.md`、`LICENSE-MIT`、`LICENSE-APACHE`、`Cargo.lock`
- `Cargo.toml` 中的 `name` / `version` / `description` / `license` /
  `repository` / `readme` / `keywords` / `categories`

不随包分发（`package.exclude`）：`docs/`、`AGENTS.md`、`RELEASE.md`、
`.gitignore`、`.gitattributes`、`rustfmt.toml`、`.codebuddy/`。

## 能力边界（0.0.4）

架构：**全 retained / DOM 直写**。业务组件实现 `Component`，通过 `Ctx` 持有不透明的
`Element` 句柄；`NodeId` 是 `Dom` 内部类型，不出现在公开 API 里。运行时只认内部契约
`Widget`（不导出），由 `ComponentAdapter` 适配——一套生命周期、一棵树。

- 纯 Rust、CPU 光栅（vello_cpu）、损伤驱动重画；静止帧不建场景、不光栅化、不上屏。
- 单窗口与多窗口宿主；窗口层基于 winit + softbuffer，可通过 feature 关闭；
  `NoHost` 可离屏跑完整链路。
- 底座自带：`geom`（kurbo `f64` + RGBA8）、`text` / `editor`（独占 parley）、
  `render`（场景 IR + 区域光栅化，`Renderer` trait 预留 GPU 后端）。
- 控件（命名对齐 TDesign，42 个）：`Text` / `Button` / `Column` / `Row` / `Grid` / `Center` /
  `Space` / `Divider` / `Tag` / `Progress` / `Checkbox` / `Switch` / `RadioGroup` /
  `Tabs` / `List` / `VirtualList` / `Tree` / `TreeSelect` / `Select` / `Dialog` / `Drawer` /
  `TagInput` / `MenuItem` / `MenuBar` / `Slider` / `Scroll` / `Message` / `Loading` / `Alert` /
  `Avatar` / `Badge` / `Breadcrumb` / `Card` / `Collapse` / `Empty` / `Link` / `Pagination` /
  `Statistic` / `Steps` / `Input` / `InputNumber` / `Table`。
- 虚拟列表：只挂可见行 + 缓冲，滚动命令按逻辑下标重绑；固定行高，内容总高由上下占位块撑起。
- 主题：TDesign token 表（浅色 / 深色 / 任意覆盖）、三档阴影、全量 TDesign 矢量图标。
- 文本编辑：选区、IME、撤销 / 重做、剪贴板、按词移动与按词删除；
  输入框单行 / 多行、密码掩码、被动捕获面（终端 / 画布）。
- 交互：拖放（阈值 + 负载 + 目标判定）、右键 `ContextClick`、辅助键 `AuxClick`、
  滚轮与惯性滚动、滚动条拖动、DPI 缩放。
- 浮层：`Placement::Center` / `TopCenter` / `Anchored` / `At`，遮罩是命中屏障，
  `OverlayDismiss` 回投给声明者；tooltip 由 Runtime 自建。
- XML 视图与 `#[view_model(..., ui)]`：业务只实现 `{Vm}Commands`，不接触 `Element`；
  重复区按 key 复用行，`<Dialog>` / `<Window>` 由生成代码管理。

## 已知限制（不作为 0.0.4 承诺）

- `List` 保留全量行；大列表用 `VirtualList`（固定行高）。
- `VirtualList` 暂不支持可变行高；`Tree` 展开 / 收起重建可见行。
- 损伤是单矩形并集：相距很远的两处同时变化会退化为一次较大的重画。
- 布局脏边界内是整棵子树重建（`FlexNode` 不复用）。
- 控件层仍有一部分同构样板（hover 状态机、行样式）。
- 彩色 emoji 由系统字体 fallback 决定。

## 0.0.4 变更摘要

修复 0.0.3 的 release 构建失败（版本号不可复用，直接发补丁版）：

- **release 编译修复**：`Ctx::owns()` 之前按 `debug_assertions` 裁掉，但 `debug_assert!`
  的条件在 release 下仍参与类型检查，`cargo build --release` 会报
  `no method named owns`。改为常驻编译；检查本身在 release 仍是空操作，不产生代码。
- **发布门禁**：新增 `cargo check --release --all-features --all-targets`，避免同类
  「只在 debug 可见」的符号再次漏过。

---

## 0.0.3 变更摘要

相对 0.0.2 的变化：新增 5 个控件、跨线程邮箱与布局后回调、过渡动画，并升级渲染 / 文本 /
XML 依赖主版本。

**新增能力**

- **控件（+5，共 42 个）**：`Dialog`（模态浮层）、`Drawer`（侧边浮层，单面板容器）、
  `TagInput`（标签输入）、`TreeSelect`（树形选择）、`Table`（表头 + 条纹行 + 列宽）。
  全部接入 XML 声明式，不走 `CustomWidget` 旁路。
- **跨线程邮箱**：`Ctx::mailbox()` 返回可克隆的 `Mailbox`，后台线程在帧内「事件之后、
  命令之前」直落归属实例；不需要自建 rev 计数 + tick 快照 diff。
- **布局后回调**：`Component::after_layout` 在布局完成后按实例派发，供需要读
  `layout.bounds()` 的控件（虚拟列表 / 滚动 / 树）收口。
- **过渡动画（enter-only）**：`VisualStyle::transition_duration` 控制视觉插值，hover
  进入走缓动、离开与 pressed/on 切换瞬时；已迁移到 `Button` / `Checkbox` / `Switch` /
  `Tabs`。XML 支持 `transition-duration` / `transition-easing` / `transition` 简写；
  Dom store 按「新旧都 > 0 且存在可插值差异」三重条件兜底，初始 apply 不触发过渡。
- **Tree**：懒加载分支、行主体开合保留选中语义、连击次数上报、展开态查询、逐节点拖曳
  （自拖 / 环检测）。
- **菜单**：`MenuItem::build_context` 程序化上下文菜单；禁用项不响应悬停 / 点击且不关闭菜单。
- **剪贴板通道**：控件写系统剪贴板统一走帧末 `Effect` 提交，不再同步写入。
- **XML**：属性解析下沉到各控件 `from_xml`，`Inner` 枚举改为 `Box<dyn WidgetHandle>`，
  新增通用属性解析工具；支持注册自定义标签与声明式事件。

**行为修正**

- **布局绝对定位**：`layout::dirty::lift()` 在绝对定位子节点尺寸变化时，正确将父节点标记 `layout_dirty`，保证 inset/位置重排。
- **结构删除闭环**：`Runtime::reconcile_removed()` 级联关闭被删子树归属的浮层、清理 `WidgetTree` 实例，防止浮层泄漏与永久模态阻塞。
- **浮层归属修正**：`WidgetTree::cleanup_owners()` 新增公共方法，运行时结构删除统一收尾焦点/悬停/捕获/拖放残留状态。
- **图标共享**：`Icon` 几何路径 `BezPath` 以 `Arc` 共享并 thread-local 缓存，禁止每帧克隆。
- **InputNumber 步进归一化**：宏生成 `step_from_click` → `TextChanged`，统一走 `on-change` 分派路径（手输与 ± 步进行为一致）。
- **Space 键可打印文本**：平台层 `NamedKey::Space` 返回 `(" ", Some(" "))`，输入框可直接插入空格。
- **命令路由安全**：XML `handle_command` 保留 `owns` 检查方法供手动模式使用，自动模式由命令路由器按 `WidgetId` 路由。
- **焦点遍历**：Tab 遍历剪枝隐藏子树，不把焦点送进不可见节点。

**依赖与兼容**

- `vello_cpu` 0.4 → 0.5：`RenderContext::reset_and_resize` 已移除，区域光栅化改用
  `reset_with(ResetOptions { size, shrink: false })`，语义与旧接口一致。
- `parley` 0.13 → 0.14；`roxmltree` 0.20 → 0.21；`syn` 2 → 3（`weaveui-macros`）。
- 公开类型调整：`TextField` → `Input`；`Tree` 与新增的 `TreeSelect` 分列两个模块；
  示例入口改为 `counter` / `gallery` / `xml_counter` / `xml_gallery`。
- 不再声明 `rust-version`（不承诺 MSRV），随 stable 工具链。
- **文档同步**：`DESIGN.md` 过期限制项已清理，能力边界与 0.0.3 一致。

---

## 0.0.2 变更摘要

相对 0.0.1 的变化（均为内部质量与行为修正，公开分层与控件清单不变）：

- 启动内存：字体字节在 `TextRun::font_data` 中共享 parley `Blob`，不再全量复制；
  `Runtime::scaled` 一次确定视口与帧缓冲，避免重复分配。
- DOM 生命周期：`insert_before` 拒绝成环；卸载 Widget 级联关闭自有浮层与子实例；
  删除节点同步摘除浮层条目，卸载时收尾焦点 / 捕获 / 拖动 / 定时器。
- 失效与绘制：写 API 与布局写回登记 `old ∪ new` 的绘制外扩损伤（阴影、聚焦环、
  滑块把手）；删除从未被消费的失效通道与样式字段。
- 布局：修正 `gap` 与 `justify-content` 的空间分配、绝对定位无 inset 时的重复
  padding+border、收缩后换行文本重测；`Renderer::resize` 保留字体 / 字形缓存。
- 输入与坐标：滚轮命令改为双轴（`delta_x` / `delta_y`，正 = 内容上移），横轴不除 DPI；
  滑块与滚动条改用变换感知的局部坐标；模态遮罩下不再向被动捕获面派发旁路命令；
  禁用输入框自动失焦，数字输入归一化反向量程。
- 文本：RTL 方向与文本范围从 cluster 推导，span 扩展属性偏移修正，多行双击选词
  使用真实行盒，撤销恢复统一走排版刷新入口。
- 回归：新增浮层卸载、gap 空间分配、反向量程、滚轮纵轴等测试；全量测试、clippy、
  fmt、无窗口构建均通过。

## 实际上传

`cargo publish` 会向 crates.io 写入不可撤销的版本，且需要本地配置 token；
它不包含在自动化门禁里，必须单独确认后执行。发布顺序：

1. `cargo publish -p weaveui-macros`
2. 等待 crates.io 索引可见
3. `cargo publish -p weaveui`
