//! 原语行为：按 `Kind` 静态分发的 `on_event` / `tick`。
//!
//! 行为只改 `State`，产出纯值 `Effect`；几何、损伤物理化、命令路由、帧调度
//! 都在上层。能力经 [`Env`] 注入，因此这一层可以脱离渲染后端单测。
//!
//! 插入符闪烁**不在这里**：它是渲染相位，不进实体状态（决策 R4）。
//! Ctrl+C/V/X 与系统剪贴板留到阶段 5，因为取写剪贴板需要平台宿主。

mod scroll;
mod slider;
mod text_input;

use super::{
    Effect, Element, Env, Kind, Layout, NodeData, PointerEvents, PrimitiveState, RawEventKind, State, StyleRef,
    WidgetId,
};

/// 一次行为调用所需的只读上下文。
pub struct PrimitiveCtx<'a> {
    /// 目标节点。
    pub id: Element,
    /// 业务归属的 Widget；`None` 表示这段子树没有归属（不该上报业务命令）。
    pub widget: Option<WidgetId>,
    /// 节点数据。
    pub data: &'a NodeData,
    /// 节点样式。
    pub style: StyleRef<'a>,
    /// 当前几何（只用于产出重画矩形）。
    pub layout: &'a Layout,
    /// 宿主能力。
    pub env: &'a dyn Env,
    /// 世界坐标下的指针是否落在本节点布局盒内（**已考虑祖先与本节点的 `transform`**）。
    ///
    /// 事件携带的是世界坐标，而 `layout.bounds()` 是局部坐标；行为层自己比较会在
    /// 变换节点上得出错误结论，所以这个事实由持有实体表的 Runtime 算好交给它。
    /// 非指针事件恒为 `true`。
    pub pointer_inside: bool,
    /// 本次指针事件换算到目标节点局部空间的坐标（**已考虑祖先与本节点的 transform**）。
    ///
    /// `layout.bounds()` 和滚动条 / 滑块几何都是局部坐标；行为层必须用它而不是事件
    /// 携带的世界坐标。非指针事件为 `None`。
    pub pointer_local: Option<crate::geom::Point>,
}

impl<'a> PrimitiveCtx<'a> {
    /// 构造上下文（`pointer_inside` 默认 `true`，只适用于非指针事件的单测）。
    #[must_use]
    pub fn new(
        id: Element,
        widget: Option<WidgetId>,
        data: &'a NodeData,
        style: StyleRef<'a>,
        layout: &'a Layout,
        env: &'a dyn Env,
    ) -> Self {
        Self {
            id,
            widget,
            data,
            style,
            layout,
            env,
            pointer_inside: true,
            pointer_local: None,
        }
    }

    /// 注入"指针是否在本节点盒内"这个运行时事实（指针事件必须显式给）。
    #[must_use]
    pub fn with_pointer_inside(mut self, inside: bool) -> Self {
        self.pointer_inside = inside;
        self
    }

    /// 注入变换感知的局部指针坐标（指针事件必须显式给）。
    #[must_use]
    pub fn with_pointer_local(mut self, point: crate::geom::Point) -> Self {
        self.pointer_local = Some(point);
        self
    }

    /// 事件的局部指针坐标：单测构造的世界坐标默认等于局部坐标。
    #[must_use]
    pub fn local(&self, x: f64, y: f64) -> crate::geom::Point {
        self.pointer_local.unwrap_or(crate::geom::Point::new(x, y))
    }
}

/// 把一个原始事件交给目标原语。
pub fn on_event(ctx: &PrimitiveCtx<'_>, state: &mut State, event: &RawEventKind) -> Vec<Effect> {
    // 禁用态与文本叶子天然 inert：命中测试会把文本事件穿透给父节点。
    if is_inert(ctx.style) || ctx.data.kind() == Kind::Text {
        return Vec::new();
    }

    let mut effects = Vec::new();
    match &mut state.primitive {
        PrimitiveState::Div | PrimitiveState::Text(_) | PrimitiveState::Image | PrimitiveState::Icon => {}
        PrimitiveState::TextInput(input) => effects.extend(text_input::on_event(ctx, input, event)),
        PrimitiveState::ScrollView(scroll) => effects.extend(scroll::on_event(ctx, scroll, event)),
        PrimitiveState::Slider(slider) => effects.extend(slider::on_event(ctx, slider, event)),
    }
    effects
}

/// 原语自报重画矩形，统一由 `paint_bounds` 把损伤扩出去。
pub(crate) fn repaint(ctx: &PrimitiveCtx<'_>) -> Effect {
    Effect::Repaint(ctx.data.paint_bounds(ctx.style, ctx.layout.bounds()))
}

/// 该原语是否**认领**这类事件；不认领时 Runtime 沿祖先链继续路由。
///
/// 认领规则（只描述原语语义，不涉及业务）：
/// - 指针三件套：任何非文本节点都认领（文本叶子由命中测试直接穿透）；
/// - 滚轮：只有滚动容器认领，其余容器放行给祖先（嵌套滚动因此天然成立）；
/// - 按键 / IME / 焦点：只有输入框认领。
#[must_use]
pub fn claims(data: &NodeData, style: StyleRef<'_>, event: &RawEventKind) -> bool {
    // inert 子树既不该被命中，也不该在捕获路径上吞掉事件。
    if is_inert(style) {
        return false;
    }
    match event {
        RawEventKind::PointerMove { .. }
        | RawEventKind::PointerDown { .. }
        | RawEventKind::PointerUp { .. }
        | RawEventKind::PointerLeave
        | RawEventKind::SecondaryDown { .. }
        | RawEventKind::SecondaryUp { .. }
        | RawEventKind::AuxDown { .. }
        | RawEventKind::AuxUp { .. } => data.kind() != Kind::Text,
        RawEventKind::Wheel { .. } => data.kind() == Kind::ScrollView,
        RawEventKind::KeyPress { .. }
        | RawEventKind::Edit(_)
        | RawEventKind::ImePreedit { .. }
        | RawEventKind::ImeCommit { .. }
        | RawEventKind::ImeCancel
        | RawEventKind::Focus
        | RawEventKind::Blur => data.kind() == Kind::TextInput,
    }
}

/// 推进一个时间步；只有需要连续动画的原语才产出唤醒。
pub fn tick(ctx: &PrimitiveCtx<'_>, state: &mut State, dt: f64) -> Vec<Effect> {
    match &mut state.primitive {
        PrimitiveState::ScrollView(scroll) => scroll::tick(ctx, scroll, dt),
        _ => Vec::new(),
    }
}

fn is_inert(style: StyleRef<'_>) -> bool {
    style.visual.pointer_events == PointerEvents::None
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::dom::{InputState, PointerEvents, PrimitiveState, RawCommand, ScrollState, Style, Wake};
    use crate::geom::Size;

    use super::*;

    /// 单测固定剪贴板内容：粘贴路径要能验证结果，拷贝路径只校验 Effect。
    const CLIPBOARD: &str = "P";

    struct MockEnv {
        caret: Option<usize>,
        max: f64,
    }

    impl Env for MockEnv {
        fn caret_offset(&self, _x: f64, _y: f64) -> Option<usize> {
            self.caret
        }

        fn clipboard(&self) -> Option<Arc<str>> {
            Some(Arc::from(CLIPBOARD))
        }

        fn scroll_extent(&self) -> Option<(f64, f64)> {
            Some((0.0, self.max))
        }

        fn is_dragging(&self) -> bool {
            false
        }

        fn clock(&self) -> f64 {
            0.0
        }

        fn click_count(&self) -> u8 {
            1
        }
    }

    fn layout() -> Layout {
        Layout {
            size: Size::new(100.0, 30.0),
            ..Layout::default()
        }
    }

    fn key(name: &str, text: Option<&str>, ctrl: bool, shift: bool) -> RawEventKind {
        RawEventKind::KeyPress {
            name: Arc::from(name),
            text: text.map(Arc::from),
            ctrl,
            shift,
        }
    }

    fn pointer_down() -> RawEventKind {
        RawEventKind::PointerDown { x: 20.0, y: 4.0 }
    }

    /// 测试夹具：持有数据与样式，供上下文与初始状态共享同一份值。
    struct Fixture {
        data: NodeData,
        style: Style,
    }

    impl Fixture {
        fn new(data: NodeData) -> Self {
            Self {
                data,
                style: Style::default(),
            }
        }

        fn new_with(data: NodeData, style: Style) -> Self {
            Self { data, style }
        }

        fn state(&self) -> State {
            State::for_data(&self.data, &self.style)
        }

        fn ctx<'a>(&'a self, layout: &'a Layout, env: &'a dyn Env) -> PrimitiveCtx<'a> {
            PrimitiveCtx::new(
                Element::null(),
                Some(WidgetId::null()),
                &self.data,
                self.style.as_ref(),
                layout,
                env,
            )
        }
    }

    fn div() -> NodeData {
        NodeData::Div
    }

    fn text(content: &str) -> NodeData {
        NodeData::Text {
            content: content.into(),
            font: crate::dom::FontSpec::default(),
        }
    }

    fn scroll() -> NodeData {
        NodeData::Scroll {
            axis: crate::dom::ScrollAxis::Vertical,
            scrollbar: crate::dom::ScrollbarDecl::default(),
        }
    }

    fn input(initial: &str) -> NodeData {
        NodeData::TextInput {
            initial: initial.into(),
            placeholder: "".into(),
            font: crate::dom::FontSpec::default(),
            multiline: false,
            secure: false,
            passive: false,
            ime: true,
            context_menu: true,
            placeholder_color: None,
            selection_color: None,
        }
    }

    /// 判断原语是否认领事件（样式取默认）。
    fn claims_data(data: &NodeData, event: &RawEventKind) -> bool {
        claims(data, Style::default().as_ref(), event)
    }
    fn wake_of(effects: &[Effect]) -> Wake {
        Wake::fold(effects.iter().map(Effect::wake))
    }

    fn scroll_of(state: &State) -> &ScrollState {
        let PrimitiveState::ScrollView(scroll) = &state.primitive else {
            panic!("必须是滚动状态");
        };
        scroll
    }

    fn input_of(state: &State) -> &InputState {
        let PrimitiveState::TextInput(input) = &state.primitive else {
            panic!("必须是输入框状态");
        };
        input
    }

    #[test]
    fn inert_and_text_nodes_ignore_events() {
        let mut style = Style::default();
        style.visual.pointer_events = PointerEvents::None;
        let layout = layout();
        let env = MockEnv {
            caret: None,
            max: 100.0,
        };
        let fx = Fixture::new_with(div(), style);
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        assert!(on_event(&ctx, &mut state, &pointer_down()).is_empty());

        let fx = Fixture::new(text("hi"));
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        assert!(on_event(&ctx, &mut state, &pointer_down()).is_empty());
    }

    #[test]
    fn wheel_is_claimed_by_scroll_views_only() {
        let wheel = RawEventKind::Wheel {
            delta_x: 0.0,
            delta_y: 10.0,
        };
        assert!(!claims_data(&div(), &wheel), "普通容器必须放行滚轮");
        assert!(claims_data(&scroll(), &wheel));
        assert!(claims_data(&div(), &pointer_down()));
        assert!(!claims_data(&text("hi"), &pointer_down()), "文本叶子不认领指针");
        assert!(claims_data(&input(""), &RawEventKind::Focus));
        assert!(!claims_data(&div(), &RawEventKind::Focus));
    }

    #[test]
    fn wheel_moves_offset_and_requests_inertia() {
        let fx = Fixture::new(scroll());
        let layout = layout();
        let env = MockEnv {
            caret: None,
            max: 100.0,
        };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        let effects = on_event(
            &ctx,
            &mut state,
            &RawEventKind::Wheel {
                delta_x: 0.0,
                delta_y: 24.0,
            },
        );
        assert_eq!(scroll_of(&state).offset, 24.0);
        assert!(scroll_of(&state).velocity > 0.0);
        assert_eq!(wake_of(&effects), Wake::Now);
        assert!(matches!(effects[0], Effect::Repaint(_)));
    }

    #[test]
    fn wheel_is_clamped_to_scroll_extent() {
        let fx = Fixture::new(scroll());
        let layout = layout();
        let env = MockEnv { caret: None, max: 10.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(
            &ctx,
            &mut state,
            &RawEventKind::Wheel {
                delta_x: 0.0,
                delta_y: 24.0,
            },
        );
        assert_eq!(scroll_of(&state).offset, 10.0);
    }

    #[test]
    fn inertia_decays_and_stops_at_the_edge() {
        let fx = Fixture::new(scroll());
        let layout = layout();
        let env = MockEnv { caret: None, max: 30.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(
            &ctx,
            &mut state,
            &RawEventKind::Wheel {
                delta_x: 0.0,
                delta_y: 24.0,
            },
        );

        let mut stopped = false;
        for _ in 0..200 {
            let effects = tick(&ctx, &mut state, 0.016);
            if wake_of(&effects) != Wake::Now {
                stopped = true;
                break;
            }
        }
        assert!(stopped, "惯性必须自己停下");
        assert!(scroll_of(&state).offset <= 30.0);
        assert_eq!(scroll_of(&state).velocity, 0.0);
    }

    #[test]
    fn pointer_down_stops_inertia() {
        let fx = Fixture::new(scroll());
        let layout = layout();
        let env = MockEnv {
            caret: None,
            max: 1000.0,
        };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(
            &ctx,
            &mut state,
            &RawEventKind::Wheel {
                delta_x: 0.0,
                delta_y: 24.0,
            },
        );
        assert!(scroll_of(&state).velocity > 0.0);

        on_event(&ctx, &mut state, &pointer_down());
        assert_eq!(scroll_of(&state).velocity, 0.0);
        assert!(tick(&ctx, &mut state, 0.016).is_empty());
    }

    #[test]
    fn text_input_inserts_and_reports_change() {
        let fx = Fixture::new(input("ab"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        let move_end = on_event(&ctx, &mut state, &key("End", None, false, false));
        assert!(
            move_end.iter().all(|e| !matches!(e, Effect::Command(_))),
            "光标移动不改文本"
        );
        let effects = on_event(&ctx, &mut state, &key("x", Some("x"), false, false));
        assert_eq!(input_of(&state).value().as_str(), "abx");
        assert!(effects.contains(&Effect::Command(RawCommand::TextChanged {
            target: WidgetId::null(),
            key: Element::null(),
            value: Arc::from("abx"),
        })));
    }

    #[test]
    fn text_change_carries_the_declaration_key() {
        // 同一页面的两个输入框只有 target 相同，业务必须靠声明 key 区分。
        let fx = Fixture::new(input("ab"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        let effects = on_event(&ctx, &mut state, &key("End", None, false, false));
        assert!(
            effects.iter().all(|e| !matches!(e, Effect::Command(_))),
            "光标移动不改文本"
        );

        let effects = on_event(&ctx, &mut state, &key("x", Some("x"), false, false));
        assert!(
            effects.contains(&Effect::Command(RawCommand::TextChanged {
                target: WidgetId::null(),
                key: Element::null(),
                value: Arc::from("abx"),
            })),
            "变更命令必须带上产生它的声明节点 key"
        );
    }

    #[test]
    fn backspace_deletes_a_whole_grapheme_cluster() {
        let fx = Fixture::new(input("a👨‍👩‍👧b"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("End", None, false, false));
        on_event(&ctx, &mut state, &key("Backspace", None, false, false));
        assert_eq!(input_of(&state).value().as_str(), "a👨‍👩‍👧");
        on_event(&ctx, &mut state, &key("Backspace", None, false, false));
        assert_eq!(input_of(&state).value().as_str(), "a");
    }

    #[test]
    fn ctrl_arrows_move_by_word_and_ctrl_backspace_deletes_a_word() {
        let fx = Fixture::new(input("alpha beta"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        on_event(&ctx, &mut state, &key("End", None, false, false));
        assert_eq!(input_of(&state).caret(), 10, "End 移到文本尾");

        // Ctrl+← 跳过一个词（"beta" 到 "alpha| beta"）。
        on_event(&ctx, &mut state, &key("ArrowLeft", None, true, false));
        assert_eq!(input_of(&state).caret(), 6);

        // Ctrl+Backspace 删掉光标前的一个词。
        on_event(&ctx, &mut state, &key("Backspace", None, true, false));
        assert_eq!(input_of(&state).value().as_str(), "alpha ");
    }

    #[test]
    fn home_and_end_stay_on_the_current_line_unless_ctrl_is_held() {
        let fx = Fixture::new(input("alpha\nbeta"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        on_event(&ctx, &mut state, &key("End", None, true, false));
        assert_eq!(input_of(&state).caret(), 10, "Ctrl+End 停在文本尾（第二行行尾）");

        on_event(&ctx, &mut state, &key("Home", None, false, false));
        assert_eq!(input_of(&state).caret(), 6, "Home 停在当前行行首，不是文本首");

        on_event(&ctx, &mut state, &key("End", None, false, false));
        assert_eq!(input_of(&state).caret(), 10, "End 停在当前行行尾");

        on_event(&ctx, &mut state, &key("Home", None, true, false));
        assert_eq!(input_of(&state).caret(), 0, "Ctrl+Home 才回到文本首");
    }

    #[test]
    fn shift_arrow_extends_selection_with_a_stable_anchor() {
        let fx = Fixture::new(input("abcd"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("End", None, false, false));

        on_event(&ctx, &mut state, &key("ArrowLeft", None, false, true));
        assert_eq!(input_of(&state).selection(), Some((3, 4)));
        on_event(&ctx, &mut state, &key("ArrowLeft", None, false, true));
        assert_eq!(input_of(&state).selection(), Some((2, 4)), "锚点固定在 4");
        assert_eq!(input_of(&state).caret(), 2);
    }

    #[test]
    fn typing_past_the_content_box_scrolls_the_caret_into_view() {
        let fx = Fixture::new(input(""));
        let layout = layout(); // 100x30，无边框内边距 ⇒ 内容宽 100
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        // 必须真的打出内容盒宽度：`caret_x` 现在是插入点本身（不再带半个字号的偏置），
        // 12 个字符在 100 宽的盒子里还放得下。
        for _ in 0..40 {
            on_event(&ctx, &mut state, &key("x", Some("x"), false, false));
        }

        assert_eq!(input_of(&state).value().len(), 40);
        assert!(
            input_of(&state).scroll > 0.0,
            "插入符必须滚进视野，实得 {}",
            input_of(&state).scroll
        );
        // 插入符（编辑器的真实排版几何）滚过之后必须落在 100 宽的内容盒内。
        let input = input_of(&state);
        assert!(input.editor.caret_x() - input.scroll <= 100.0);
    }

    #[test]
    fn moving_the_caret_back_to_the_head_resets_scroll() {
        let fx = Fixture::new(input(""));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        for _ in 0..40 {
            on_event(&ctx, &mut state, &key("x", Some("x"), false, false));
        }
        assert!(input_of(&state).scroll > 0.0, "40 个字符必须溢出 100 宽的内容盒");

        on_event(&ctx, &mut state, &key("Home", None, false, false));
        assert_eq!(input_of(&state).scroll, 0.0, "回到开头必须把内容拉回原位");
    }

    #[test]
    fn continuous_typing_within_the_window_is_one_undo_step() {
        let fx = Fixture::new(input(""));
        let layout = layout();
        // MockEnv 的时钟恒为 0 ⇒ 所有编辑都落在合并窗口内。
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        for text in ["a", "b", "c"] {
            on_event(&ctx, &mut state, &key(text, Some(text), false, false));
        }
        assert_eq!(input_of(&state).value().as_str(), "abc");
        assert_eq!(input_of(&state).undo.len(), 1, "合并窗口内只留一步");

        on_event(&ctx, &mut state, &key("z", Some("z"), true, false));
        assert_eq!(input_of(&state).value().as_str(), "", "一次撤销回到输入前");

        on_event(&ctx, &mut state, &key("y", Some("y"), true, false));
        assert_eq!(input_of(&state).value().as_str(), "abc", "重做回到最新");
    }

    #[test]
    fn ctrl_c_copies_the_selection_without_typing_a_letter() {
        let fx = Fixture::new(input("abcd"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("End", None, false, false));
        on_event(&ctx, &mut state, &key("ArrowLeft", None, false, true));

        let effects = on_event(&ctx, &mut state, &key("c", Some("c"), true, false));
        assert!(effects.contains(&Effect::Clipboard("d".to_owned())));
        assert_eq!(input_of(&state).value().as_str(), "abcd", "Ctrl+C 不能把 c 打进框里");
    }

    #[test]
    fn ctrl_x_cuts_the_selection_into_the_clipboard() {
        let fx = Fixture::new(input("abcd"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("a", None, true, false));

        let effects = on_event(&ctx, &mut state, &key("x", Some("x"), true, false));
        assert!(effects.contains(&Effect::Clipboard("abcd".to_owned())));
        assert_eq!(input_of(&state).value().as_str(), "");
        assert!(effects.contains(&Effect::Command(RawCommand::TextChanged {
            target: WidgetId::null(),
            key: Element::null(),
            value: Arc::from(""),
        })));
    }

    #[test]
    fn ctrl_x_without_selection_keeps_the_text() {
        let fx = Fixture::new(input("ab"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("End", None, false, false));
        let effects = on_event(&ctx, &mut state, &key("x", Some("x"), true, false));
        assert!(effects.is_empty());
        assert_eq!(input_of(&state).value().as_str(), "ab");
    }

    #[test]
    fn ctrl_v_pastes_at_the_caret() {
        let fx = Fixture::new(input("ab"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("End", None, false, false));

        let effects = on_event(&ctx, &mut state, &key("v", Some("v"), true, false));
        assert_eq!(input_of(&state).value().as_str(), "abP", "粘贴内容来自 Env::clipboard");
        assert!(effects.contains(&Effect::Command(RawCommand::TextChanged {
            target: WidgetId::null(),
            key: Element::null(),
            value: Arc::from("abP"),
        })));
    }

    #[test]
    fn unhandled_ctrl_combinations_do_not_type() {
        let fx = Fixture::new(input("ab"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("End", None, false, false));
        assert!(on_event(&ctx, &mut state, &key("q", Some("q"), true, false)).is_empty());
        assert_eq!(input_of(&state).value().as_str(), "ab");
    }

    #[test]
    fn ctrl_a_selects_all() {
        let fx = Fixture::new(input("abc"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &key("a", None, true, false));
        assert_eq!(input_of(&state).selection(), Some((0, 3)));
        assert_eq!(input_of(&state).caret(), 3);
    }

    #[test]
    fn ime_preedit_commit_and_cancel() {
        let fx = Fixture::new(input(""));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();

        on_event(
            &ctx,
            &mut state,
            &RawEventKind::ImePreedit {
                text: Arc::from("ni"),
                cursor: Some((0, 2)),
            },
        );
        assert!(input_of(&state).is_composing());
        assert_eq!(input_of(&state).value().as_str(), "", "组合串不属于 value");

        on_event(&ctx, &mut state, &RawEventKind::ImeCommit { text: Arc::from("你") });
        assert!(!input_of(&state).is_composing());
        assert_eq!(input_of(&state).value().as_str(), "你");

        on_event(
            &ctx,
            &mut state,
            &RawEventKind::ImePreedit {
                text: Arc::from("hao"),
                cursor: None,
            },
        );
        on_event(&ctx, &mut state, &RawEventKind::ImeCancel);
        assert!(!input_of(&state).is_composing());
        assert_eq!(input_of(&state).value().as_str(), "你");
    }

    #[test]
    fn printable_key_implicitly_commits_preedit() {
        let fx = Fixture::new(input(""));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(
            &ctx,
            &mut state,
            &RawEventKind::ImePreedit {
                text: Arc::from("ni"),
                cursor: None,
            },
        );
        on_event(&ctx, &mut state, &key("x", Some("x"), false, false));
        assert!(!input_of(&state).is_composing());
        assert_eq!(input_of(&state).value().as_str(), "nix");
    }

    #[test]
    fn editing_keys_belong_to_ime_while_composing() {
        let fx = Fixture::new(input("ab"));
        let layout = layout();
        let env = MockEnv { caret: None, max: 0.0 };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(
            &ctx,
            &mut state,
            &RawEventKind::ImePreedit {
                text: Arc::from("ni"),
                cursor: None,
            },
        );
        assert!(on_event(&ctx, &mut state, &key("Backspace", None, false, false)).is_empty());
        assert_eq!(input_of(&state).value().as_str(), "ab");
        assert!(input_of(&state).is_composing());
    }

    #[test]
    fn pointer_down_places_caret_via_env() {
        let fx = Fixture::new(input("abcd"));
        let layout = layout();
        let env = MockEnv {
            caret: Some(2),
            max: 0.0,
        };
        let ctx = fx.ctx(&layout, &env);
        let mut state = fx.state();
        on_event(&ctx, &mut state, &pointer_down());
        assert_eq!(input_of(&state).caret(), 2);
        assert_eq!(input_of(&state).selection(), None);
    }

    #[test]
    fn idle_primitives_do_not_request_tick() {
        for decl in [div(), text("hi"), input("abc")] {
            let layout = layout();
            let env = MockEnv { caret: None, max: 0.0 };
            let fx = Fixture::new(decl);
            let ctx = fx.ctx(&layout, &env);
            let mut state = fx.state();
            assert!(tick(&ctx, &mut state, 0.016).is_empty());
            assert_eq!(wake_of(&tick(&ctx, &mut state, 0.016)), Wake::Never);
        }
    }
}
