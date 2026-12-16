//! 实体表 → `crate::render::Scene`（DESIGN §5.5 / §11）。
//!
//! 每帧全量重建场景，但**只把与本轮重画区域相交的图元**放进去：剔除是局部重放
//! 成立的前提。判据与 `render_scene_region` 收到的是同一个矩形。
//!
//! 绘制集：背景 / 圆角 / 边框、Text（复用测量排版）、TextInput（占位、选区、
//! IME 组合串与下划线、聚焦光标、内容盒 clip）、ScrollView（视口 clip 与滚动条）。

use std::sync::Arc;

use crate::render::{
    Clip, CornerRadii, Element as Draw, Fill, FillStrokeStyle, Filter, Layer, LineCap, LineJoin, Scene, SceneImage,
    SceneNode, Stroke,
};
use crate::text::{RichSpan, TextBaseline, TextLayout, layout_text};

use crate::dom::scrollbar::metrics;
use crate::dom::slider::thumb_center;
use crate::dom::{
    Display, Dom, Element, FontSpec, Icon, InputState, NodeData, PlaceholderKey, PrimitiveState, ShadowSpec, TextAlign,
    TextState, TextVerticalAnchor,
};
use crate::geom::{Affine, Color, Corners, Edges, Point, Rect, Size, intersects};

/// 遮罩在每个浮层 Layer 内排在所有内容之前（Layer 内按 `z_index` 升序绘制）。
const MASK_Z_INDEX: i32 = -1;

/// 一次场景构建的结果。
pub struct BuiltScene {
    /// 待光栅化的场景。
    pub scene: Scene,
    /// 实际放入的场景节点数。
    pub drawn: usize,
}

/// 插入符相位：`target` 是当前焦点实体，`visible` 是闪烁的亮相。
///
/// 插入符是**渲染期叠加**，不进实体状态（决策 R4）：写树会触发样式比较与整节点重画，
/// 而闪烁只需要一条细线大小的损伤。判定与绘制都在这一层，运行时只提供相位。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CaretPhase {
    /// 焦点实体（`None` 表示没有焦点，不画光标）。
    pub target: Option<Element>,
    /// 本轮是否处于"亮"相。
    pub visible: bool,
}

impl CaretPhase {
    /// 某个实体这一轮要不要画光标。
    fn shows_caret(self, id: Element) -> bool {
        self.visible && self.target == Some(id)
    }
}

/// 构建整窗场景。
///
/// `viewport` 是**逻辑**尺寸，`scene.scale = scale` 让 `visual` 的 fit 退化为纯缩放。
/// `cull` 是本轮重画区域（逻辑坐标），与区域光栅化同源。
#[must_use]
pub fn build_scene(store: &Dom, viewport: Size, scale: f64, cull: Option<Rect>, caret: CaretPhase) -> BuiltScene {
    let mut scene = Scene::new(viewport.width, viewport.height);
    scene.scale = scale;

    let root = store.root();
    if let Some(node) = store.get(root) {
        let visual = &node.style().visual;
        if visual.background.a > 0 {
            scene.background = visual.background;
        }
    }

    let mut built = BuiltScene { scene, drawn: 0 };
    // 根节点的颜色作为继承链的起点（通常是默认黑，可被根声明覆盖）
    let root_color = store
        .get(root)
        .map(|node| node.style().visual.color)
        .unwrap_or(Color::BLACK);
    for child in store.children(root) {
        if let Some(node) = build_node(store, *child, cull, caret, root_color, false, &mut built.drawn) {
            built.scene.push_node(node);
        }
    }

    // 浮层必须进独立 Layer：`z_index` 只在同级生效，主树里一个 z=99 的节点
    // 不该盖住对话框。Layer 在默认节点之后整层绘制，天然解决跨容器的层级。
    // 遮罩不进 DOM，只是每个 Layer 的第一块整窗矩形（剔除口径与内容同源）。
    let full = crate::geom::rect(0.0, 0.0, viewport.width, viewport.height);
    for entry in store.overlays() {
        let mut layer = Layer::new(format!("overlay-{:?}", entry.root));
        if let Some(mask) = entry.spec.mask
            && mask.a > 0
            && cull.is_none_or(|area| intersects(full, area))
        {
            let mut veil = filled(full, mask);
            veil.z_index = MASK_Z_INDEX;
            layer.push_node(veil);
            built.drawn += 1;
        }
        if let Some(mut node) = build_node(store, entry.root, cull, caret, root_color, false, &mut built.drawn) {
            node.z_index = node.z_index.max(0);
            layer.push_node(node);
        }
        built.scene.push_layer(layer);
    }
    built
}

/// 声明层的适配枚举 → 渲染 IR 的 `object-fit`（两层各自定义，避免 dom 依赖 render）。
fn image_fit(fit: crate::dom::ImageFit) -> crate::render::ObjectFit {
    use crate::dom::ImageFit;
    use crate::render::ObjectFit;
    match fit {
        ImageFit::Contain => ObjectFit::Contain,
        ImageFit::Cover => ObjectFit::Cover,
        ImageFit::Fill => ObjectFit::Fill,
        ImageFit::None => ObjectFit::None,
        ImageFit::Tile => ObjectFit::Tile,
    }
}

/// 声明层的缩放质量 → 渲染 IR 的 `ImageQuality`。
fn image_quality(quality: crate::dom::ImageQuality) -> crate::render::ImageQuality {
    use crate::dom::ImageQuality as DeclQuality;
    use crate::render::ImageQuality;
    match quality {
        DeclQuality::Nearest => ImageQuality::Nearest,
        DeclQuality::Bilinear => ImageQuality::Bilinear,
        DeclQuality::Bicubic => ImageQuality::Bicubic,
    }
}

fn build_node(
    store: &Dom,
    id: Element,
    cull: Option<Rect>,
    caret: CaretPhase,
    parent_color: Color,
    // 祖先（含本节点之外）是否已有非恒等变换：有则不做剔除。
    transformed: bool,
    drawn: &mut usize,
) -> Option<SceneNode> {
    let node = store.get(id)?;
    let decl_style = node.style();
    let visual = &decl_style.visual;
    let opacity = visual.paint_opacity();
    // 文字色继承：只有显式开启的节点才改用父节点当前的颜色。
    let color = if decl_style.visual.inherit_color {
        parent_color
    } else {
        visual.color
    };
    let rect = node.layout.bounds();
    // `display: none` 与完全透明是"连子树一起隐藏"的语义，可以整体剪掉。
    if decl_style.layout.display == Display::None || opacity <= 0.0 {
        return None;
    }

    // 零面积只跳过**自绘**：绝对定位 / 溢出子节点仍然有自己的盒子，不能跟着消失。
    let has_area = rect.width() > 0.0 && rect.height() > 0.0;
    // 剔除用绘制外扩后的矩形（阴影/聚焦环可以落在布局盒之外）。
    // 变换矩阵与命中/坐标反算共用 `Style::transform_matrix`（原点 = 布局盒左上角）。
    let node_transform = decl_style.transform_matrix(Point::new(rect.min_x(), rect.min_y()));
    let subtree_transformed = transformed || node_transform.is_some();
    let paint_rect = node.data.paint_bounds(node.style(), rect);
    // 变换子树不做剔除：局部盒在窗外不代表变换后仍在窗外。
    let draw_self = has_area && (subtree_transformed || cull.is_none_or(|area| intersects(paint_rect, area)));
    // 只放本节点自己的图元；子节点与覆盖层稍后按绘制序追加。
    let mut parts: Vec<SceneNode> = Vec::new();

    if draw_self {
        if let Some(shadow) = decl_style.visual.shadow
            && shadow != ShadowSpec::NONE
        {
            let layers = shadow_nodes(rect, decl_style.visual.corner_radius, shadow);
            *drawn += layers.len();
            parts.extend(layers);
        }
        if visual.background.a > 0 {
            parts.push(SceneNode::new(shape_element(
                rect,
                decl_style.visual.corner_radius,
                FillStrokeStyle::fill(visual.background),
            )));
            *drawn += 1;
        }
        if let Some(border) = border_element(
            rect,
            decl_style.layout.border,
            decl_style.visual.corner_radius,
            visual.border_color,
        ) {
            parts.push(SceneNode::new(border));
            *drawn += 1;
        }
        // 聚焦外发光：stroke 中心线在盒子外半个线宽处，内缘正好贴住盒子。
        // 剔除已由上面的 `paint_rect`（含 `focus_ring_width` 外扩）一次性判定，
        // 这里不再写第二份"环是否相交"的公式。
        if let Some(ring) = decl_style.visual.focus_ring
            && ring.a > 0
            && decl_style.visual.focus_ring_width > 0.0
        {
            let width = decl_style.visual.focus_ring_width;
            let path = rect.inflate(width / 2.0, width / 2.0);
            parts.push(SceneNode::new(shape_element(
                path,
                decl_style.visual.corner_radius,
                FillStrokeStyle::stroke(ring, width),
            )));
            *drawn += 1;
        }
        match (&node.data, &node.state.primitive) {
            (NodeData::Text { content, font }, PrimitiveState::Text(text)) => {
                if let Some(node) = text_node(
                    content,
                    font,
                    text,
                    rect,
                    color,
                    visual.text_align,
                    visual.text_vertical_anchor,
                ) {
                    parts.push(node);
                    *drawn += 1;
                }
            }
            (
                NodeData::TextInput {
                    placeholder,
                    font,
                    multiline,
                    secure,
                    placeholder_color,
                    selection_color,
                    passive,
                    ..
                },
                PrimitiveState::TextInput(input),
            ) => {
                if !*passive {
                    let count = input_nodes(
                        &mut parts,
                        input,
                        placeholder,
                        font,
                        *placeholder_color,
                        *selection_color,
                        color,
                        rect,
                        decl_style.layout,
                        visual.text_align,
                        *multiline,
                        *secure,
                        caret.shows_caret(id),
                    );
                    *drawn += count;
                }
            }
            (NodeData::Slider(spec), PrimitiveState::Slider(slider)) => {
                *drawn += slider_nodes(&mut parts, rect, spec, slider.value, decl_style.visual.corner_radius);
            }
            (NodeData::Image { data, fit, quality }, _) => {
                if let Some(image) = SceneImage::from_rgba8(data.width, data.height, Arc::clone(&data.pixels)) {
                    let image = image
                        .with_object_fit(image_fit(*fit))
                        .with_quality(image_quality(*quality));
                    parts.push(SceneNode::new(Draw::image(image, rect)));
                    *drawn += 1;
                }
            }
            (NodeData::Icon { icon, .. }, _) => {
                parts.push(icon_node(rect, *icon, color));
                *drawn += 1;
            }
            _ => {}
        }
    }

    let mut children: Vec<SceneNode> = store
        .children(id)
        .iter()
        .filter_map(|child| build_node(store, *child, cull, caret, color, subtree_transformed, drawn))
        .collect();

    // 滚动条是覆盖层：必须画在子节点**之后**，否则内容会盖住滑块。
    let overlay = if draw_self {
        match (&node.data, &node.state.primitive) {
            (NodeData::Scroll { scrollbar, axis }, PrimitiveState::ScrollView(scroll)) => {
                match metrics(rect, node.layout.content_size, scroll.offset, *axis, scrollbar) {
                    Some(metrics) => {
                        let mut nodes = Vec::new();
                        *drawn += scrollbar_nodes(&mut nodes, &metrics, scrollbar);
                        nodes
                    }
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };

    let has_children = !children.is_empty();
    let has_overlay = !overlay.is_empty();
    parts.append(&mut children);
    parts.extend(overlay);
    let is_scroll_view = matches!(&node.data, NodeData::Scroll { .. });

    let mut node = if parts.is_empty() {
        return None;
    } else if is_scroll_view {
        // 视口 clip 必须由独立 group 承载：盖到唯一子节点身上会替换它自己的 clip
        // （输入框的内容盒裁剪、嵌套滚动的次级裁剪都会丢）。
        let mut group = SceneNode::group(parts);
        group.clip = Some(Clip::Rect(rect));
        group
    } else if !has_children && !has_overlay && parts.len() == 1 {
        // 只有"全部图元都属于本节点"时才允许塌陷；有子节点 / 覆盖层时必须保持 group，
        // 否则子节点本体会被当成父节点的替身，父属性会覆盖它自己的 z_index / opacity / transform。
        parts.remove(0)
    } else {
        SceneNode::group(parts)
    };
    node.z_index = decl_style.visual.z_index;
    node.opacity = opacity;
    if let Some(transform) = node_transform {
        node.transform = Some(transform);
    }
    Some(node)
}

/// 边框：vello 的 stroke 沿路径居中，所以路径内缩半个线宽、线宽取声明值，
/// 可见边框带正好落在 `rect.min .. rect.min + width`（不溢出布局盒）。
///
/// 溢出布局盒会同时带来两个错误：视觉上线宽翻倍，且损伤矩形（`paint_bounds`）
/// 不包含那半个线宽 → 局部重放后留下上一帧的边框像素。
fn border_element(rect: Rect, border: Edges, radii: Corners, color: Color) -> Option<Draw> {
    let width = border.top.max(border.right).max(border.bottom).max(border.left);
    if width <= 0.0 || color.a == 0 {
        return None;
    }
    let inset = width / 2.0;
    let inner = crate::geom::rect(
        rect.min_x() + inset,
        rect.min_y() + inset,
        (rect.width() - width).max(1.0),
        (rect.height() - width).max(1.0),
    );
    Some(shape_element(inner, radii, FillStrokeStyle::stroke(color, width)))
}

/// 输入框内容盒（扣掉边框与内边距）；尺寸口径与 `LayoutStyle::content_size` 同源。
fn content_box(rect: Rect, layout: &crate::dom::LayoutStyle) -> Rect {
    let size = layout.content_size(rect);
    crate::geom::rect(
        rect.min_x() + layout.border.left + layout.padding.left,
        rect.min_y() + layout.border.top + layout.padding.top,
        size.width,
        size.height,
    )
}

fn top_style(font: &FontSpec, color: Color) -> crate::text::TextStyle {
    let mut style = crate::text::to_text_style(font, color);
    style.baseline = TextBaseline::Top;
    style
}

fn filled(rect: Rect, color: Color) -> SceneNode {
    SceneNode::new(Draw::rect(rect, FillStrokeStyle::fill(color)))
}

#[allow(clippy::too_many_arguments)]
fn input_nodes(
    parts: &mut Vec<SceneNode>,
    input: &InputState,
    placeholder: &Arc<str>,
    font: &FontSpec,
    placeholder_color: Option<Color>,
    selection_color: Option<Color>,
    color: Color,
    rect: Rect,
    layout_style: &crate::dom::LayoutStyle,
    align: crate::dom::TextAlign,
    multiline: bool,
    secure: bool,
    caret_visible: bool,
) -> usize {
    let content = content_box(rect, layout_style);
    let line_height = font
        .line_height
        .unwrap_or(font.size * 1.4)
        .min(content.height())
        .max(1.0);
    let mut origin_x = content.min_x() - input.scroll;

    let mut inner = Vec::new();
    let show_placeholder = input.editor.is_empty() && !input.editor.is_composing() && !placeholder.is_empty();

    // 先把本帧要画的排版拿全：占位符走节点上的静态排版缓存，正文来自编辑器缓存。
    let placeholder_color = placeholder_color.unwrap_or_else(|| color.with_alpha(102));
    let placeholder_style = top_style(font, placeholder_color);
    let placeholder_spans =
        show_placeholder.then(|| vec![RichSpan::new(placeholder.to_string(), placeholder_style.clone())]);
    let placeholder_max_width = multiline.then(|| content.width()).filter(|width| *width > 0.0);
    let placeholder_layout: Option<Arc<TextLayout>> = if let Some(spans) = placeholder_spans.as_ref() {
        let key = PlaceholderKey {
            text: Arc::clone(placeholder),
            font: font.clone(),
            color: placeholder_color,
            max_width: placeholder_max_width,
        };
        let shape = match input.placeholder_shape(&key) {
            Some(shape) => shape,
            None => {
                let layout = layout_text(spans, placeholder_max_width);
                input.set_placeholder_shape(key, layout.clone());
                layout
            }
        };
        Some(
            shape
                .downcast::<TextLayout>()
                .expect("占位符排版缓存的载荷必须是 TextLayout"),
        )
    } else {
        None
    };
    let value_layout = (!show_placeholder).then(|| input.editor.layout());

    // 垂直方向按**真实排版高度**居中：不能用 `font.line_height` 猜——编辑器与静态测量
    // 的行高来源不同，猜错就是"文字整体偏上、光标也不在中间"。多行从内容盒顶部开始。
    let text_height = placeholder_layout
        .as_ref()
        .map(|layout| layout.height)
        .or_else(|| value_layout.as_ref().map(|layout| layout.height))
        .filter(|height| *height > 0.0)
        .unwrap_or(line_height);
    let origin_y = if multiline {
        content.min_y()
    } else {
        content.min_y() + ((content.height() - text_height) / 2.0).max(0.0)
    };
    // 单行输入框的水平对齐：与 caret / 选区共用同一个 origin_x，不会出现"字居中、光标贴左"。
    if !multiline
        && align == crate::dom::TextAlign::Center
        && let Some(layout) = value_layout.as_ref().or(placeholder_layout.as_ref())
    {
        origin_x += ((content.width() - layout.width) / 2.0).max(0.0);
    }

    if let (Some(spans), Some(layout)) = (placeholder_spans, placeholder_layout) {
        // 占位文本不是编辑器内容：单独排版，沿用静态文本路径。
        inner.push(SceneNode::new(Draw::Text {
            spans,
            position: Point::new(origin_x, origin_y),
            style: placeholder_style,
            layout: Some(layout),
            color: Some(placeholder_color),
        }));
    } else if let Some(layout) = value_layout {
        // 正文 + 组合串都由编辑器的同一份 parley 布局驱动：选区 / 光标几何与字形同源。
        // 颜色在绘制边界注入，排版载荷保持纯几何（可与其他持有者共享同一个 `Arc`）。
        let style = top_style(font, color);
        if secure {
            // 掩码只替换可见字形：排版载荷仍来自原文，所以选区、光标、IME 组合区
            // 与真实文本逐字节对齐；这里按每个可见簇画一个圆点。
            inner.extend(mask_nodes(&layout, origin_x, origin_y, font.size, color));
        } else {
            let spans = vec![RichSpan::new(input.editor.text(), style.clone())];
            inner.push(SceneNode::new(Draw::Text {
                spans,
                position: Point::new(origin_x, origin_y),
                style: style.clone(),
                layout: Some(layout),
                color: Some(color),
            }));
        }

        // 选区矩形（组合期选区由输入法接管，跳过）。
        if !input.editor.is_composing() {
            for r in input.editor.selection_rects() {
                let x0 = (origin_x + r.x0).max(content.min_x());
                let x1 = (origin_x + r.x1).min(content.max_x());
                let y0 = origin_y + r.y0;
                let h = if r.y1 > r.y0 { r.y1 - r.y0 } else { line_height };
                if x1 > x0 {
                    inner.push(filled(
                        crate::geom::rect(x0, y0, x1 - x0, h),
                        selection_color.unwrap_or_else(|| color.with_alpha(72)),
                    ));
                }
            }
        }

        // 组合串下划线：vello 后端不消费 TextStyle::underline，按 IME 区域自画一条矩形。
        if input.editor.is_composing() {
            let area = input.editor.ime_area();
            let x0 = origin_x + area.x0;
            let x1 = origin_x + area.x1;
            let y = origin_y + (area.y1 - 1.0).max(area.y0);
            inner.push(filled(crate::geom::rect(x0, y, (x1 - x0).max(1.0), 1.0), color));
        }
    }

    // 插入符：可见性 = 渲染层闪烁相位（组合期常亮）× parley 的 `is_cursor_visible`
    // （IME 在没给出组合光标位置时会要求隐藏）。几何直接采用 `cursor_geometry` 返回的
    // 盒子：`x0` 是插入点、`x1 - x0` 是光标宽度、`y0..y1` 是行盒；坐标系是布局空间，
    // 所以要加上内容盒原点（其中已经包含 `-scroll`）再裁到内容盒内。
    let caret_wanted = caret_visible || input.editor.is_composing();
    if caret_wanted
        && input.editor.cursor_visible()
        && let Some(r) = input.editor.caret_rect()
    {
        let width = (r.x1 - r.x0).max(1.0);
        let x = (origin_x + r.x0).clamp(content.min_x(), (content.max_x() - width).max(content.min_x()));
        let top = (origin_y + r.y0).max(content.min_y());
        let bottom = (origin_y + r.y1).min(content.max_y());
        if bottom > top {
            inner.push(filled(crate::geom::rect(x, top, width, bottom - top), color));
        }
    }

    let count = inner.len();
    let mut group = SceneNode::group(inner);
    group.clip = Some(Clip::Rect(content));
    parts.push(group);
    count
}

/// 密码框的可见掩码：按每个**字素簇**画一个圆点。
///
/// 用 `Glyph::cluster` 去重（连字／组合字符会共享簇）；几何全部取自原文排版，
/// 因此圆点与插入符、选区共用同一套坐标，不另立一份"掩码文本"的真相。
fn mask_nodes(layout: &crate::text::TextLayout, x: f64, y: f64, font_size: f64, color: Color) -> Vec<SceneNode> {
    let radius = (font_size * 0.18).max(1.5);
    let mut out = Vec::new();
    for line in &layout.lines {
        let line_y = y + line.bounds.y0;
        for run in &line.runs {
            let mut seen = std::collections::HashSet::new();
            for glyph in &run.glyphs {
                if !seen.insert(glyph.cluster) {
                    continue;
                }
                let center = Point::new(
                    x + line.bounds.x0 + glyph.x as f64 + glyph.advance as f64 / 2.0,
                    line_y + run.baseline_y as f64 - line.metrics.cap_height as f64 / 2.0,
                );
                out.push(SceneNode::new(Draw::circle(
                    center,
                    radius,
                    FillStrokeStyle::fill(color),
                )));
            }
        }
    }
    out
}

/// 滑块图元：已填充段 + 圆形把手。
///
/// 轨道就是节点盒子本身（底色由背景绘制），填充段覆盖到把手中心；
/// 把手直径 `thumb_size` 居中，可以比轨道高（常见滑块的观感）。
fn slider_nodes(
    parts: &mut Vec<SceneNode>,
    rect: Rect,
    spec: &crate::dom::SliderSpec,
    value: f64,
    radii: Corners,
) -> usize {
    let center_x = thumb_center(rect, spec, value);
    let mut count = 0;

    let filled_width = (center_x - rect.min_x()).max(0.0);
    if spec.fill_color.a > 0 && filled_width > 0.0 {
        parts.push(SceneNode::new(shape_element(
            crate::geom::rect(rect.min_x(), rect.min_y(), filled_width, rect.height()),
            radii,
            FillStrokeStyle::fill(spec.fill_color),
        )));
        count += 1;
    }

    let thumb = crate::geom::rect(
        center_x - spec.thumb_size / 2.0,
        rect.min_y() + (rect.height() - spec.thumb_size) / 2.0,
        spec.thumb_size,
        spec.thumb_size,
    );
    let thumb_style = FillStrokeStyle {
        fill: Some(Fill::Solid(spec.thumb_color)),
        stroke: (spec.thumb_border_width > 0.0).then_some(Stroke {
            color: spec.fill_color,
            width: spec.thumb_border_width,
            ..Stroke::default()
        }),
    };
    parts.push(SceneNode::new(shape_element(
        thumb,
        Corners::all(spec.thumb_size / 2.0),
        thumb_style,
    )));
    count + 1
}

/// 多层 `box-shadow`：每层画成按 spread 外扩、按 offset 平移的模糊圆角块。
///
/// CSS 中先列出的阴影在上层；场景节点按绘制顺序排列，所以这里逆序 push。
fn shadow_nodes(rect: Rect, radii: Corners, shadow: ShadowSpec) -> Vec<SceneNode> {
    let mut out = Vec::with_capacity(shadow.layers().len());
    for layer in shadow.layers().iter().rev() {
        if layer.color.a == 0 {
            continue;
        }
        let spread = layer.spread;
        let shadow_rect = Rect::new(
            rect.min_x() - spread + layer.dx,
            rect.min_y() - spread + layer.dy,
            rect.max_x() + spread + layer.dx,
            rect.max_y() + spread + layer.dy,
        );
        if shadow_rect.width() <= 0.0 || shadow_rect.height() <= 0.0 {
            continue;
        }
        let shadow_radii = Corners::new(
            (radii.top_left + spread).max(0.0),
            (radii.top_right + spread).max(0.0),
            (radii.bottom_right + spread).max(0.0),
            (radii.bottom_left + spread).max(0.0),
        );
        let mut node = SceneNode::new(shape_element(
            shadow_rect,
            shadow_radii,
            FillStrokeStyle::fill(layer.color),
        ));
        if layer.blur > 0.0 {
            node.filter = Some(Filter::blur(layer.blur / 2.0));
        }
        out.push(node);
    }
    out
}

/// 矢量图标：把归一化路径等比映射到布局盒中心，并按同一比例缩放描边。
///
/// 路径保持 `0..1` 归一化坐标并由 `Arc` 共享；缩放 / 平移写在节点 `transform` 上。
/// vello 先在局部空间展开描边再应用变换，所以 `stroke_width` 不乘 `side` 也会得到
/// 相同线宽；填充型路径在 `dom::icon` 解析期已闭合，这里用 `closed = false` 直接填充，
/// 每帧不再复制任何 `BezPath`。
fn icon_node(rect: Rect, icon: Icon, color: Color) -> SceneNode {
    let geometry = icon.geometry();
    let side = rect.width().min(rect.height());
    let origin = Point::new(
        rect.min_x() + (rect.width() - side) / 2.0,
        rect.min_y() + (rect.height() - side) / 2.0,
    );

    let style = if geometry.filled {
        FillStrokeStyle::fill(color)
    } else {
        FillStrokeStyle {
            fill: None,
            stroke: Some(Stroke {
                color,
                width: geometry.stroke_width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            }),
        }
    };
    let mut node = SceneNode::new(Draw::Path {
        path: Arc::clone(&geometry.path),
        style,
        closed: false,
    });
    node.transform = Some(Affine::new([side, 0.0, 0.0, side, origin.x, origin.y]));
    node
}

/// 滚动条图元：几何完全来自 [`ScrollbarMetrics`]，与命中、拖动同源。
fn scrollbar_nodes(
    parts: &mut Vec<SceneNode>,
    metrics: &crate::dom::scrollbar::ScrollbarMetrics,
    config: &crate::dom::ScrollbarDecl,
) -> usize {
    let mut count = 0;
    if let Some(color) = config.track_color {
        parts.push(filled(metrics.track, color));
        count += 1;
    }
    parts.push(filled(
        metrics.thumb,
        config.thumb_color.unwrap_or(Color::new(160, 160, 160, 255)),
    ));
    count + 1
}

/// 复用测量阶段的排版结果。
///
/// 载荷缺失或类型不符意味着“测量 → 写回 → 绘制”的链路断了：绘制期重新排版会掩盖
/// 上游 bug，还会让盒子与字形不一致。debug 下直接报出来，release 下跳过该文本。
fn text_node(
    content: &Arc<str>,
    font: &FontSpec,
    text: &TextState,
    rect: Rect,
    color: Color,
    align: TextAlign,
    vertical: TextVerticalAnchor,
) -> Option<SceneNode> {
    let style = top_style(font, color);
    let Some(layout) = text.shape.clone().and_then(|shape| shape.downcast::<TextLayout>().ok()) else {
        debug_assert!(false, "文本排版载荷缺失：布局写回链路断开");
        return None;
    };

    // 排版载荷只承载几何：有效色（含继承）走 `Draw::Text::color`，由后端在绘制期采用。
    // 这里**不**改写 `layout`——它与测量缓存共享同一个 `Arc`，`make_mut` 会为了一个颜色
    // 字段深拷贝整份 `lines/runs/glyphs`（阶段 13c）。
    // 内容本来就是 `Arc<str>`：克隆句柄（原子加一），不复制字符串。
    let spans = vec![RichSpan::new(Arc::clone(content), style.clone())];
    let mut position = Point::new(rect.min_x(), rect.min_y());
    if align == TextAlign::Center && layout.width > 0.0 {
        position.x += ((rect.width() - layout.width) / 2.0).max(0.0);
    }
    if vertical == TextVerticalAnchor::Cap {
        // cap 盒坐标相对排版原点，绘制原点就是 position：把它的中心搬到节点盒中心。
        // cap_height 是字体级常量，因此同一行高下不同文案不会上下跳。
        position.y = rect.center().y - layout.cap_bounds().center().y;
    }
    Some(SceneNode::new(Draw::Text {
        spans,
        position,
        style,
        layout: Some(layout),
        color: Some(color),
    }))
}

fn shape_element(rect: Rect, radii: Corners, style: FillStrokeStyle) -> Draw {
    let radii = radii.normalized(Size::new(rect.width(), rect.height()));
    if radii == Corners::ZERO {
        return Draw::rect(rect, style);
    }
    Draw::RoundedRect {
        rect,
        radii: CornerRadii::new(radii.top_left, radii.top_right, radii.bottom_right, radii.bottom_left),
        style,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::PathEl;
    use crate::render::NodeKind;

    #[test]
    fn icon_node_shares_the_normalized_path_and_scales_via_transform() {
        let rect = crate::geom::rect(10.0, 20.0, 24.0, 24.0);
        let node = icon_node(rect, Icon::Close, Color::BLACK);
        let NodeKind::Draw(Draw::Path { path, closed, .. }) = &node.kind else {
            panic!("图标必须是路径图元");
        };
        assert!(
            Arc::ptr_eq(path, &Icon::Close.geometry().path),
            "图标路径必须共享缓存，不能每帧克隆 BezPath"
        );
        assert!(!*closed, "描边图标不应在绘制期闭合路径");

        let transform = node.transform.expect("缩放 / 平移必须走节点变换");
        let top_left = transform * Point::new(0.0, 0.0);
        assert_eq!((top_left.x, top_left.y), (10.0, 20.0));
        let bottom_right = transform * Point::new(1.0, 1.0);
        assert_eq!((bottom_right.x, bottom_right.y), (34.0, 44.0));
    }

    #[test]
    fn filled_icon_is_preclosed_so_the_backend_never_copies_it() {
        let rect = crate::geom::rect(0.0, 0.0, 16.0, 16.0);
        let node = icon_node(rect, Icon::named("add-circle-filled"), Color::BLACK);
        let NodeKind::Draw(Draw::Path { path, closed, style }) = &node.kind else {
            panic!("图标必须是路径图元");
        };
        assert!(!*closed, "填充型已在解析期闭合");
        assert!(style.fill.is_some(), "填充型图标必须走 fill");
        assert!(matches!(path.elements().last(), Some(&PathEl::ClosePath)));
    }
}
