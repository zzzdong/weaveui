//! XML 样式属性 → `Style` 覆盖。
//!
//! 关键约束：**读-改-写**，绝不整体替换。控件构造函数已经写好了高度、内边距、圆角、
//! 配色等默认样式；如果这里用 `Style::default()` 起步，控件会被抹成白板。
//!
//! 词表是封闭的（见 [`apply`] 的 match 分支），未知属性返回 `false` 交给调用方忽略；
//! 已识别属性但取值非法时 **panic**，把错误暴露在构建期而不是显示成一帧怪样式。
//!
//! token 引用写成 `@<CSS 变量名>`（`--td-` 前缀可省），例如 `bg="@bg-color-container"`。
//! 解析走 `UiTheme::tokens()` 的反查，**不维护第二套 token 词表**。

use crate::dom::{
    AlignContent, AlignItems, AlignSelf, Cursor, Display, Element, FlexDirection, FlexWrap, GridTrackSize, GridTracks,
    JustifyContent, LayoutStyle, Length, PointerEvents, PositionType, TextAlign, TextVerticalAnchor, TransitionEasing,
    VisualStyle,
};
use crate::geom::{Color, Corners, Edges, Size};
use crate::widget::{Ctx, TokenValue, UiTheme};

/// 把 XML 里的样式属性合并进节点当前样式（有改动才写一次）。
///
/// 自定义标签在控件自己的 `build` 里调用它：此时节点归属自己，可以直接写。
pub fn apply_attrs(cx: &mut Ctx<'_>, node: Element, attrs: &[(String, String)]) {
    apply(cx, node, attrs);
}

/// 把 XML 里的样式属性合并进节点当前样式（有改动才写一次）。
///
/// 布局与视觉分开取、分开写：XML 属性本来就是按通道归类的，合并后各走一条通道。
pub(crate) fn apply(cx: &mut Ctx<'_>, node: Element, attrs: &[(String, String)]) {
    let Some((mut layout, mut visual)) = cx.node(node).map(|n| (*n.layout_style(), n.visual().clone())) else {
        return;
    };
    let mut touched = false;
    for (name, value) in attrs {
        if apply_one(&mut layout, &mut visual, cx.theme(), name, value) {
            touched = true;
        }
    }
    if touched {
        // 不再强制 transition_duration = 0.0。
        // store::set_visual 的 should_transition 三重条件已经兜底：apply 写时 old transition=0，
        // 即使用户显式写了 transition-duration="0.2"，条件 1 (old > 0) 不满足，不会产生过渡。
        // 后续控件 sync 写视觉时 old transition 就是用户声明的值，条件满足 → 正确触发过渡。
        cx.set_layout(node, layout);
        cx.set_visual(node, visual);
    }
}

/// 按 CSS 变量名解析主题 token（`bg-color-container` 等价于 `--td-bg-color-container`）。
pub(crate) fn token_value(theme: &UiTheme, name: &str) -> TokenValue {
    let css = if name.starts_with("--td-") {
        name.to_owned()
    } else {
        format!("--td-{name}")
    };
    theme
        .tokens()
        .iter()
        .find(|(token, _)| token.name() == css)
        .map(|(_, value)| value)
        .unwrap_or_else(|| panic!("主题里没有 token \"{css}\"（XML 中写作 @{name}）"))
}

/// 单个属性 → 样式字段；不是样式属性返回 `false`。
fn apply_one(layout: &mut LayoutStyle, visual: &mut VisualStyle, theme: &UiTheme, name: &str, raw: &str) -> bool {
    let value = raw.trim();
    match name {
        "width" => {
            layout.width = length(value, name);
            // 显式宽度优先于控件给的默认最小宽度（如 <Input> 的 180px）。
            layout.min_width = Length::Auto;
        }
        "height" => layout.height = length(value, name),
        "min-width" => layout.min_width = length(value, name),
        "min-height" => layout.min_height = length(value, name),
        "max-width" => layout.max_width = length(value, name),
        "max-height" => layout.max_height = length(value, name),
        // 只对主树根生效：让根撑满视口，子项用 `grow` 分剩余空间。
        "fill" => {
            layout.fill_viewport = match value {
                "viewport" | "true" => true,
                "none" | "false" => false,
                _ => panic!("fill=\"{value}\" 只支持 viewport / none"),
            }
        }
        "basis" => layout.flex_basis = length(value, name),
        "padding" => layout.padding = edges(value, name),
        "margin" => layout.margin = edges(value, name),
        "border" => layout.border = edges(value, name),
        "inset" => layout.inset = edges(value, name),
        "gap" => {
            let values = numbers(value, name);
            layout.gap = match values.len() {
                1 => Size::new(values[0], values[0]),
                2 => Size::new(values[0], values[1]),
                _ => panic!("样式属性 gap=\"{value}\" 需要 1 或 2 个数字"),
            };
        }
        "columns" => layout.grid_columns = GridTracks::new(&tracks(value, name)),
        "span" => {
            let values: Vec<&str> = value.split(['x', 'X']).collect();
            let columns = values
                .first()
                .map(|part| part.trim().parse::<u16>())
                .and_then(Result::ok)
                .unwrap_or_else(|| panic!("样式属性 span=\"{value}\" 的列数需要正整数"));
            let rows = if values.len() == 1 {
                1
            } else {
                values[1]
                    .trim()
                    .parse::<u16>()
                    .unwrap_or_else(|_| panic!("样式属性 span=\"{value}\" 的行数需要正整数"))
            };
            layout.grid_item.column_span = columns.max(1);
            layout.grid_item.row_span = rows.max(1);
        }
        "grow" => layout.flex_grow = number(value, name),
        "shrink" => layout.flex_shrink = number(value, name),
        "direction" => layout.direction = direction(value),
        "wrap" => layout.wrap = wrap(value),
        "align" => layout.align_items = align_items(value),
        "align-self" => layout.align_self = align_self(value),
        "align-content" => layout.align_content = align_content(value),
        "justify" => layout.justify_content = justify(value),
        "position" => layout.position = position(value),
        "display" => {
            layout.display = match value {
                "flex" => Display::Flex,
                "grid" => Display::Grid,
                "none" => Display::None,
                _ => panic!("display=\"{value}\" 只支持 flex / grid / none"),
            };
        }
        "bg" => visual.background = color(value, theme, name),
        "border-color" => visual.border_color = color(value, theme, name),
        "color" => {
            visual.color = color(value, theme, name);
            // Text 控件默认开启"跟随父级颜色"，显式写色时必须关掉，否则写了个寂寞。
            visual.inherit_color = false;
        }
        "border-dash" => {
            visual.border_dash = if value == "none" {
                None
            } else {
                Some(number(value, name))
            };
        }
        "radius" => visual.corner_radius = corners(value, theme),
        "opacity" => visual.opacity = number(value, name),
        "z-index" => visual.z_index = number(value, name) as i32,
        "shadow" => {
            visual.shadow = if value == "none" {
                None
            } else {
                match token(theme, value, name) {
                    TokenValue::Shadow(spec) => Some(spec),
                    other => panic!("shadow=\"{value}\" 需要阴影 token，实际是 {other:?}"),
                }
            };
        }
        "cursor" => visual.cursor = cursor(value),
        "pointer" => {
            visual.pointer_events = match value {
                "auto" => PointerEvents::Auto,
                "none" => PointerEvents::None,
                _ => panic!("pointer=\"{value}\" 只支持 auto / none"),
            };
        }
        "text-align" => {
            visual.text_align = match value {
                "start" => TextAlign::Start,
                "center" => TextAlign::Center,
                _ => panic!("text-align=\"{value}\" 只支持 start / center"),
            };
        }
        "anchor" => {
            visual.text_vertical_anchor = match value {
                "box" => TextVerticalAnchor::Box,
                "cap" => TextVerticalAnchor::Cap,
                _ => panic!("anchor=\"{value}\" 只支持 box / cap"),
            };
        }
        "transition-duration" => visual.transition_duration = number(value, name),
        "transition-easing" => visual.transition_easing = easing(value),
        // 简写：`transition="0.2 ease-out"` → duration + easing（顺序 dur→easing，easing 可省）
        "transition" => {
            let mut parts = value.split_whitespace();
            let dur = parts
                .next()
                .unwrap_or_else(|| panic!("transition=\"{value}\" 需要 duration（如 \"0.2 ease-out\"）"));
            visual.transition_duration = number(dur, name);
            if let Some(ease) = parts.next() {
                visual.transition_easing = easing(ease);
            }
        }
        _ => return false,
    }
    true
}

fn number(value: &str, name: &str) -> f64 {
    value
        .parse::<f64>()
        .unwrap_or_else(|_| panic!("样式属性 {name}=\"{value}\" 需要一个数字"))
}

fn numbers(value: &str, name: &str) -> Vec<f64> {
    value.split_whitespace().map(|part| number(part, name)).collect()
}

fn length(value: &str, name: &str) -> Length {
    if value == "auto" {
        Length::Auto
    } else {
        Length::px(number(value, name))
    }
}

/// `columns="78 1fr auto"` → Grid 列轨道；支持可选的 `px` 后缀。
fn tracks(value: &str, name: &str) -> Vec<GridTrackSize> {
    let out: Vec<GridTrackSize> = value
        .split_whitespace()
        .map(|part| {
            if part == "auto" {
                GridTrackSize::Auto
            } else if let Some(weight) = part.strip_suffix("fr") {
                GridTrackSize::Fr(number(weight, name))
            } else {
                let px = part.strip_suffix("px").unwrap_or(part);
                GridTrackSize::Px(number(px, name))
            }
        })
        .collect();
    assert!(!out.is_empty(), "样式属性 {name}=\"{value}\" 至少要有一条轨道");
    assert!(
        out.len() <= GridTracks::MAX,
        "样式属性 {name} 最多 {} 条轨道",
        GridTracks::MAX
    );
    out
}

fn edges(value: &str, name: &str) -> Edges {
    let values = numbers(value, name);
    match values.len() {
        1 => Edges::all(values[0]),
        2 => Edges::symmetric(values[0], values[1]),
        3 => Edges::new(values[0], values[1], values[2], values[1]),
        4 => Edges::new(values[0], values[1], values[2], values[3]),
        _ => panic!("样式属性 {name}=\"{value}\" 需要 1..=4 个数字"),
    }
}

fn corners(value: &str, theme: &UiTheme) -> Corners {
    if value.starts_with('@') {
        return match token(theme, value, "radius") {
            TokenValue::Px(px) => Corners::all(px),
            other => panic!("radius=\"{value}\" 需要尺寸 token，实际是 {other:?}"),
        };
    }
    let values = numbers(value, "radius");
    match values.len() {
        1 => Corners::all(values[0]),
        4 => Corners::new(values[0], values[1], values[2], values[3]),
        _ => panic!("radius=\"{value}\" 需要 1 或 4 个数字"),
    }
}

fn token(theme: &UiTheme, value: &str, name: &str) -> TokenValue {
    let Some(token) = value.strip_prefix('@') else {
        panic!("样式属性 {name}=\"{value}\" 需要 @<token> 形式")
    };
    token_value(theme, token)
}

fn color(value: &str, theme: &UiTheme, name: &str) -> Color {
    if value.starts_with('@') {
        return match token(theme, value, name) {
            TokenValue::Color(color) => color,
            other => panic!("{name}=\"{value}\" 需要颜色 token，实际是 {other:?}"),
        };
    }
    if value.eq_ignore_ascii_case("transparent") {
        return Color::TRANSPARENT;
    }
    Color::from_hex(value).unwrap_or_else(|| panic!("{name}=\"{value}\" 需要 #rgb / #rrggbb / @token / transparent"))
}

fn direction(value: &str) -> FlexDirection {
    match value {
        "row" => FlexDirection::Row,
        "row-reverse" => FlexDirection::RowReverse,
        "column" => FlexDirection::Column,
        "column-reverse" => FlexDirection::ColumnReverse,
        _ => panic!("direction=\"{value}\" 非法"),
    }
}

fn wrap(value: &str) -> FlexWrap {
    match value {
        "nowrap" => FlexWrap::NoWrap,
        "wrap" => FlexWrap::Wrap,
        "wrap-reverse" => FlexWrap::WrapReverse,
        _ => panic!("wrap=\"{value}\" 非法"),
    }
}

fn align_items(value: &str) -> AlignItems {
    match value {
        "auto" => AlignItems::Auto,
        "start" => AlignItems::Start,
        "end" => AlignItems::End,
        "center" => AlignItems::Center,
        "stretch" => AlignItems::Stretch,
        "baseline" => AlignItems::Baseline,
        _ => panic!("align=\"{value}\" 非法"),
    }
}

fn align_self(value: &str) -> AlignSelf {
    match value {
        "auto" => AlignSelf::Auto,
        "start" => AlignSelf::Start,
        "end" => AlignSelf::End,
        "center" => AlignSelf::Center,
        "stretch" => AlignSelf::Stretch,
        _ => panic!("align-self=\"{value}\" 非法"),
    }
}

fn align_content(value: &str) -> AlignContent {
    match value {
        "auto" => AlignContent::Auto,
        "start" => AlignContent::Start,
        "end" => AlignContent::End,
        "center" => AlignContent::Center,
        "stretch" => AlignContent::Stretch,
        "space-between" => AlignContent::SpaceBetween,
        "space-around" => AlignContent::SpaceAround,
        "baseline" => AlignContent::Baseline,
        _ => panic!("align-content=\"{value}\" 非法"),
    }
}

fn justify(value: &str) -> JustifyContent {
    match value {
        "start" => JustifyContent::Start,
        "end" => JustifyContent::End,
        "center" => JustifyContent::Center,
        "space-between" => JustifyContent::SpaceBetween,
        "space-around" => JustifyContent::SpaceAround,
        "space-evenly" => JustifyContent::SpaceEvenly,
        _ => panic!("justify=\"{value}\" 非法"),
    }
}

fn position(value: &str) -> PositionType {
    match value {
        "relative" => PositionType::Relative,
        "absolute" => PositionType::Absolute,
        _ => panic!("position=\"{value}\" 非法"),
    }
}

fn cursor(value: &str) -> Cursor {
    match value {
        "default" => Cursor::Default,
        "pointer" => Cursor::Pointer,
        "text" => Cursor::Text,
        "move" => Cursor::Move,
        "not-allowed" => Cursor::NotAllowed,
        "resize-horizontal" => Cursor::ResizeHorizontal,
        "resize-vertical" => Cursor::ResizeVertical,
        "grab" => Cursor::Grab,
        _ => panic!("cursor=\"{value}\" 非法"),
    }
}

fn easing(value: &str) -> TransitionEasing {
    match value {
        "linear" => TransitionEasing::Linear,
        "ease-in" => TransitionEasing::EaseIn,
        "ease-out" => TransitionEasing::EaseOut,
        "ease-in-out" => TransitionEasing::EaseInOut,
        _ => panic!("transition-easing=\"{value}\" 非法，只支持 linear / ease-in / ease-out / ease-in-out"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_shorthands_follow_css_order() {
        assert_eq!(edges("8", "padding"), Edges::all(8.0));
        assert_eq!(edges("4 8", "padding"), Edges::symmetric(4.0, 8.0));
        assert_eq!(edges("1 2 3", "padding"), Edges::new(1.0, 2.0, 3.0, 2.0));
        assert_eq!(edges("1 2 3 4", "padding"), Edges::new(1.0, 2.0, 3.0, 4.0));
    }

    #[test]
    fn gap_accepts_one_or_two_values() {
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        assert!(apply_one(&mut layout, &mut visual, &UiTheme::light(), "gap", "12"));
        assert_eq!(layout.gap, Size::new(12.0, 12.0));
        assert!(apply_one(&mut layout, &mut visual, &UiTheme::light(), "gap", "4 8"));
        assert_eq!(layout.gap, Size::new(4.0, 8.0));
    }

    #[test]
    fn unknown_attribute_is_not_a_style_attribute() {
        let mut layout = LayoutStyle::default();
        let mut visual = VisualStyle::default();
        assert!(!apply_one(&mut layout, &mut visual, &UiTheme::light(), "label", "确定"));
    }
}
