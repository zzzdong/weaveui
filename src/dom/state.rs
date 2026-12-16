//! 状态面：跨帧保留、由原语行为独占更新的运行时数据。
//!
//! 与 [`NodeData`] 物理分离：数据可重写，状态只在节点创建时初始化一次；
//! 种类变化必须换节点（状态归零），同种类更新不得覆盖状态。

use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use crate::editor::{EditorSnapshot, TextEditor};
use crate::geom::Color;

use super::data::{Kind, NodeData};
use super::style::{FontSpec, Style};

/// 排版结果的不透明载荷（真实类型由 `text` 层提供，core 不依赖 parley）。
pub type TextShape = Arc<dyn Any + Send + Sync>;

/// 输入框占位符排版缓存的键：任一输入变了都必须重排。
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceholderKey {
    /// 占位文案。
    pub text: Arc<str>,
    /// 字体声明。
    pub font: FontSpec,
    /// 最终绘制色（含默认透明度的解析结果）。
    pub color: Color,
    /// 换行宽度；单行输入框没有上限。
    pub max_width: Option<f64>,
}

/// 文本的派生缓存与状态。
#[derive(Clone, Default)]
pub struct TextState {
    /// 布局阶段产出的排版结果，绘制必须复用同一份，不重新排版。
    pub shape: Option<TextShape>,
    /// 实际使用的换行宽度。
    pub wrap_width: Option<f64>,
}

impl fmt::Debug for TextState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextState")
            .field("has_shape", &self.shape.is_some())
            .field("wrap_width", &self.wrap_width)
            .finish_non_exhaustive()
    }
}

impl TextState {
    /// 内容或宽度变化时作废排版结果。
    pub fn invalidate_shape(&mut self) {
        self.shape = None;
        self.wrap_width = None;
    }
}

/// 一次编辑前的快照，撤销 / 重做用它恢复文本与光标。
///
/// 直接复用 [`EditorSnapshot`]（parley 编辑器的纯值投影），不再自己维护一份文本真相。
pub type InputSnapshot = EditorSnapshot;

/// 输入框的运行时状态（默认 uncontrolled：编辑器是文本的唯一真相）。
pub struct InputState {
    /// 文本 / 光标 / 选区 / IME 组合区的唯一真相（parley `PlainEditor` 的纯值封装）。
    ///
    /// `PlainEditor` 很大（自带排版缓存与样式表），装箱以保持 `PrimitiveState` 紧凑。
    pub editor: Box<TextEditor>,
    /// 框内水平滚动（视图状态，不属于编辑模型）。
    pub scroll: f64,
    /// 撤销栈（最旧在前）。
    ///
    /// 撤销是**原语状态**：历史只能由输入框自己写、自己读；合并窗口用运行时时钟
    /// （`Env::clock`），所以同一状态在离屏单测里也完全确定。
    pub undo: Vec<InputSnapshot>,
    /// 重做栈（撤销时压入，新的编辑清空）。
    pub redo: Vec<InputSnapshot>,
    /// 上一次记快照的时钟（秒，`f64::NEG_INFINITY` 表示不与任何输入合并）。
    pub last_edit_clock: f64,
    /// 占位符排版缓存：绘制期只读命中；输入变了由场景层按新键覆盖。
    pub placeholder: RefCell<Option<(PlaceholderKey, TextShape)>>,
}

impl InputState {
    /// 命中当前键的占位符排版；缓存由场景层按同一个键写入。
    #[must_use]
    pub fn placeholder_shape(&self, key: &PlaceholderKey) -> Option<TextShape> {
        self.placeholder
            .borrow()
            .as_ref()
            .filter(|(cached, _)| cached == key)
            .map(|(_, shape)| shape.clone())
    }

    /// 覆盖占位符排版缓存。
    pub fn set_placeholder_shape(&self, key: PlaceholderKey, shape: TextShape) {
        *self.placeholder.borrow_mut() = Some((key, shape));
    }
}

impl std::fmt::Debug for InputState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputState")
            .field("text", &self.editor.text())
            .field("scroll", &self.scroll)
            .field("undo", &self.undo.len())
            .field("redo", &self.redo.len())
            .finish_non_exhaustive()
    }
}

impl Clone for InputState {
    fn clone(&self) -> Self {
        Self {
            editor: self.editor.clone(),
            scroll: self.scroll,
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            last_edit_clock: self.last_edit_clock,
            placeholder: RefCell::new(self.placeholder.borrow().clone()),
        }
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            editor: Box::new(TextEditor::new(&Default::default(), "", None)),
            scroll: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit_clock: f64::NEG_INFINITY,
            placeholder: RefCell::new(None),
        }
    }
}

/// 输入框建态时的**初始**换行宽度：单行不换行；多行只在声明了明确宽度时给值。
///
/// 声明的宽度只是引导值：真正的换行宽度是布局算出的内容盒宽度，由布局写回
/// （`TextEditor::set_wrap_width`）同步。`width: auto` 时这里返回 `None`，
/// 不编造一个 240 之类的假宽度——那会让"被 stretch 撑满的多行输入框"按错误宽度换行。
#[must_use]
pub(crate) fn input_wrap_width(style: &Style, multiline: bool) -> Option<f64> {
    if !multiline {
        return None;
    }
    let declared = style.layout.width.resolve();
    if !declared.is_finite() {
        return None;
    }
    Some(
        (declared
            - style.layout.border.left
            - style.layout.border.right
            - style.layout.padding.left
            - style.layout.padding.right)
            .max(0.0),
    )
}

impl InputState {
    /// 当前状态的一份快照。
    #[must_use]
    pub fn snapshot(&self) -> InputSnapshot {
        self.editor.snapshot()
    }

    /// 用快照覆盖文本与光标（撤销 / 重做）。
    pub fn restore(&mut self, snapshot: InputSnapshot) {
        self.editor.restore(&snapshot);
    }

    /// 已提交文本（只读投影；真相在 `editor`）。
    #[must_use]
    pub fn value(&self) -> String {
        self.editor.text()
    }

    /// 光标字节偏移（只读投影）。
    #[must_use]
    pub fn caret(&self) -> usize {
        self.editor.snapshot().caret
    }

    /// 选区字节区间（只读投影）。
    #[must_use]
    pub fn selection(&self) -> Option<(usize, usize)> {
        self.editor.snapshot().selection
    }

    /// 是否处于 IME 组合期。
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.editor.is_composing()
    }
}

/// 滚动条拖动中的抓取点（窗口坐标，轴向由容器决定）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollDrag {
    /// 按下时指针在主轴上的坐标。
    pub grab: f64,
    /// 按下时的偏移。
    pub start_offset: f64,
}

/// 滚动容器的运行时状态。惯性速度回到实体上：实体跨帧保留，不会被声明 `default()` 清零。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollState {
    /// 当前偏移（唯一真相）。
    pub offset: f64,
    /// 惯性速度。
    pub velocity: f64,
    /// 正在拖动滑块时的抓取点。
    pub dragging: Option<ScrollDrag>,
}

/// 滑块的运行时状态（与输入框同款 uncontrolled：这里是唯一真相）。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SliderState {
    /// 当前值。
    pub value: f64,
}

/// 按 kind 分的原语状态。
#[derive(Clone, Default)]
pub enum PrimitiveState {
    /// 容器。
    #[default]
    Div,
    /// 文本。
    Text(TextState),
    /// 输入框。
    TextInput(InputState),
    /// 滚动容器。
    ScrollView(ScrollState),
    /// 滑块。
    Slider(SliderState),
    /// 图片（无运行时状态）。
    Image,
    /// 矢量图标（无运行时状态）。
    Icon,
}

impl PrimitiveState {
    /// 对应的原语种类。
    #[must_use]
    pub const fn kind(&self) -> Kind {
        match self {
            Self::Div => Kind::Div,
            Self::Text(_) => Kind::Text,
            Self::TextInput(_) => Kind::TextInput,
            Self::ScrollView(_) => Kind::ScrollView,
            Self::Slider(_) => Kind::Slider,
            Self::Image => Kind::Image,
            Self::Icon => Kind::Icon,
        }
    }
}

/// 一个实体的完整状态面。
#[derive(Clone, Default)]
pub struct State {
    /// 原语专属状态。
    pub primitive: PrimitiveState,
}

impl State {
    /// 按节点数据与样式创建初始状态。
    ///
    /// 初值只在这里读一次：之后文本、光标、滚动偏移、滑块值的真相都在状态面，
    /// 数据写入不得覆盖它们（`invalidate::between` 对初值字段不产生失效）。
    #[must_use]
    pub fn for_data(data: &NodeData, style: &Style) -> Self {
        let primitive = match data {
            NodeData::Div => PrimitiveState::Div,
            NodeData::Text { .. } => PrimitiveState::Text(TextState::default()),
            NodeData::TextInput {
                initial,
                font,
                multiline,
                ..
            } => {
                let wrap_width = input_wrap_width(style, *multiline);
                PrimitiveState::TextInput(InputState {
                    editor: Box::new(TextEditor::new(font, initial, wrap_width)),
                    ..InputState::default()
                })
            }
            NodeData::Scroll { .. } => PrimitiveState::ScrollView(ScrollState::default()),
            NodeData::Slider(spec) => PrimitiveState::Slider(SliderState { value: spec.value }),
            NodeData::Image { .. } => PrimitiveState::Image,
            NodeData::Icon { .. } => PrimitiveState::Icon,
        };
        Self { primitive }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input_data(initial: &str) -> NodeData {
        NodeData::TextInput {
            initial: initial.into(),
            placeholder: "".into(),
            font: Default::default(),
            multiline: false,
            secure: false,
            placeholder_color: None,
            selection_color: None,
            passive: false,
            ime: true,
            context_menu: true,
        }
    }

    #[test]
    fn for_data_seeds_input_value_from_data() {
        let state = State::for_data(&input_data("abc"), &Style::default());
        let PrimitiveState::TextInput(input) = &state.primitive else {
            panic!("必须是输入框状态");
        };
        assert_eq!(input.value().as_str(), "abc");
        assert_eq!(input.caret(), 0);
    }

    #[test]
    fn state_is_kept_until_the_node_is_replaced() {
        let mut state = State::for_data(&input_data("abc"), &Style::default());
        if let PrimitiveState::TextInput(input) = &mut state.primitive {
            input.editor.set_text("xyz");
            input.editor.select_byte_at(3);
            input.editor.select_range(1, 3);
        }
        let PrimitiveState::TextInput(input) = &state.primitive else {
            panic!("必须是输入框状态");
        };
        assert_eq!(input.value().as_str(), "xyz");
        assert_eq!(input.caret(), 3);
        assert_eq!(input.selection(), Some((1, 3)));
    }

    #[test]
    fn kind_follows_node_data() {
        let state = State::for_data(&NodeData::Div, &Style::default());
        assert_eq!(state.primitive.kind(), Kind::Div);
        let scroll = State::for_data(
            &NodeData::Scroll {
                axis: Default::default(),
                scrollbar: Default::default(),
            },
            &Style::default(),
        );
        assert_eq!(scroll.primitive.kind(), Kind::ScrollView);
    }

    #[test]
    fn text_shape_invalidation_clears_both_cache_fields() {
        let mut text = TextState {
            wrap_width: Some(200.0),
            ..TextState::default()
        };
        text.shape = Some(Arc::new(42_u32));
        text.invalidate_shape();
        assert!(text.shape.is_none());
        assert_eq!(text.wrap_width, None);
    }

    #[test]
    fn placeholder_shape_cache_is_keyed_by_every_layout_input() {
        let input = InputState::default();
        let key = PlaceholderKey {
            text: "提示".into(),
            font: FontSpec::default(),
            color: Color::BLACK,
            max_width: Some(120.0),
        };
        assert!(input.placeholder_shape(&key).is_none());
        input.set_placeholder_shape(key.clone(), Arc::new(7_u32));
        assert!(input.placeholder_shape(&key).is_some());

        let changed = PlaceholderKey {
            max_width: Some(121.0),
            ..key
        };
        assert!(input.placeholder_shape(&changed).is_none(), "宽度变了必须重排");
    }
}
