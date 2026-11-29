# weaveui 发布清单

当前版本：`0.0.1`。发布模型：主 crate `weaveui` + 配套 proc-macro crate `weaveui-macros`；
`weaveui-macros` 由 `markup` feature 可选依赖，必须随主 crate 同版本发布。

## 发布前门禁

```bash
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
cargo check --no-default-features --all-targets
cargo check --examples --all-features
cargo package -p weaveui-macros --allow-dirty   # 实际打包并编译验证
cargo package -p weaveui --list --allow-dirty   # 校验包内容（首次发布用）
```

`--all-features` 同时覆盖 `winit` / `clipboard` / `markup`；`--no-default-features`
验证无窗口 / 无宏的离屏路径仍然编译。

**首次发布的固有限制**：主 crate 依赖 `weaveui-macros = { version = "0.0.1" }`，
在 macros 上传到 crates.io 之前，`cargo package -p weaveui` 与
`cargo publish -p weaveui --dry-run` 会在解析依赖时失败（`no matching package`）。
所以首次发布只能先用 `--list` 校验内容，再按文末顺序发布；后续版本可以用完整的
`cargo publish --dry-run` 做门禁。

## 必须随包分发

- `src/`、`examples/`、`tests/`
- `README.md`、`LICENSE-MIT`、`LICENSE-APACHE`、`Cargo.lock`
- `Cargo.toml` 中的 `name` / `version` / `description` / `license` /
  `repository` / `readme` / `keywords` / `categories` / `rust-version`

不随包分发（`package.exclude`）：`docs/`、`AGENTS.md`、`RELEASE.md`、
`.gitignore`、`.gitattributes`、`rustfmt.toml`、`.codebuddy/`。

## 能力边界（0.0.1）

架构：**全 retained / DOM 直写**。业务组件实现 `Component`，通过 `Ctx` 持有不透明的
`Element` 句柄；`NodeId` 是 `Dom` 内部类型，不出现在公开 API 里。运行时只认内部契约
`Widget`（不导出），由 `ComponentAdapter` 适配——一套生命周期、一棵树。

- 纯 Rust、CPU 光栅（vello_cpu）、损伤驱动重画；静止帧不建场景、不光栅化、不上屏。
- 单窗口与多窗口宿主；窗口层基于 winit + softbuffer，可通过 feature 关闭；
  `NoHost` 可离屏跑完整链路。
- 底座自带：`geom`（kurbo `f64` + RGBA8）、`text` / `editor`（独占 parley）、
  `render`（场景 IR + 区域光栅化，`Renderer` trait 预留 GPU 后端）。
- 控件（命名对齐 TDesign，36 个）：`Text` / `Button` / `Column` / `Row` / `Center` /
  `Space` / `Divider` / `Tag` / `Progress` / `Checkbox` / `Switch` / `RadioGroup` /
  `Tabs` / `List` / `VirtualList` / `Tree` / `Select` / `MenuItem` / `MenuBar` / `Slider` /
  `Scroll` / `Message` / `Loading` / `Alert` / `Avatar` / `Badge` / `Breadcrumb` / `Card` /
  `Collapse` / `Empty` / `Link` / `Pagination` / `Statistic` / `Steps` / `TextField` /
  `InputNumber`。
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

## 已知限制（不作为 0.0.1 承诺）

- `List` 保留全量行；大列表用 `VirtualList`（固定行高）。
- `VirtualList` 暂不支持可变行高；`Tree` 展开 / 收起重建可见行。
- 损伤是单矩形并集：相距很远的两处同时变化会退化为一次较大的重画。
- 布局脏边界内是整棵子树重建（`FlexNode` 不复用）。
- 控件层仍有一部分同构样板（hover 状态机、行样式）。
- 彩色 emoji 由系统字体 fallback 决定。

## 实际上传

`cargo publish` 会向 crates.io 写入不可撤销的版本，且需要本地配置 token；
它不包含在自动化门禁里，必须单独确认后执行。发布顺序：

1. `cargo publish -p weaveui-macros`
2. 等待 crates.io 索引可见
3. `cargo publish -p weaveui`
