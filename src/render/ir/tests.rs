use super::*;

/// Build a rectangle node with a distinguishable x coordinate and a specified z_index
/// (used for stability assertions).
fn rect_node(x: f64, z: i32) -> SceneNode {
    SceneNode::new(Element::rect(
        Rect::new(x, 0.0, x + 1.0, 1.0),
        FillStrokeStyle::fill(Color::BLACK),
    ))
    .with_z(z)
}

fn rect_x(node: &SceneNode) -> f64 {
    match node.element() {
        Some(Element::Rect { rect, .. }) => rect.min_x(),
        _ => panic!("expected rect"),
    }
}

/// Element constructors, node builders, and defaults.
mod element {
    use super::*;

    #[test]
    fn push_accepts_element_and_scene_node() {
        let mut scene = Scene::new(100.0, 100.0);
        scene.push(Element::rect(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            FillStrokeStyle::fill(Color::BLACK),
        ));
        scene.push(SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            FillStrokeStyle::fill(Color::BLACK),
        )));
        assert_eq!(scene.nodes.len(), 2);
    }

    #[test]
    fn builder_chaining() {
        let node = SceneNode::new(Element::circle(
            Point::new(1.0, 2.0),
            3.0,
            FillStrokeStyle::stroke(Color::BLACK, 1.0),
        ))
        .with_z(7)
        .with_transform(Affine::translate((1.0, 2.0)))
        .with_opacity(0.5)
        .with_name("node-a")
        .with_visible(false);
        assert_eq!(node.z_index, 7);
        assert_eq!(node.transform, Some(Affine::translate((1.0, 2.0))));
        assert_eq!(node.opacity, 0.5);
        assert_eq!(node.name.as_deref(), Some("node-a"));
        assert!(!node.visible);
    }

    #[test]
    fn node_defaults() {
        let node = SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            FillStrokeStyle::fill(Color::BLACK),
        ));
        assert_eq!(node.opacity, 1.0);
        assert!(node.name.is_none());
        assert!(node.visible);
    }

    #[test]
    fn from_element_conversion() {
        let node: SceneNode = Element::line(
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
            Stroke::new(Color::BLACK, 1.0),
        )
        .into();
        assert_eq!(node.z_index, 0);
        assert!(node.transform.is_none());
    }

    #[test]
    fn element_constructors() {
        let r = Element::rect(Rect::new(0.0, 0.0, 10.0, 10.0), FillStrokeStyle::fill(Color::BLACK));
        assert!(matches!(r, Element::Rect { .. }));

        let c = Element::circle(Point::new(1.0, 2.0), 3.0, FillStrokeStyle::fill(Color::BLACK));
        assert!(matches!(c, Element::Circle { .. }));

        let e = Element::ellipse(
            Point::new(1.0, 2.0),
            Vec2::new(4.0, 2.0),
            0.1,
            FillStrokeStyle::fill(Color::BLACK),
        );
        assert!(matches!(e, Element::Ellipse { .. }));

        let rr = Element::rounded_rect(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            3.0,
            FillStrokeStyle::fill(Color::BLACK),
        );
        assert!(matches!(rr, Element::RoundedRect { .. }));

        let l = Element::line(
            Point::new(0.0, 0.0),
            Point::new(1.0, 1.0),
            Stroke::new(Color::BLACK, 1.0),
        );
        assert!(matches!(l, Element::Line { .. }));

        let p = Element::poly(
            vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)],
            Stroke::new(Color::BLACK, 1.0),
        );
        assert!(matches!(p, Element::Polyline { .. }));

        let pg = Element::polygon(
            vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0), Point::new(0.0, 1.0)],
            FillStrokeStyle::fill(Color::BLACK),
        );
        assert!(matches!(pg, Element::Polygon { .. }));

        let a = Element::arc(
            Point::new(0.0, 0.0),
            Vec2::new(5.0, 5.0),
            0.0,
            std::f64::consts::FRAC_PI_2,
            Stroke::new(Color::BLACK, 1.0),
        );
        assert!(matches!(a, Element::Arc { .. }));

        let pie = Element::pie(
            Point::new(0.0, 0.0),
            5.0,
            0.0,
            std::f64::consts::FRAC_PI_2,
            FillStrokeStyle::fill(Color::BLACK),
        );
        assert!(matches!(pie, Element::Pie { .. }));

        let t = Element::text(
            "hi",
            Point::new(0.0, 0.0),
            crate::text::TextStyle::new(Color::BLACK, 12.0, "sans-serif"),
        );
        match t {
            Element::Text {
                spans,
                position,
                style,
                layout,
                color,
            } => {
                assert_eq!(spans.len(), 1);
                assert_eq!(spans[0].text.as_ref(), "hi");
                assert_eq!(position, Point::new(0.0, 0.0));
                assert_eq!(style.font_size, 12.0);
                assert_eq!(color, None, "构造器不预设绘制色，由场景在绘制边界注入");
                // 构造时即排版（无可用字体时为 None）。
                if let Some(l) = layout {
                    assert!(!l.lines.is_empty());
                    assert!(l.width > 0.0 && l.height > 0.0);
                }
            }
            _ => panic!("expected text"),
        }

        // 空文本不排版，layout 保持 None。
        let empty = Element::text(
            "",
            Point::new(0.0, 0.0),
            crate::text::TextStyle::new(Color::BLACK, 12.0, "sans-serif"),
        );
        match empty {
            Element::Text { layout, .. } => assert!(layout.is_none()),
            _ => panic!("expected text"),
        }
    }

    #[test]
    fn stroke_dash_and_miter_defaults() {
        let s = Stroke::new(Color::BLACK, 2.0);
        assert!(s.dash_array.is_empty());
        assert_eq!(s.dash_offset, 0.0);
        assert_eq!(s.miter_limit, 10.0);

        let d = Stroke::dashed(Color::BLACK, 2.0, vec![4.0, 2.0]);
        assert_eq!(d.dash_array, vec![4.0, 2.0]);
    }

    #[test]
    fn radial_gradient_into_fill() {
        let g = RadialGradient::new(
            Point::new(0.0, 0.0),
            10.0,
            vec![
                GradientStop {
                    offset: 0.0,
                    color: Color::BLACK,
                },
                GradientStop {
                    offset: 1.0,
                    color: Color::WHITE,
                },
            ],
        );
        let style = FillStrokeStyle::fill_gradient(g);
        assert!(matches!(style.fill, Some(Fill::RadialGradient(_))));
    }

    #[test]
    fn rect_center_helper() {
        // kurbo Rect::new(x0, y0, x1, y1); origin(2,4) width 10 height 6 → (2,4)-(12,10).
        assert_eq!(Rect::new(2.0, 4.0, 12.0, 10.0).center(), Point::new(7.0, 7.0));
    }

    /// 圆角矩形：标量半径等价于统一 `CornerRadii`，每角半径可分别指定。
    #[test]
    fn corner_radii_uniform_vs_per_corner() {
        let u = CornerRadii::uniform(4.0);
        assert!(u.is_uniform());
        assert_eq!(u.uniform_value(), 4.0);
        let el = Element::rounded_rect(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            // 标量自动转成统一半径。
            4.0,
            FillStrokeStyle::fill(Color::BLACK),
        );
        match el {
            Element::RoundedRect { rect, radii, style } => {
                assert_eq!(rect, Rect::new(0.0, 0.0, 10.0, 10.0));
                assert_eq!(radii, u);
                assert_eq!(style.fill, Some(Fill::Solid(Color::BLACK)));
            }
            _ => panic!("expected RoundedRect"),
        }

        let p = CornerRadii::new(6.0, 0.0, 0.0, 0.0);
        assert!(!p.is_uniform());
        assert_eq!(p.to_kurbo(), kurbo::RoundedRectRadii::new(6.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn clip_constructors_and_bezpath() {
        let c = Clip::circle(Point::new(1.0, 2.0), 5.0);
        assert!(matches!(c, Clip::Circle { radius: 5.0, .. }));
        // to_bezpath should produce a closed circle path
        let p = c.to_bezpath();
        assert!(!p.is_empty());

        let r = Clip::rect(Rect::new(0.0, 0.0, 10.0, 20.0));
        assert!(matches!(r, Clip::Rect(_)));
        assert!(!r.to_bezpath().is_empty());

        let rr = Clip::rounded_rect(Rect::new(0.0, 0.0, 10.0, 10.0), 2.0);
        assert!(matches!(rr, Clip::RoundedRect { .. }));

        let e = Clip::ellipse(Point::new(0.0, 0.0), Vec2::new(3.0, 4.0), 0.0);
        assert!(matches!(e, Clip::Ellipse { .. }));

        let mut bp = BezPath::new();
        bp.move_to((0.0, 0.0));
        bp.line_to((1.0, 0.0));
        let p2 = Clip::path(bp);
        assert!(matches!(p2, Clip::Path(_)));
        assert!(!p2.to_bezpath().is_empty());
    }

    #[test]
    fn scene_node_clip_builder() {
        let node = SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 10.0, 10.0),
            FillStrokeStyle::fill(Color::BLACK),
        ))
        .with_clip(Clip::circle(Point::new(5.0, 5.0), 3.0));
        assert!(node.clip.is_some());
        // no clip by default
        let n = SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            FillStrokeStyle::fill(Color::BLACK),
        ));
        assert!(n.clip.is_none());
    }
}

/// Ordering: ascending z_index with same-z stability.
mod ordering {
    use super::*;

    #[test]
    fn iter_ordered_sorts_z_ascending() {
        let mut scene = Scene::new(100.0, 100.0);
        scene.push_node(rect_node(0.0, 5));
        scene.push_node(rect_node(0.0, -3));
        scene.push_node(rect_node(0.0, 1));
        let zs: Vec<i32> = scene.iter_ordered().map(|n| n.z_index).collect();
        assert_eq!(zs, vec![-3, 1, 5]);
    }

    /// 已升序（`scene::build` 的常态）必须直通：不分配索引表。
    #[test]
    fn ordered_takes_the_allocation_free_path_when_already_sorted() {
        let nodes = vec![rect_node(1.0, 0), rect_node(2.0, 3), rect_node(3.0, 3)];
        let iter = SceneNode::ordered(&nodes);
        assert!(iter.order.is_none(), "已升序时不应分配索引表");
        assert_eq!(iter.len(), 3, "ExactSizeIterator 要报出剩余条数");
    }

    /// 调用方自己打乱顺序时才分配索引表，且仍然是稳定排序。
    #[test]
    fn ordered_sorts_and_stays_stable_when_input_is_unsorted() {
        let nodes = vec![rect_node(1.0, 5), rect_node(2.0, 0), rect_node(3.0, 0)];
        let iter = SceneNode::ordered(&nodes);
        assert!(iter.order.is_some());
        let xs: Vec<f64> = SceneNode::ordered(&nodes).map(rect_x).collect();
        assert_eq!(xs, vec![2.0, 3.0, 1.0], "同 z 保持声明顺序，z 升序");
    }

    #[test]
    fn ordered_is_stable_within_same_z() {
        // three nodes with the same z_index; use distinguishable x coordinates to verify
        // insertion order is preserved.
        let nodes = vec![rect_node(10.0, 0), rect_node(20.0, 0), rect_node(30.0, 0)];
        let xs: Vec<f64> = SceneNode::ordered(&nodes).map(rect_x).collect();
        assert_eq!(xs, vec![10.0, 20.0, 30.0]);
    }

    /// `z_index` 只在**同级**排序：默认层永远画在命名 layer 之下，即使它的 z 更大。
    #[test]
    fn z_index_does_not_cross_root_lists() {
        let mut scene = Scene::new(10.0, 10.0);
        scene.push_node(rect_node(1.0, 100)); // 默认层，z 很大
        scene.push_layer(Layer::new("top").with_nodes(vec![rect_node(2.0, -100)]));
        let drawn: Vec<f64> = scene
            .root_lists()
            .flat_map(|(nodes, _)| SceneNode::ordered(nodes).map(rect_x).collect::<Vec<_>>())
            .collect();
        assert_eq!(drawn, vec![1.0, 2.0], "layer 数组顺序优先于 z_index");
    }

    #[test]
    fn layer_iter_ordered_sorts_within_layer() {
        let layer = Layer::new("l").with_nodes(vec![rect_node(0.0, 5), rect_node(0.0, -2), rect_node(0.0, 1)]);
        let zs: Vec<i32> = layer.iter_ordered().map(|n| n.z_index).collect();
        assert_eq!(zs, vec![-2, 1, 5]);
    }
}

/// Scene metadata, grouping, layer loading, and queries.
mod scene {
    use super::*;

    #[test]
    fn scene_metadata_defaults_and_builders() {
        let scene = Scene::new(10.0, 20.0)
            .with_title("图表")
            .with_description("示例")
            .with_scale(2.0);
        assert_eq!(scene.title.as_deref(), Some("图表"));
        assert_eq!(scene.description.as_deref(), Some("示例"));
        assert_eq!(scene.scale, 2.0);
        let d = Scene::default();
        assert_eq!(d.scale, 1.0);
    }

    #[test]
    fn scene_node_group_and_push_group() {
        let group = SceneNode::group(vec![rect_node(0.0, 0), rect_node(0.0, 1)]);
        assert_eq!(group.children().unwrap().len(), 2);
        assert!(group.element().is_none(), "容器没有 leaf element");
        let mut scene = Scene::new(10.0, 10.0);
        scene.push_group(vec![rect_node(0.0, 0)]);
        assert!(scene.nodes[0].is_group());
    }

    /// 容器访问器（`is_group` / `children` / `children_mut`）与前后序遍历。
    #[test]
    fn container_accessors_and_traversal() {
        // group( leafA, group( leafB ) )
        let outer = SceneNode::group(vec![rect_node(0.0, 0), SceneNode::group(vec![rect_node(5.0, 0)])]);
        assert!(outer.is_group());
        assert_eq!(outer.children().map(|c| c.len()), Some(2));
        assert!(!outer.children().unwrap()[0].is_group());
        assert!(outer.children().unwrap()[1].is_group());
        // A leaf has no children.
        assert!(rect_node(0.0, 0).children().is_none());

        // Pre-order: outer, leafA, inner, leafB → 4 nodes.
        let mut visited = 0usize;
        outer.visit(&mut |_| visited += 1);
        assert_eq!(visited, 4);

        // Mutable access reaches nested containers.
        let mut outer = outer;
        outer.children_mut().unwrap()[1]
            .children_mut()
            .unwrap()
            .push(rect_node(9.0, 0));
        assert_eq!(outer.children().unwrap()[1].children().unwrap().len(), 2);
    }

    /// `visit_mut` 覆盖整棵子树（根容器 + 每个子节点）。
    #[test]
    fn visit_mut_reaches_every_node() {
        let mut outer = SceneNode::group(vec![rect_node(0.0, 0)]);
        let mut seen = 0usize;
        outer.visit_mut(&mut |_| seen += 1);
        assert_eq!(seen, 2, "根容器 + 1 个子节点");
    }

    /// `Scene::visit_nodes` 覆盖默认层与各 layer 的全部节点（含 Group 递归）。
    #[test]
    fn scene_visit_nodes_covers_default_and_layers() {
        let mut scene = Scene::new(20.0, 20.0);
        scene.push(rect_node(0.0, 0)); // 默认层：叶子
        scene.push_group(vec![rect_node(0.0, 0)]); // 默认层：Group + 子节点
        scene.push_layer(Layer::new("L").with_nodes(vec![rect_node(0.0, 0)]));
        let mut seen = 0usize;
        scene.visit_nodes(&mut |_| seen += 1);
        assert_eq!(seen, 1 + 1 + 1 + 1);
    }

    /// `Scene::root_lists` = 默认层 + 可见 layer（隐藏 layer 跳过），顺序与绘制一致。
    #[test]
    fn scene_root_lists_skip_hidden_layers() {
        let mut scene = Scene::new(20.0, 20.0);
        scene.push(rect_node(0.0, 0));
        scene.push_layer(Layer::new("a").with_nodes(vec![rect_node(0.0, 0)]));
        scene.push_layer(
            Layer::new("b")
                .with_nodes(vec![rect_node(0.0, 0), rect_node(1.0, 0)])
                .with_visible(false),
        );
        let sizes: Vec<usize> = scene.root_lists().map(|(n, _)| n.len()).collect();
        assert_eq!(sizes, vec![1, 1], "默认层 + 可见层 a；隐藏层 b 被跳过");
    }

    #[test]
    fn scene_push_layer_and_lookup() {
        let mut scene = Scene::new(100.0, 100.0);
        scene.push_layer(Layer::new("grid"));
        scene.push_layer(Layer::new("data").with_nodes(vec![rect_node(0.0, 0)]));
        assert_eq!(scene.layers().len(), 2);
        assert!(scene.layer("data").is_some());
        assert!(scene.layer("missing").is_none());
        scene.layer_mut("grid").unwrap().visible = false;
        assert!(!scene.layers[0].visible);
    }

    #[test]
    fn scene_default_has_empty_layers() {
        let scene = Scene::new(10.0, 10.0);
        assert!(scene.layers.is_empty());
    }
}

/// Layer defaults and builders.
mod layer {
    use super::*;

    #[test]
    fn layer_defaults_and_builders() {
        let layer = Layer::new("data").with_nodes(vec![rect_node(0.0, 1)]);
        assert_eq!(layer.name, "data");
        assert!(layer.visible);
        assert_eq!(layer.opacity, 1.0);
        assert!(layer.transform.is_none());
        assert_eq!(layer.nodes.len(), 1);

        let l2 = Layer::new("x")
            .with_visible(false)
            .with_opacity(0.5)
            .with_transform(Affine::translate((1.0, 2.0)));
        assert!(!l2.visible);
        assert_eq!(l2.opacity, 0.5);
        assert_eq!(l2.transform, Some(Affine::translate((1.0, 2.0))));
    }

    /// `Layer::scope()` 把 layer 属性映射成与节点一致的合成作用域（B：统一 scope 路径）。
    #[test]
    fn layer_scope_matches_its_attributes() {
        let layer = Layer::new("l").with_opacity(0.5);
        let s = layer.scope();
        assert_eq!(s.opacity, 0.5);
        assert_eq!(s.blend_mode, BlendMode::Normal);
        assert_eq!(s.name, Some("l"));
        assert!(s.clip.is_none() && s.filter.is_none() && s.mask.is_none());
        assert!(!s.is_identity());

        // 无名且全默认的 layer 不产生任何作用域。
        assert!(Layer::new("").scope().is_identity());
    }
}

/// 渐变：stop 采样与 sweep 的 spread 语义。
mod gradient {
    use super::*;

    fn ramp() -> Vec<GradientStop> {
        vec![
            GradientStop {
                offset: 0.0,
                color: Color::rgb(0, 0, 0),
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgb(255, 255, 255),
            },
        ]
    }

    #[test]
    fn sample_stops_interpolates_and_clamps() {
        let s = ramp();
        assert_eq!(sample_stops(&s, -1.0).r, 0);
        assert_eq!(sample_stops(&s, 0.0).r, 0);
        assert_eq!(sample_stops(&s, 0.5).r, 128);
        assert_eq!(sample_stops(&s, 2.0).r, 255);
    }

    #[test]
    fn sweep_ramp_honours_spread() {
        use std::f64::consts::{FRAC_PI_2, PI, TAU};
        let s = ramp();
        // 四分之一圈的 ramp。
        let g = SweepGradient::new(Point::ZERO, 0.0, FRAC_PI_2, s.clone());
        assert!(g.ramp_t(0.0).abs() < 1e-12);
        assert!((g.ramp_t(FRAC_PI_2) - 1.0).abs() < 1e-12);
        // Pad：范围外夹到端色。
        assert!((g.ramp_t(PI) - 1.0).abs() < 1e-12);
        assert_eq!(g.sample(0.0).r, 0);
        assert_eq!(g.sample(PI).r, 255);

        // Repeat：整周期回卷（π 恰好 2 个周期）。
        let rep = g.clone().with_spread(GradientSpread::Repeat);
        assert!(rep.ramp_t(PI).abs() < 1e-12);
        // Reflect：2.5 个周期处折回 0.5。
        let refl = g.with_spread(GradientSpread::Reflect);
        assert!((refl.ramp_t(1.25 * PI) - 0.5).abs() < 1e-12);

        // full() 覆盖整圈，且可直接作为 Fill。
        let full = SweepGradient::full(Point::ZERO, 0.0, s);
        assert!((full.end_angle - TAU).abs() < 1e-12);
        assert!(matches!(Fill::from(full), Fill::SweepGradient(_)));
    }
}

/// 色彩矩阵：预设、apply 与 compose。
mod color_matrix {
    use super::*;

    #[test]
    fn presets_and_apply() {
        let c = Color::rgba(0x20, 0x40, 0x60, 0xff);
        assert_eq!(ColorMatrix::IDENTITY.apply(c), c);
        assert!(ColorMatrix::IDENTITY.is_identity());
        // 单位参数的两条预设也不改变颜色（apply 里按字节取整，浮点噪声不影响）。
        assert!(ColorMatrix::saturate(1.0).is_identity());
        assert_eq!(ColorMatrix::saturate(1.0).apply(c), c);
        assert_eq!(ColorMatrix::hue_rotate(0.0).apply(c), c);

        // 灰度：三通道相等且等于 Rec.601 亮度，alpha 不变。
        let g = ColorMatrix::grayscale().apply(c);
        assert_eq!(g.r, g.g);
        assert_eq!(g.g, g.b);
        let lum = 0.213 * 32.0 + 0.715 * 64.0 + 0.072 * 96.0;
        assert!((f64::from(g.r) - lum).abs() <= 1.0, "got {}", g.r);
        assert_eq!(g.a, 255, "alpha 不受影响");

        // 亮度：逐通道 ×0.5。
        let b = ColorMatrix::brightness(0.5).apply(Color::rgb(0xff, 0x80, 0x00));
        assert_eq!((b.r, b.g, b.b), (128, 64, 0));
    }

    /// `then` 是「先 self 后 next」，且顺序不可交换。
    #[test]
    fn compose_in_order() {
        let c = Color::rgb(0xff, 0x00, 0x00);
        let tint_blue = ColorMatrix::tint(Color::rgb(0, 0, 255), 0.5);

        // 先混蓝再灰度：先得到 (128,0,128)，灰化为 36。
        let a = tint_blue.then(ColorMatrix::grayscale());
        assert_eq!(a.apply(c).r, 36);
        // 先灰度再混蓝：灰 54 → (27,27,155)。
        let b = ColorMatrix::grayscale().then(tint_blue);
        let out = b.apply(c);
        assert_eq!((out.r, out.g), (27, 27));
        assert_eq!(out.b, 155);

        // 与逐个 apply 等价。
        assert_eq!(a.apply(c), ColorMatrix::grayscale().apply(tint_blue.apply(c)));
    }

    #[test]
    fn tint_blends_toward_the_colour() {
        let out = ColorMatrix::tint(Color::rgb(0, 0, 255), 0.5).apply(Color::rgb(0xff, 0x00, 0x00));
        assert_eq!((out.r, out.g, out.b), (128, 0, 128));
        // amount = 0 恒等；amount = 1 全部变成目标色。
        assert_eq!(ColorMatrix::tint(Color::WHITE, 0.0).apply(Color::BLACK), Color::BLACK);
        assert_eq!(
            ColorMatrix::tint(Color::rgb(0x11, 0x22, 0x33), 1.0).apply(Color::BLACK),
            Color::rgb(0x11, 0x22, 0x33)
        );
    }
}

/// Image resource: SceneImage object-fit mapping and construction.
mod image {
    use super::*;

    fn img(w: u32, h: u32) -> SceneImage {
        let px = vec![0u8; (w * h * 4) as usize];
        SceneImage::from_rgba8(w, h, px).unwrap()
    }

    #[test]
    fn preserve_aspect_ratio_mapping() {
        let base = img(10, 10);
        assert_eq!(base.preserve_aspect_ratio(), "xMidYMid meet");
        assert_eq!(
            base.clone().with_object_fit(ObjectFit::Cover).preserve_aspect_ratio(),
            "xMidYMid slice"
        );
        assert_eq!(
            base.clone().with_object_fit(ObjectFit::Fill).preserve_aspect_ratio(),
            "none"
        );
        assert_eq!(
            base.clone().with_object_fit(ObjectFit::None).preserve_aspect_ratio(),
            "none"
        );
    }

    #[test]
    fn default_object_fit_is_contain() {
        assert_eq!(img(1, 1).object_fit, ObjectFit::Contain);
    }

    #[test]
    fn from_rgba8_validates_dimensions() {
        assert!(SceneImage::from_rgba8(4, 4, vec![0u8; 64]).is_some());
        // insufficient length → None.
        assert!(SceneImage::from_rgba8(4, 4, vec![0u8; 63]).is_none());
    }

    #[test]
    fn from_png_roundtrips() {
        let pm = crate::render::Pixmap::from_rgba8(2, 2, vec![255u8; 16]).unwrap();
        let png = pm.to_png();
        let img = SceneImage::from_png(&png).expect("有效 PNG 应可解码");
        assert_eq!(img.width(), 2);
        assert_eq!(img.height(), 2);
        assert_eq!(img.pixmap.pixels(), pm.pixels());
    }

    #[test]
    fn image_element_constructs() {
        let img = img(4, 4);
        let el = Element::image(img, Rect::new(0.0, 0.0, 10.0, 10.0));
        match &el {
            Element::Image { image, frame, opacity } => {
                assert_eq!(image.width(), 4);
                assert_eq!(image.height(), 4);
                assert_eq!(frame.width(), 10.0);
                assert_eq!(*opacity, 1.0);
            }
            _ => panic!("expected image"),
        }
    }
}
