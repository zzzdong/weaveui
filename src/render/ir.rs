//! Declarative scene-graph IR.
//!
//! Design principles (see the crate-level docs):
//! - `z_index` and [`Affine`] are promoted to [`SceneNode`] fields rather than carried
//!   by every primitive. Likewise, `opacity` / `name` / `visible` are node (or whole-subtree)
//!   attributes.
//! - The [`Element`] enum only describes geometry and style; adding a new primitive variant
//!   does not affect layering / transform logic.
//! - Node-level `opacity` applies to the whole subtree (composed level-by-level during Group
//!   recursion); when `visible = false`, the whole subtree is skipped.
//! - Layers: a [`Scene`] may carry an ordered set of [`Layer`] (bottom to top). A layer controls
//!   `visible` / `opacity` / `transform` for the whole layer, while nodes inside are stably
//!   sorted by `z_index`; `Scene::nodes` is kept as the "default layer" (bottom-most) for
//!   backward compatibility.
//! - [`Element::Text`] expresses text via styled spans ([`crate::text::RichSpan`]) and may carry
//!   a pre-laid-out [`crate::text::TextLayout`]; plain text is derived by concatenating `spans`,
//!   keeping all backends consistent.
//! - Unified ordering helper: [`SceneNode::ordered`] iterates nodes in stable ascending `z_index`
//!   order (preserving insertion order within the same level), and [`Scene::iter_ordered`] is a
//!   convenience entry for the top-level collection; rendering and callers share the same
//!   traversal logic.
//! - Container vs. drawing content is modelled by [`NodeKind`]: a node either **draws** a leaf
//!   primitive ([`Element`]: geometry + style only) or is a **container** holding child nodes
//!   ([`NodeKind::Group`]). Use [`SceneNode::is_group`] / [`SceneNode::children`] /
//!   [`SceneNode::children_mut`] / [`SceneNode::element`] (and [`SceneNode::visit`] /
//!   [`SceneNode::visit_mut`]) instead of matching the kind directly, so rendering / bounds /
//!   effects / hit-testing share one recursion over the tree. [`Scene::root_lists`] /
//!   [`Scene::root_lists_mut`] likewise unify "default nodes + layers" for root-level traversals.

use crate::geom::{Affine, Color, Point, Rect, Vec2};
use crate::render::Renderer;
use crate::text::{RichSpan, TextLayout, layout_text};
use kurbo::BezPath;
use std::sync::Arc;

// 子模块只承载**内聚的一组纯值类型**，路径对外保持不变（`render::ir::X` 仍然有效）。
mod clip;
mod image;
mod paint;

pub use clip::{Clip, Filter, Mask};
pub use image::{ImageQuality, ObjectFit, SceneImage};
pub use paint::*;

/// Typeset `spans` for [`Element::Text`], or `None` when there is nothing to lay out.
///
/// Returns `None` (rather than an empty layout) for empty spans / empty text, so a text element
/// that draws nothing does not pay for an allocation.
fn prelayout(spans: &[RichSpan], max_width: Option<f64>) -> Option<Arc<TextLayout>> {
    if spans.is_empty() || spans.iter().all(|s| s.text.is_empty()) {
        return None;
    }
    let layout = layout_text(spans, max_width);
    (!layout.lines.is_empty()).then_some(layout)
}

/// A complete, renderable scene.
#[derive(Debug, Clone)]
pub struct Scene {
    pub width: f64,
    pub height: f64,
    pub background: Color,
    /// 整窗背景位图：先于所有图元铺满画布（与 `background` 互斥，位图优先）。
    ///
    /// 位图的像素尺寸必须与画布**物理尺寸一致**，后端才按 1:1 直接合成（一次预乘 +
    /// 拷贝）；不一致时忽略它并回退到 `background`，避免隐式缩放。
    ///
    /// 用途：终端 / 视频 / 画布这类"整个画布就是一帧像素"的内容。它不进图元列表，
    /// 因此不会被重复采样一次（`Element::Image` 走的是通用缩放 + 合成路径）。
    pub background_image: Option<SceneImage>,
    /// Top-level primitive collection (the "default layer", below all `layers`). `render_scene`
    /// sorts by `z_index` before drawing.
    pub nodes: Vec<SceneNode>,
    /// Ordered layers (bottom to top). Each layer controls `visible` / `opacity` / `transform`
    /// for the whole layer, and nodes inside are drawn in stable ascending `z_index` order.
    pub layers: Vec<Layer>,
    /// Document title (emitted as `<title>` in SVG, for accessibility / export naming).
    pub title: Option<String>,
    /// Document description (emitted as `<desc>` in SVG).
    pub description: Option<String>,
    /// Output scale (pixel density). Default 1.0.
    ///
    /// The renderer's contract: the size passed to it is the **output** size, and `scale`
    /// divides it to obtain the user coordinate system the scene is drawn in.
    /// `scale` is therefore a pure density knob — it never silently enlarges the canvas.
    pub scale: f64,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            width: 0.0,
            height: 0.0,
            background: Color::WHITE,
            background_image: None,
            nodes: Vec::new(),
            layers: Vec::new(),
            title: None,
            description: None,
            scale: 1.0,
        }
    }
}

impl Scene {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            background: Color::WHITE,
            background_image: None,
            nodes: Vec::new(),
            layers: Vec::new(),
            title: None,
            description: None,
            scale: 1.0,
        }
    }

    /// Convenience constructor: background + size.
    #[must_use]
    pub fn with_background(mut self, bg: Color) -> Self {
        self.background = bg;
        self
    }

    /// 设置整窗背景位图（像素尺寸须与画布物理尺寸一致；后端按 1:1 合成）。
    #[must_use]
    pub fn with_background_image(mut self, image: SceneImage) -> Self {
        self.background_image = Some(image);
        self
    }

    /// Convenience constructor: document title.
    #[must_use]
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Convenience constructor: document description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Convenience constructor: output scale (pixel density).
    #[must_use]
    pub fn with_scale(mut self, scale: f64) -> Self {
        self.scale = scale;
        self
    }

    /// Append a primitive or node (default `z_index = 0`, no transform).
    /// Accepts both [`Element`] (auto-converted to [`SceneNode`] via `From<Element>`) and an
    /// already-configured [`SceneNode`].
    pub fn push(&mut self, node: impl Into<SceneNode>) {
        self.nodes.push(node.into());
    }

    /// Append a primitive with explicit layer / transform as a node.
    pub fn push_node(&mut self, node: SceneNode) {
        self.nodes.push(node);
    }

    /// Append a recursive group: children are drawn under the parent transform and layer.
    pub fn push_group(&mut self, children: Vec<SceneNode>) {
        self.nodes.push(SceneNode::group(children));
    }

    /// Append a layer (later `push` draws higher).
    pub fn push_layer(&mut self, layer: Layer) {
        self.layers.push(layer);
    }

    /// All layers (bottom to top).
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Find a layer by name.
    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.name == name)
    }

    /// Find a layer by name (mutable).
    pub fn layer_mut(&mut self, name: &str) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.name == name)
    }

    /// Render to any backend.
    pub fn render(&self, renderer: &mut dyn Renderer) {
        renderer.render_scene(self);
    }

    /// Iterate top-level primitives in ascending `z_index` order (stable: insertion order is
    /// preserved within the same level). Covers only the default `nodes` layer; for layers see
    /// [`Layer::iter_ordered`] and [`Renderer::render_layer`].
    pub fn iter_ordered(&self) -> impl Iterator<Item = &SceneNode> {
        SceneNode::ordered(&self.nodes)
    }

    /// Visit every node in **document order** — the default [`Scene::nodes`] first, then each
    /// [`Layer`] bottom-to-top — recursing into [`NodeKind::Group`] containers (a container before
    /// its children). `z_index` is *not* applied (this is structural order, not draw order).
    ///
    /// Layer-level attributes (`visible` / `opacity` / `transform`) are **not** applied, and no
    /// node is skipped for `visible = false`; the callback decides. Use this for hit-testing /
    /// inspection over the whole tree.
    pub fn visit_nodes(&self, f: &mut impl FnMut(&SceneNode)) {
        for node in &self.nodes {
            node.visit(f);
        }
        for layer in &self.layers {
            for node in &layer.nodes {
                node.visit(f);
            }
        }
    }

    /// Mutable variant of [`Scene::visit_nodes`] (same order).
    pub fn visit_nodes_mut(&mut self, f: &mut impl FnMut(&mut SceneNode)) {
        for node in &mut self.nodes {
            node.visit_mut(f);
        }
        for layer in &mut self.layers {
            for node in &mut layer.nodes {
                node.visit_mut(f);
            }
        }
    }

    /// The scene's **root node lists** in draw order — the default [`Scene::nodes`] first
    /// (`transform = None`), then each **visible** [`Layer`]'s nodes bottom-to-top paired with the
    /// layer's `transform`.
    ///
    /// Single source of "what are the scene's top-level lists", shared by bounds / effects /
    /// rendering so the default layer and named layers are no longer handled separately.
    pub fn root_lists(&self) -> impl Iterator<Item = (&[SceneNode], Option<Affine>)> {
        std::iter::once((self.nodes.as_slice(), None)).chain(
            self.layers
                .iter()
                .filter(|l| l.visible)
                .map(|l| (l.nodes.as_slice(), l.transform)),
        )
    }

    /// Mutable counterpart of [`Scene::root_lists`] (visible layers only), for passes that rewrite
    /// elements (e.g. the sketch pass).
    pub fn root_lists_mut(&mut self) -> impl Iterator<Item = &mut Vec<SceneNode>> {
        std::iter::once(&mut self.nodes).chain(self.layers.iter_mut().filter(|l| l.visible).map(|l| &mut l.nodes))
    }
}

/// A named layer: a set of nodes plus layer-wide attributes.
///
/// Layers are drawn in array order from bottom to top; when a layer's `visible = false` the
/// whole layer is skipped, and `opacity` / `transform` apply to all nodes inside it (consistent
/// with a Group's subtree semantics). Nodes inside are then drawn in stable ascending `z_index`
/// order.
#[derive(Debug, Clone)]
pub struct Layer {
    /// Layer name (emitted as `<g id>` on the SVG side; may be empty to omit).
    pub name: String,
    /// Whether visible; default `true`. When `false` the whole layer is skipped.
    pub visible: bool,
    /// Layer-wide opacity, 0.0–1.0; default 1.0.
    pub opacity: f64,
    /// Layer-wide transform (applied to all nodes inside).
    pub transform: Option<Affine>,
    /// Layer-wide blend mode when compositing the layer onto the backdrop;
    /// default [`BlendMode::Normal`].
    pub blend_mode: BlendMode,
    /// Nodes inside the layer (drawn after stable `z_index` sorting).
    pub nodes: Vec<SceneNode>,
}

impl Layer {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            visible: true,
            opacity: 1.0,
            transform: None,
            blend_mode: BlendMode::Normal,
            nodes: Vec::new(),
        }
    }

    /// Layer with initial nodes.
    pub fn with_nodes(mut self, nodes: Vec<SceneNode>) -> Self {
        self.nodes = nodes;
        self
    }

    /// Append a primitive or node inside the layer.
    pub fn push(&mut self, node: impl Into<SceneNode>) {
        self.nodes.push(node.into());
    }

    /// Append a node with explicit layer / transform inside the layer.
    pub fn push_node(&mut self, node: SceneNode) {
        self.nodes.push(node);
    }

    /// Append a recursive group inside the layer.
    pub fn push_group(&mut self, children: Vec<SceneNode>) {
        self.nodes.push(SceneNode::group(children));
    }

    /// Iterate inside the layer in ascending `z_index` order (stable: insertion order is
    /// preserved within the same level).
    pub fn iter_ordered(&self) -> impl Iterator<Item = &SceneNode> {
        SceneNode::ordered(&self.nodes)
    }

    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Set the layer's visibility.
    #[must_use]
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Set the layer's opacity (0.0–1.0).
    #[must_use]
    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    /// Set the layer's transform.
    #[must_use]
    pub fn with_transform(mut self, t: Affine) -> Self {
        self.transform = Some(t);
        self
    }

    /// Set the layer's blend mode (compositing onto the backdrop).
    #[must_use]
    pub fn with_blend_mode(mut self, mode: BlendMode) -> Self {
        self.blend_mode = mode;
        self
    }
}

/// The **subtree attributes** shared by a [`SceneNode`] and a [`Layer`], expressed as one
/// compositing scope.
///
/// A [`Layer`] is essentially a *named root group*, so both push exactly the same kind of scope
/// onto a backend's state stack — `transform → clip → filter → opacity → blend → mask → name`.
/// Sharing one description keeps the two render paths in sync: see
/// [`crate::render::Renderer::push_scope`].
#[derive(Debug, Clone, Copy)]
pub struct NodeScope<'a> {
    /// Affine applied to the whole subtree.
    pub transform: Option<Affine>,
    /// Clip applied to the whole subtree.
    pub clip: Option<&'a Clip>,
    /// Post-processing filter applied to the subtree's rendered content.
    pub filter: Option<&'a Filter>,
    /// Subtree opacity, 0.0–1.0; `1.0` means "no scope".
    pub opacity: f64,
    /// Blend mode used when compositing the subtree onto the backdrop.
    pub blend_mode: BlendMode,
    /// Alpha mask applied to the subtree's composited result.
    pub mask: Option<&'a Mask>,
    /// Colour matrix baked into every paint of the subtree.
    pub color_matrix: Option<ColorMatrix>,
    /// Anti-aliasing override for the subtree (`None` = inherit).
    pub antialias: Option<bool>,
    /// Optional scope name (the SVG backend emits it as an `id`).
    pub name: Option<&'a str>,
}

impl NodeScope<'_> {
    /// Whether this scope would do nothing at all (all attributes at their defaults).
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.transform.is_none()
            && self.clip.is_none()
            && self.filter.is_none()
            && self.opacity == 1.0
            && self.blend_mode.is_normal()
            && self.mask.is_none()
            && self.color_matrix.is_none()
            && self.antialias.is_none()
            && self.name.is_none()
    }
}

impl SceneNode {
    /// This node's compositing scope (see [`NodeScope`]).
    #[must_use]
    pub fn scope(&self) -> NodeScope<'_> {
        NodeScope {
            transform: self.transform,
            clip: self.clip.as_ref(),
            filter: self.filter.as_ref(),
            opacity: self.opacity,
            blend_mode: self.blend_mode,
            mask: self.mask.as_ref(),
            color_matrix: self.color_matrix,
            antialias: self.antialias,
            name: self.name.as_deref(),
        }
    }
}

impl Layer {
    /// This layer's compositing scope. A layer is a named root group, so it carries no
    /// clip / filter / mask / colour matrix.
    #[must_use]
    pub fn scope(&self) -> NodeScope<'_> {
        NodeScope {
            transform: self.transform,
            clip: None,
            filter: None,
            opacity: self.opacity,
            blend_mode: self.blend_mode,
            mask: None,
            color_matrix: None,
            antialias: None,
            name: (!self.name.is_empty()).then_some(self.name.as_str()),
        }
    }
}

/// What a [`SceneNode`] holds: **drawing content** (a leaf primitive) or **children** (a
/// container).
///
/// Keeping these apart means [`Element`] stays a pure "geometry + style" vocabulary — it carries
/// no `Group` variant, so the recursive tree lives entirely in [`SceneNode`]. New *container*
/// semantics (isolated layers, clip groups, …) extend this enum rather than `Element`.
#[derive(Debug, Clone)]
pub enum NodeKind {
    /// A drawable leaf primitive.
    Draw(Element),
    /// A container: children are drawn under the parent transform / clip / compositing scope.
    Group(Vec<SceneNode>),
}

/// A single node in the scene: drawing content (or children) + layer + local transform + node
/// attributes.
///
/// All fields except `kind` are "subtree-level" attributes: `transform` / `opacity` / `name` /
/// `visible` also apply to a container ([`NodeKind::Group`]) (and `opacity` / `transform` are
/// composed through recursion).
#[derive(Debug, Clone)]
pub struct SceneNode {
    /// Drawing content (a [`NodeKind::Draw`] leaf) or children (a [`NodeKind::Group`] container).
    pub kind: NodeKind,
    /// Draw order **within this node's own sibling list**: nodes are drawn in stable ascending
    /// `z_index` order (equal values keep insertion order). See [`SceneNode::ordered`].
    ///
    /// It is *not* a global z: it never reorders across a container boundary, and the default
    /// [`Scene::nodes`] list always draws **below** the named [`Layer`]s regardless of value —
    /// the layer array order wins. Use [`Scene::push_layer`] (not a large `z_index`) to lift
    /// something above everything else.
    pub z_index: i32,
    pub transform: Option<Affine>,
    /// Opacity for the node (and its subtree), 0.0–1.0; default 1.0.
    pub opacity: f64,
    /// Optional identifier: debugging, hit-testing, SVG `id`.
    pub name: Option<String>,
    /// Whether visible; default `true`. When `false` the whole subtree is skipped.
    pub visible: bool,
    /// Optional clip shape: restrict the whole subtree to its interior.
    pub clip: Option<Clip>,
    /// Blend mode when compositing this node (and its subtree) onto the backdrop;
    /// default [`BlendMode::Normal`] (no blending).
    pub blend_mode: BlendMode,
    /// Optional alpha mask applied to the subtree's composited result.
    pub mask: Option<Mask>,
    /// Optional post-processing filter applied to the subtree (blur / drop shadow).
    pub filter: Option<Filter>,
    /// Optional colour matrix baked into every paint of this subtree (see [`ColorMatrix`]).
    ///
    /// Applied to solid fills / strokes / text and to every gradient stop when the paint is
    /// emitted, on **both** backends — so the two agree exactly, at zero render cost. Images and
    /// scope machinery (background / mask paint / a `Filter`'s colour) are unaffected; see
    /// [`ColorMatrix`] for the rationale.
    pub color_matrix: Option<ColorMatrix>,
    /// Anti-aliasing for this subtree.
    ///
    /// `None` (the default) **inherits** from the enclosing scope, which is anti-aliased at the
    /// root — so this is "turn it off for this subtree" rather than "force it on". `Some(false)`
    /// gives crisp, hard edges (1px grid lines, pixel-aligned chrome): SVG emits
    /// `shape-rendering="crispEdges"` on each shape, vello sets an aliasing threshold of 0.
    /// Text is not affected (SVG has a separate `text-rendering` property).
    pub antialias: Option<bool>,
}

impl SceneNode {
    /// Node with all subtree attributes at their defaults.
    fn with_defaults(kind: NodeKind) -> Self {
        Self {
            kind,
            z_index: 0,
            transform: None,
            opacity: 1.0,
            name: None,
            visible: true,
            clip: None,
            blend_mode: BlendMode::Normal,
            mask: None,
            filter: None,
            color_matrix: None,
            antialias: None,
        }
    }

    /// A drawing (leaf) node from a primitive.
    pub fn new(element: Element) -> Self {
        Self::with_defaults(NodeKind::Draw(element))
    }

    /// Construct a recursive group (container) node: children are drawn under the parent
    /// transform / clip / compositing scope.
    pub fn group(children: Vec<SceneNode>) -> Self {
        Self::with_defaults(NodeKind::Group(children))
    }

    /// Yield node references in ascending `z_index` order (stable: insertion order is preserved
    /// within the same level).
    ///
    /// `scene::build` 已经按 `z_index` 升序 push，所以绝大多数帧走**零分配直通**；
    /// 只有调用方自己打乱了顺序时才分配一次索引表并稳定排序。
    #[must_use]
    pub fn ordered(nodes: &[SceneNode]) -> Ordered<'_> {
        Ordered::new(nodes)
    }

    /// Whether this node is a **container** ([`NodeKind::Group`]).
    ///
    /// Containers hold child nodes; [`NodeKind::Draw`] nodes are drawable leaves. Prefer this plus
    /// [`SceneNode::children`] / [`SceneNode::element`] over matching [`NodeKind`] directly, so
    /// every pass (rendering / bounds / effects / hit-testing) shares one notion of "the tree".
    #[must_use]
    pub fn is_group(&self) -> bool {
        matches!(self.kind, NodeKind::Group(_))
    }

    /// The leaf primitive of a drawing node, or `None` for a container.
    #[must_use]
    pub fn element(&self) -> Option<&Element> {
        match &self.kind {
            NodeKind::Draw(element) => Some(element),
            NodeKind::Group(_) => None,
        }
    }

    /// Mutable leaf primitive of a drawing node, or `None` for a container.
    pub fn element_mut(&mut self) -> Option<&mut Element> {
        match &mut self.kind {
            NodeKind::Draw(element) => Some(element),
            NodeKind::Group(_) => None,
        }
    }

    /// Consume the node, returning its leaf primitive (`None` for a container).
    ///
    /// The owned counterpart of [`SceneNode::element`]; handy when the node is a temporary (e.g. a
    /// freshly built primitive) and the element is wanted by value.
    #[must_use]
    pub fn into_element(self) -> Option<Element> {
        match self.kind {
            NodeKind::Draw(element) => Some(element),
            NodeKind::Group(_) => None,
        }
    }

    /// Child nodes of a container, or `None` for a drawing (leaf) node.
    #[must_use]
    pub fn children(&self) -> Option<&[SceneNode]> {
        match &self.kind {
            NodeKind::Group(children) => Some(children),
            NodeKind::Draw(_) => None,
        }
    }

    /// Mutable child nodes of a container, or `None` for a drawing node.
    pub fn children_mut(&mut self) -> Option<&mut Vec<SceneNode>> {
        match &mut self.kind {
            NodeKind::Group(children) => Some(children),
            NodeKind::Draw(_) => None,
        }
    }

    /// Pre-order visit over this node and its whole subtree: `self` first, then each child in
    /// stored order, recursing into nested containers (order is independent of `z_index`).
    pub fn visit(&self, f: &mut impl FnMut(&SceneNode)) {
        f(self);
        if let Some(children) = self.children() {
            for child in children {
                child.visit(f);
            }
        }
    }

    /// Mutable pre-order visit over this node and its subtree (same order as [`SceneNode::visit`]).
    ///
    /// A container's children are re-read after `f` runs, so a callback that turns a container
    /// into a leaf (or vice versa) is honoured.
    pub fn visit_mut(&mut self, f: &mut impl FnMut(&mut SceneNode)) {
        f(self);
        if let Some(children) = self.children_mut() {
            for child in children.iter_mut() {
                child.visit_mut(f);
            }
        }
    }

    #[must_use]
    pub fn with_z(mut self, z: i32) -> Self {
        self.z_index = z;
        self
    }

    #[must_use]
    pub fn with_transform(mut self, t: Affine) -> Self {
        self.transform = Some(t);
        self
    }

    /// Set the node opacity (0.0–1.0).
    #[must_use]
    pub fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    /// Set the node name (debugging / hit-testing / SVG `id`).
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set visibility. When `false` the whole subtree is skipped.
    #[must_use]
    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Set a clip shape: restrict the whole subtree to the interior of `clip`.
    #[must_use]
    pub fn with_clip(mut self, clip: Clip) -> Self {
        self.clip = Some(clip);
        self
    }

    /// Set the blend mode used when compositing this node (and its subtree) onto the backdrop.
    #[must_use]
    pub fn with_blend_mode(mut self, mode: BlendMode) -> Self {
        self.blend_mode = mode;
        self
    }

    /// Set an alpha mask applied to the subtree's composited result.
    #[must_use]
    pub fn with_mask(mut self, mask: Mask) -> Self {
        self.mask = Some(mask);
        self
    }

    /// Set a post-processing filter (blur / drop shadow) applied to the subtree.
    #[must_use]
    pub fn with_filter(mut self, filter: Filter) -> Self {
        self.filter = Some(filter);
        self
    }

    /// Set a colour matrix baked into every paint of the subtree (see [`ColorMatrix`]).
    #[must_use]
    pub fn with_color_matrix(mut self, matrix: ColorMatrix) -> Self {
        self.color_matrix = Some(matrix);
        self
    }

    /// Set anti-aliasing for this subtree (`false` = crisp, hard edges).
    #[must_use]
    pub fn with_antialias(mut self, enabled: bool) -> Self {
        self.antialias = Some(enabled);
        self
    }
}

/// Construct a node from an [`Element`] (default `z_index = 0`, no transform), enabling
/// `Scene::push` etc. to accept `Element`.
impl From<Element> for SceneNode {
    fn from(element: Element) -> Self {
        SceneNode::new(element)
    }
}

/// Declarative primitive enum. Describes geometry and style only.
///
/// Containers are **not** elements: a node holding children is a [`NodeKind::Group`], so `Element`
/// never references [`SceneNode`] and the recursive tree lives entirely in the scene graph.
#[derive(Debug, Clone)]
pub enum Element {
    Rect {
        rect: Rect,
        style: FillStrokeStyle,
    },
    Circle {
        center: Point,
        radius: f64,
        style: FillStrokeStyle,
    },
    /// Ellipse (rotatable): `radii` are the two semi-axis lengths, `rotation` is the rotation
    /// about the center (radians).
    Ellipse {
        center: Point,
        radii: Vec2,
        rotation: f64,
        style: FillStrokeStyle,
    },
    /// Rounded rectangle: `radii` is a uniform corner radius or one value per corner
    /// (see [`CornerRadii`]).
    RoundedRect {
        rect: Rect,
        radii: CornerRadii,
        style: FillStrokeStyle,
    },
    Line {
        start: Point,
        end: Point,
        style: Stroke,
    },
    /// Open polyline (stroke only).
    Polyline {
        points: Vec<Point>,
        style: Stroke,
    },
    /// Closed polygon (fill + optional stroke).
    Polygon {
        points: Vec<Point>,
        style: FillStrokeStyle,
    },
    /// Arc (open, stroke only). `radii` are the two semi-axis lengths; angles are in radians.
    Arc {
        center: Point,
        radii: Vec2,
        start_angle: f64,
        sweep_angle: f64,
        style: Stroke,
    },
    /// Pie sector (closed, with lines from center to both endpoints; fill + optional stroke).
    /// Suitable for pie charts.
    Pie {
        center: Point,
        radius: f64,
        start_angle: f64,
        sweep_angle: f64,
        style: FillStrokeStyle,
    },
    /// Closed / open path, using a shared kurbo Bézier path.
    ///
    /// `path` is shared (`Arc`) so repeated primitives (icons) do not copy geometry per
    /// frame; the owning [`SceneNode`] carries any scale / translation via `transform`.
    Path {
        path: Arc<BezPath>,
        style: FillStrokeStyle,
        /// `true` means a closed path (used for filling).
        closed: bool,
    },
    /// Image: self-contained binary resource + display frame (pt/px coordinates).
    ///
    /// - `image`: image bytes, original pixel size, and fit mode (see [`SceneImage`]);
    /// - `frame`: display area; the backend maps the image onto this frame per `image.object_fit`;
    /// - `opacity`: overall opacity (0–1), default 1.0.
    ///
    /// - SVG: `<image>` tag (`data:` URI + `preserveAspectRatio`);
    /// - vello: decoded to a bitmap then drawn with an image paint (clipped by `object_fit`
    ///   and `frame`).
    Image {
        image: SceneImage,
        frame: Rect,
        opacity: f64,
    },
    /// Path with a gradient fill.
    GradientPath {
        path: BezPath,
        gradient: LinearGradient,
        stroke: Option<Stroke>,
    },
    /// Text: built around styled spans ([`RichSpan`]), with an optional pre-laid-out `layout`.
    ///
    /// - `spans`: styled spans (backends such as vello typeset glyphs from these); a single text
    ///   is one span;
    /// - `style`: block-level positioning style (`align` / `baseline` / `rotation` / `max_width`)
    ///   and the default font;
    /// - `layout`: pre-laid-out result; when present the backend should prefer it (precise glyph
    ///   positioning);
    /// - `color`: the resolved paint colour at the **draw boundary**. `Some` means "the scene
    ///   already decided the colour (hover / inheritance / theme) — use it instead of the
    ///   per-run colours". This is what keeps colour out of the measured payload: the layout may
    ///   be shared through an `Arc` cache, because nothing writes into it at draw time.
    ///
    /// Plain text content (SVG backend) is derived by concatenating `spans`, keeping all backends
    /// consistent.
    Text {
        spans: Vec<RichSpan>,
        position: Point,
        style: crate::text::TextStyle,
        layout: Option<std::sync::Arc<TextLayout>>,
        color: Option<Color>,
    },
}

impl Element {
    /// Rectangle primitive.
    #[must_use]
    pub fn rect(rect: Rect, style: FillStrokeStyle) -> Self {
        Self::Rect { rect, style }
    }

    /// Circle primitive.
    #[must_use]
    pub fn circle(center: Point, radius: f64, style: FillStrokeStyle) -> Self {
        Self::Circle { center, radius, style }
    }

    /// Ellipse primitive.
    #[must_use]
    pub fn ellipse(center: Point, radii: Vec2, rotation: f64, style: FillStrokeStyle) -> Self {
        Self::Ellipse {
            center,
            radii,
            rotation,
            style,
        }
    }

    /// Rounded-rectangle primitive. `radius` accepts a plain `f64` (uniform) or a
    /// [`CornerRadii`] (per corner).
    #[must_use]
    pub fn rounded_rect(rect: Rect, radius: impl Into<CornerRadii>, style: FillStrokeStyle) -> Self {
        Self::RoundedRect {
            rect,
            radii: radius.into(),
            style,
        }
    }

    /// Line segment primitive.
    #[must_use]
    pub fn line(start: Point, end: Point, style: Stroke) -> Self {
        Self::Line { start, end, style }
    }

    /// Polyline primitive (open, stroke only).
    #[must_use]
    pub fn poly(points: Vec<Point>, style: Stroke) -> Self {
        Self::Polyline { points, style }
    }

    /// Polygon primitive (closed, fill + optional stroke).
    #[must_use]
    pub fn polygon(points: Vec<Point>, style: FillStrokeStyle) -> Self {
        Self::Polygon { points, style }
    }

    /// Arc primitive (open, stroke only).
    #[must_use]
    pub fn arc(center: Point, radii: Vec2, start_angle: f64, sweep_angle: f64, style: Stroke) -> Self {
        Self::Arc {
            center,
            radii,
            start_angle,
            sweep_angle,
            style,
        }
    }

    /// Pie-sector primitive (closed, fill + optional stroke).
    #[must_use]
    pub fn pie(center: Point, radius: f64, start_angle: f64, sweep_angle: f64, style: FillStrokeStyle) -> Self {
        Self::Pie {
            center,
            radius,
            start_angle,
            sweep_angle,
            style,
        }
    }

    /// Plain-text primitive; the layout is **measured eagerly** at construction.
    ///
    /// `style` serves both as block-level positioning (`align` / `baseline` / `rotation` /
    /// `max_width`) and as the default font style; internally a single [`RichSpan`] is produced.
    ///
    /// The layout is typeset immediately (see [`Element::rich_text`] for why), so the result
    /// carries accurate block dimensions. To skip it in a performance-sensitive hot loop,
    /// build the struct variant directly with `layout: None`.
    #[must_use]
    pub fn text(content: impl Into<std::sync::Arc<str>>, position: Point, style: crate::text::TextStyle) -> Self {
        let spans = vec![RichSpan::new(content, style.clone())];
        let layout = prelayout(&spans, style.max_width);
        Self::Text {
            spans,
            position,
            style,
            layout,
            color: None,
        }
    }

    /// Rich-text primitive: composed of styled spans (`style` provides block-level positioning
    /// and the default font).
    ///
    /// ## Why the layout is measured here
    ///
    /// The two backends typeset text differently: the raster one via parley, the SVG one by
    /// emitting `<text>` for the **browser** to typeset. Without a shared pre-computed layout
    /// the SVG side had to *estimate* the block size from `font_size` (e.g. baseline at
    /// `0.85 × font_size`), which made the text background rectangle and the vertical anchor
    /// drift away from the raster output — and from `scene_bounds`, which measures
    /// for real. Typesetting once here keeps all three consistent.
    ///
    /// Measurement is skipped (leaving `layout: None`) when there is nothing to typeset, e.g.
    /// empty spans.
    #[must_use]
    pub fn rich_text(spans: Vec<RichSpan>, position: Point, style: crate::text::TextStyle) -> Self {
        let layout = prelayout(&spans, style.max_width);
        Self::Text {
            spans,
            position,
            style,
            layout,
            color: None,
        }
    }

    /// Image primitive: `image` is the self-contained resource, `frame` is the display area
    /// (pt/px coordinates).
    ///
    /// `opacity` defaults to 1.0; `object_fit` is controlled by [`SceneImage::object_fit`].
    #[must_use]
    pub fn image(image: SceneImage, frame: Rect) -> Self {
        Self::Image {
            image,
            frame,
            opacity: 1.0,
        }
    }
}

/// [`SceneNode::ordered`] 的迭代器：已升序时不分配，需要重排时才建索引表。
///
/// 之所以做成具名类型而不是 `impl Iterator` 里的 `Box<dyn Iterator>`：遍历发生在
/// **每个 group / layer、每一帧**，装箱会在热路径上多一次分配。
#[derive(Debug)]
pub struct Ordered<'a> {
    nodes: &'a [SceneNode],
    /// `None` = 已升序，直接按原顺序产出。
    order: Option<Vec<usize>>,
    index: usize,
}

impl<'a> Ordered<'a> {
    fn new(nodes: &'a [SceneNode]) -> Self {
        let sorted = nodes.windows(2).all(|pair| pair[0].z_index <= pair[1].z_index);
        let order = (!sorted).then(|| {
            let mut order: Vec<usize> = (0..nodes.len()).collect();
            // 稳定排序：相同 `z_index` 保持声明顺序。
            order.sort_by_key(|&i| nodes[i].z_index);
            order
        });
        Self { nodes, order, index: 0 }
    }
}

impl<'a> Iterator for Ordered<'a> {
    type Item = &'a SceneNode;

    fn next(&mut self) -> Option<Self::Item> {
        let node = match &self.order {
            Some(order) => order.get(self.index).map(|&i| &self.nodes[i]),
            None => self.nodes.get(self.index),
        };
        self.index += 1;
        node
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.nodes.len().saturating_sub(self.index);
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for Ordered<'_> {}

#[cfg(test)]
mod tests;
