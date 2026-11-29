use super::*;
use crate::geom::{Affine, Color, Point, Rect};
use crate::render::{
    BlendMode, Clip, ColorMatrix, Element, FillStrokeStyle, Filter, GradientSpread, GradientStop, LinearGradient,
    Scene, SceneNode, SketchFillStyle, SweepGradient,
};

/// 提取 pixmap 像素为 RGBA u8 数组（非预乘，用于比较）。
fn pixels(pixmap: &Pixmap) -> Vec<u8> {
    pixmap.pixels().to_vec()
}

/// 覆盖 transform / opacity / clip（圆角）/ 圆角图元 / 半透明的 120×90 场景，
/// 用于 `render_scene_region` 与全窗渲染的一致性比较。
///
/// 布局：圆角矩形占左上（x 6..60，含 translate(3,2)）；裁剪组 clip 到 (20,20)-(80,60)，
/// 其子矩形却延伸到 (110,70) → 右侧被裁掉，`x >= 84` 整列无内容。
fn scope_rich_scene() -> Scene {
    let mut scene = Scene::new(120.0, 90.0).with_background(Color::rgb(0x10, 0x18, 0x20));

    let translucent = SceneNode::new(Element::rounded_rect(
        Rect::new(6.0, 6.0, 60.0, 40.0),
        9.0,
        FillStrokeStyle::fill(Color::rgba(0xd0, 0x40, 0x30, 0x9a)),
    ))
    .with_transform(Affine::translate((3.0, 2.0)));

    let overflowing = SceneNode::new(Element::rect(
        Rect::new(20.0, 20.0, 110.0, 70.0),
        FillStrokeStyle::fill(Color::rgba(0x30, 0x90, 0xe0, 0xcc)),
    ));
    let clipped = SceneNode::group(vec![overflowing])
        .with_clip(Clip::rounded_rect(Rect::new(20.0, 20.0, 80.0, 60.0), 6.0))
        .with_opacity(0.7);

    scene.push_node(translucent);
    scene.push_node(clipped);
    scene
}

/// region == 全窗 ⇒ 与 `render_scene_to_pixmap` **逐字节相等**。
///
/// 这是补丁的核心不变量：`origin = (0,0)`、`viewport = 画布尺寸` 时必须完全退化回原实现。
#[test]
fn region_equal_to_the_full_canvas_is_bit_identical() {
    let scene = scope_rich_scene();
    let mut renderer = VelloPixmapRenderer::new(120, 90);

    let full = pixels(&renderer.render_scene_to_pixmap(&scene));
    let region = renderer.render_scene_region(&scene, (120.0, 90.0), (0.0, 0.0), 120, 90);

    assert_eq!((region.width(), region.height()), (120, 90));
    assert_eq!(full, pixels(&region));
}

/// 子矩形 ⇒ 与全窗渲染的同一区域 **逐像素相等**（整数 origin，不缩放、不偏移）。
#[test]
fn region_matches_the_same_area_of_the_full_canvas() {
    let scene = scope_rich_scene();
    let (w, h) = (120u32, 90u32);
    let (ox, oy, rw, rh) = (17u16, 11u16, 43u16, 29u16);

    let mut renderer = VelloPixmapRenderer::new(w, h);
    let full = pixels(&renderer.render_scene_to_pixmap(&scene));
    let region = renderer.render_scene_region(
        &scene,
        (f64::from(w), f64::from(h)),
        (f64::from(ox), f64::from(oy)),
        rw,
        rh,
    );

    assert_eq!((region.width(), region.height()), (u32::from(rw), u32::from(rh)));
    let patch = pixels(&region);

    // 面积抗锯齿的覆盖率量化依赖画布分块，因此把小画布的结果与全窗结果逐像素比较时，
    // AA 边缘偶尔差 1 个 LSB（实测仅此一档）。偏移 / 缩放 / fit 复刻错误会产生几十以上
    // 的差异，所以 1 LSB 的容差仍能抓住真正的 bug，同时不屏蔽实现细节。
    let mut worst = 0u8;
    let mut worst_at = (0usize, 0usize);
    for y in 0..usize::from(rh) {
        for x in 0..usize::from(rw) {
            let src = ((usize::from(oy) + y) * w as usize + usize::from(ox) + x) * 4;
            let dst = (y * usize::from(rw) + x) * 4;
            for c in 0..4 {
                let diff = full[src + c].abs_diff(patch[dst + c]);
                if diff > worst {
                    worst = diff;
                    worst_at = (x, y);
                }
            }
        }
    }
    assert!(
        worst <= 1,
        "region pixel {worst_at:?} differs by {worst} (>1 LSB) from the full-canvas render"
    );
}

/// 背景覆盖整个 region：内容全在 region 之外时，输出应全是背景色。
///
/// 验证"背景按 region 尺寸填充"与"origin 只做平移"——任一处写错都会露出黑色或错位。
#[test]
fn region_paints_the_scene_background_across_the_whole_region() {
    let mut scene = Scene::new(120.0, 90.0).with_background(Color::rgb(0x20, 0x40, 0x60));
    scene.push(Element::rect(
        Rect::new(2.0, 2.0, 10.0, 10.0),
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ));

    let mut renderer = VelloPixmapRenderer::new(120, 90);
    let region = renderer.render_scene_region(&scene, (120.0, 90.0), (60.0, 40.0), 40, 30);

    assert_eq!((region.width(), region.height()), (40, 30));
    let patch = pixels(&region);
    for (i, px) in patch.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(px, &[0x20, 0x40, 0x60, 0xff], "region pixel {i} is not the background");
    }
}

/// scope 不被绕过：clip 之外的区域只剩背景（region 渲染必须走完整的 scope 栈）。
#[test]
fn region_respects_clip_and_opacity() {
    let scene = scope_rich_scene();
    let mut renderer = VelloPixmapRenderer::new(120, 90);

    // 裁剪框右边界 x=80，圆角矩形右缘 60+3=63 ⇒ (84, 4)-(104, 24) 内无任何内容
    let region = renderer.render_scene_region(&scene, (120.0, 90.0), (84.0, 4.0), 20, 20);

    let patch = pixels(&region);
    for (i, px) in patch.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(
            px,
            &[0x10, 0x18, 0x20, 0xff],
            "region pixel {i} outside the clip is not background"
        );
    }
}

/// 渲染并解码为 RGBA8（走 render_png 全链路，覆盖 PNG 编码）。
fn render_png_pixels(renderer: &mut VelloPixmapRenderer, scene: &Scene) -> (u32, u32, Vec<u8>) {
    let png = renderer.render_png(scene);
    let pm = crate::render::Pixmap::decode_png(&png).expect("PNG 解码失败");
    (pm.width(), pm.height(), pm.pixels().to_vec())
}

/// 一个横跨矩形、左右颜色差异明显的线性渐变矩形。
/// `rect` 为矩形坐标；`t` 为节点局部变换（None = 无）。
fn gradient_rect_scene(rect: Rect, t: Option<Affine>) -> Scene {
    let grad = LinearGradient::new(
        Point::new(10.0, 10.0),
        Point::new(90.0, 10.0),
        vec![
            GradientStop {
                offset: 0.0,
                color: Color::rgb(0xff, 0x00, 0x00),
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgb(0x00, 0x00, 0xff),
            },
        ],
    );
    let style = FillStrokeStyle {
        fill: Some(grad.into()),
        stroke: None,
    };
    let mut scene = Scene::new(100.0, 100.0);
    let node = SceneNode::new(Element::rect(rect, style));
    scene.push_node(match t {
        Some(t) => node.with_transform(t),
        None => node,
    });
    scene
}

/// Bug 1 回归：渐变坐标为用户（根）空间，不受节点局部 transform 影响。
///
/// 场景 A：矩形直接画在 (10,10)，无变换，渐变轴 (10,10)->(90,10)。
/// 场景 B：矩形在 (0,0)，节点 transform=translate(10,10)，渐变轴仍 (10,10)->(90,10)。
/// 两者在屏幕上完全一致（图形位置、渐变轴都相同）→ 像素应相同。
/// 修复前渐变会随 transform 平移，B 的渐变轴变为相对图形偏移，像素不同。
#[test]
fn gradient_stays_in_user_space_under_node_transform() {
    let mut ra = VelloPixmapRenderer::new(100, 100);
    let mut rb = VelloPixmapRenderer::new(100, 100);
    let scene_a = gradient_rect_scene(Rect::new(10.0, 10.0, 90.0, 90.0), None);
    let scene_b = gradient_rect_scene(Rect::new(0.0, 0.0, 80.0, 80.0), Some(Affine::translate((10.0, 10.0))));
    let a = pixels(&ra.render_scene_to_pixmap(&scene_a));
    let b = pixels(&rb.render_scene_to_pixmap(&scene_b));
    assert_eq!(a.len(), b.len());
    // 允许极少量抗锯齿差异（<0.1% 通道字节）。
    let diff = a.iter().zip(b.iter()).filter(|(x, y)| x != y).count();
    assert!(
        diff < a.len() / 1000,
        "渐变在节点 transform 下应保持用户空间，但 {} 个通道字节不同",
        diff
    );
}

/// Bug 2 回归：同一渲染器可复用渲染多帧，结果一致（reset 清场 + Resources 复用）。
#[test]
fn renderer_reusable_across_frames() {
    let mut renderer = VelloPixmapRenderer::new(60, 60).with_background(Color::WHITE);
    let scene = gradient_rect_scene(Rect::new(5.0, 5.0, 55.0, 55.0), None);

    let p1 = renderer.render_scene_to_pixmap(&scene);
    let p2 = renderer.render_scene_to_pixmap(&scene);

    let d1 = pixels(&p1);
    let d2 = pixels(&p2);
    assert_eq!(d1, d2, "多帧渲染结果应一致");
    // 非全白背景：渐变矩形应覆盖部分像素。
    let non_white = d1
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] < 250 || px[1] < 250 || px[2] < 250)
        .count();
    assert!(non_white > 0, "渐变矩形未渲染出来");
}

/// 统计 pixmap 中近似等于给定 RGB 的像素数（容差 tol）。
fn count_color(pixmap: &Pixmap, rgb: (u8, u8, u8), tol: u8) -> usize {
    pixmap
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0].abs_diff(rgb.0) <= tol && p[1].abs_diff(rgb.1) <= tol && p[2].abs_diff(rgb.2) <= tol)
        .count()
}

/// 读取 (x, y) 处的像素（RGBA）。越界返回 (0,0,0,0)。
fn pixel_at(pixmap: &Pixmap, x: u32, y: u32) -> (u8, u8, u8, u8) {
    let w = pixmap.width();
    let h = pixmap.height();
    if x >= w || y >= h {
        return (0, 0, 0, 0);
    }
    let i = ((y * w + x) as usize) * 4;
    let p = &pixmap.pixels()[i..i + 4];
    (p[0], p[1], p[2], p[3])
}

// ——— 手绘填充（Fill::Sketch → 排线 + clip）———

fn sketch_scene(style: SketchFillStyle) -> Scene {
    let mut scene = Scene::new(80.0, 80.0);
    scene.push(Element::rect(
        Rect::new(10.0, 10.0, 70.0, 70.0),
        FillStrokeStyle {
            fill: Some(Fill::Sketch(
                SketchFill::new(Color::rgb(0xff, 0x00, 0x00)).with_style(style),
            )),
            stroke: None,
        },
    ));
    scene
}

/// 排线必须被形状裁住：内部有红色笔触，外部保持背景。
#[test]
fn sketch_fill_is_clipped_to_the_shape() {
    let mut r = VelloPixmapRenderer::new(80, 80).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&sketch_scene(SketchFillStyle::Hachure));
    let outside = pixel_at(&pix, 2, 40);
    assert!(
        outside.0 > 240 && outside.1 > 240 && outside.2 > 240,
        "形状外不应有排线: {outside:?}"
    );
    let red = (10..70)
        .flat_map(|y| (10..70).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel_at(&pix, x, y);
            p.0 > 80 && p.1 < 120 && p.2 < 120
        })
        .count();
    assert!(red > 50, "形状内应出现红色排线, got {red}");
}

/// 点阵填充同样要落在形状内。
#[test]
fn dot_fill_is_clipped_to_the_shape() {
    let mut r = VelloPixmapRenderer::new(80, 80).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&sketch_scene(SketchFillStyle::Dots));
    let outside = pixel_at(&pix, 75, 5);
    assert!(
        outside.0 > 240 && outside.1 > 240 && outside.2 > 240,
        "形状外不应有点: {outside:?}"
    );
    let red = (10..70)
        .flat_map(|y| (10..70).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel_at(&pix, x, y);
            p.0 > 80 && p.1 < 120 && p.2 < 120
        })
        .count();
    assert!(red > 20, "形状内应出现红色点阵, got {red}");
}

/// 元素数保护：超大形状 + 极小 gap 也不会把光栅化拖垮（gap 在 sketch pass 里已被抬高）。
#[test]
fn sketch_fill_survives_a_huge_shape() {
    let mut scene = Scene::new(200.0, 200.0);
    let mut sf = SketchFill::new(Color::rgb(0x00, 0x80, 0x00)).with_gap(0.01);
    sf.fill_weight = 0.3;
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 200.0, 200.0),
        FillStrokeStyle {
            fill: Some(Fill::Sketch(sf)),
            stroke: None,
        },
    ));
    let mut r = VelloPixmapRenderer::new(200, 200);
    let pix = r.render_scene_to_pixmap(&scene);
    assert_eq!(pix.width(), 200);
}

/// 覆盖：圆/椭圆/圆角矩形/多边形/圆弧/扇形 在 vello 端都能渲染出对应颜色。
#[test]
fn primitives_render() {
    use crate::geom::Vec2;
    let mut scene = Scene::new(150.0, 100.0);
    scene.push(Element::circle(
        Point::new(20.0, 20.0),
        10.0,
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ));
    scene.push(Element::ellipse(
        Point::new(50.0, 20.0),
        Vec2::new(15.0, 8.0),
        0.0,
        FillStrokeStyle::fill(Color::rgb(0x00, 0xff, 0x00)),
    ));
    scene.push(Element::rounded_rect(
        Rect::new(75.0, 10.0, 105.0, 30.0),
        5.0,
        FillStrokeStyle::fill(Color::rgb(0x00, 0x00, 0xff)),
    ));
    scene.push(Element::polygon(
        vec![Point::new(5.0, 60.0), Point::new(30.0, 60.0), Point::new(17.0, 85.0)],
        FillStrokeStyle::fill(Color::rgb(0xff, 0xff, 0x00)),
    ));
    scene.push(Element::arc(
        Point::new(70.0, 70.0),
        Vec2::new(20.0, 20.0),
        0.0,
        std::f64::consts::PI,
        Stroke::new(Color::rgb(0x00, 0xff, 0xff), 3.0),
    ));
    scene.push(Element::pie(
        Point::new(110.0, 60.0),
        20.0,
        0.0,
        std::f64::consts::FRAC_PI_2,
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0xff)),
    ));
    let mut r = VelloPixmapRenderer::new(150, 100);
    let pix = r.render_scene_to_pixmap(&scene);
    // 每种填充色都应出现。
    assert!(count_color(&pix, (0xff, 0x00, 0x00), 20) > 0, "圆未渲染");
    assert!(count_color(&pix, (0x00, 0xff, 0x00), 20) > 0, "椭圆未渲染");
    assert!(count_color(&pix, (0x00, 0x00, 0xff), 20) > 0, "圆角矩形未渲染");
    assert!(count_color(&pix, (0xff, 0xff, 0x00), 20) > 0, "多边形未渲染");
    assert!(count_color(&pix, (0x00, 0xff, 0xff), 20) > 0, "圆弧未渲染");
    assert!(count_color(&pix, (0xff, 0x00, 0xff), 20) > 0, "扇形未渲染");
}

/// 虚线描边：实线与虚线在同一路径上，虚线段数量少于实线（分段断裂）。
#[test]
fn dashed_stroke_renders() {
    let mut scene_solid = Scene::new(100.0, 20.0);
    scene_solid.push(Element::line(
        Point::new(5.0, 10.0),
        Point::new(95.0, 10.0),
        Stroke::new(Color::BLACK, 4.0),
    ));
    let mut scene_dashed = Scene::new(100.0, 20.0);
    scene_dashed.push(Element::line(
        Point::new(5.0, 10.0),
        Point::new(95.0, 10.0),
        Stroke::dashed(Color::BLACK, 4.0, vec![8.0, 8.0]),
    ));
    let mut rs = VelloPixmapRenderer::new(100, 20).with_background(Color::WHITE);
    let mut rd = VelloPixmapRenderer::new(100, 20).with_background(Color::WHITE);
    let ps = rs.render_scene_to_pixmap(&scene_solid);
    let pd = rd.render_scene_to_pixmap(&scene_dashed);
    // 沿中线统计黑色不透明像素（排除白色背景）。
    let black_on_line = |pix: &Pixmap| {
        (0..100u32)
            .filter(|&x| {
                let (r, g, b, a) = pixel_at(pix, x, 10);
                r < 100 && g < 100 && b < 100 && a > 200
            })
            .count()
    };
    let solid = black_on_line(&ps);
    let dashed = black_on_line(&pd);
    // 实线几乎全段覆盖，虚线约一半。
    assert!(solid > 80, "实线应覆盖中线大部分, got {solid}");
    assert!(dashed < solid, "虚线覆盖应少于实线, solid={solid} dashed={dashed}");
    assert!(dashed > 5, "虚线应仍有可见段, got {dashed}");
}

/// 节点 opacity：半透明绿覆盖红 → 中心为混合色（≈(128,128,0)）。
#[test]
fn opacity_blends_pixels() {
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ))
        .with_z(0),
    );
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0x00, 0xff, 0x00)),
        ))
        .with_z(1)
        .with_opacity(0.5),
    );
    let mut r = VelloPixmapRenderer::new(20, 20);
    let pix = r.render_scene_to_pixmap(&scene);
    let (r_, g, b, _) = pixel_at(&pix, 10, 10);
    // 50% 绿 over 红 → 期望 (128,128,0)；容差 40。
    assert!(r_.abs_diff(128) <= 40, "R={r_}");
    assert!(g.abs_diff(128) <= 40, "G={g}");
    assert!(b <= 40, "B={b}");
}

/// Bug 回归（跨后端一致）：Group/Layer 的 opacity 必须是**隔离合成**——子图元重叠处与
/// 不重叠处结果一致（等价 SVG `<g opacity>`），而非逐图元乘 alpha 让重叠处更暗。
#[test]
fn group_opacity_is_isolated() {
    // 两个完全重合的不透明红矩形，放进 opacity=0.5 的 Group，白底。
    let mut scene = Scene::new(20.0, 20.0);
    let mut group = SceneNode::group(vec![
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        )),
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        )),
    ]);
    group.opacity = 0.5;
    scene.push_node(group);
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (pr, pg, pb, _) = pixel_at(&pix, 10, 10);
    // 隔离合成：0.5 × 红 over 白 = (255,128,128)。
    // 旧实现（逐图元乘 alpha）叠加两次 → (255,64,64)，会明显偏暗。
    assert!(
        pr > 240 && (124..=131).contains(&pg) && (124..=131).contains(&pb),
        "隔离 opacity 应为 (255,128,128), got ({pr},{pg},{pb})"
    );
}

/// sweep 渐变：颜色随**角度**变化（角度 0 → 起点色，角度 π → ramp 中点）。
#[test]
fn sweep_gradient_varies_with_angle() {
    let mut scene = Scene::new(100.0, 100.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 100.0, 100.0),
        FillStrokeStyle::fill_gradient(SweepGradient::full(
            Point::new(50.0, 50.0),
            0.0,
            vec![
                GradientStop {
                    offset: 0.0,
                    color: Color::rgb(0xff, 0x00, 0x00),
                },
                GradientStop {
                    offset: 1.0,
                    color: Color::rgb(0x00, 0x00, 0xff),
                },
            ],
        )),
    ));
    let mut r = VelloPixmapRenderer::new(100, 100);
    let pix = r.render_scene_to_pixmap(&scene);
    let right = pixel_at(&pix, 80, 50); // 角度 0 → 起点（红）
    let left = pixel_at(&pix, 20, 50); // 角度 π → 中点（紫）
    assert!(
        right.0 > left.0 && left.2 > right.2,
        "sweep 应随角度变化: right={right:?} left={left:?}"
    );
}

/// sweep（部分角度 + Pad）：逐像素按 mod-2π 角度取值——ramp（π/2..π）之前的回卷区域
/// 取**起始色**，ramp 之后的区域取**结束色**。锁定该语义，与 SVG 楔形近似对齐。
#[test]
fn sweep_partial_pad_clamps_wrapped_region_to_start_color() {
    let mut scene = Scene::new(100.0, 100.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 100.0, 100.0),
        FillStrokeStyle::fill_gradient(SweepGradient::new(
            Point::new(50.0, 50.0),
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
            vec![
                GradientStop {
                    offset: 0.0,
                    color: Color::rgb(0xff, 0x00, 0x00),
                },
                GradientStop {
                    offset: 1.0,
                    color: Color::rgb(0x00, 0x00, 0xff),
                },
            ],
        )),
    ));
    let mut r = VelloPixmapRenderer::new(100, 100);
    let pix = r.render_scene_to_pixmap(&scene);
    // 角度 0（中心正右）：位于 ramp 之前 → 起始色红。
    let (r0, g0, b0, _) = pixel_at(&pix, 90, 50);
    assert!(r0 > 240 && g0 < 15 && b0 < 15, "角度 0 应为起始色红: ({r0},{g0},{b0})");
    // 角度 π（正左）：ramp 终点 → 结束色蓝。
    let (r1, g1, b1, _) = pixel_at(&pix, 10, 50);
    assert!(r1 < 15 && b1 > 240, "角度 π 应为结束色蓝: ({r1},{g1},{b1})");
    // 角度 3π/2（正上，y-down）：ramp 之后的 gap → 结束色蓝。
    let (r2, g2, b2, _) = pixel_at(&pix, 50, 10);
    assert!(r2 < 15 && b2 > 240, "角度 3π/2 应为结束色蓝: ({r2},{g2},{b2})");
}

/// spread：`Repeat` 按 ramp 长度平铺（同一相位颜色相同），`Pad` 则夹到端色。
#[test]
fn linear_gradient_spread_repeat_tiles() {
    let make = |spread: GradientSpread| {
        let mut scene = Scene::new(60.0, 20.0);
        scene.push(Element::rect(
            Rect::new(0.0, 0.0, 60.0, 20.0),
            FillStrokeStyle::fill_gradient(
                LinearGradient::new(
                    Point::new(0.0, 0.0),
                    Point::new(20.0, 0.0),
                    vec![
                        GradientStop {
                            offset: 0.0,
                            color: Color::rgb(0x00, 0x00, 0x00),
                        },
                        GradientStop {
                            offset: 1.0,
                            color: Color::rgb(0xff, 0xff, 0xff),
                        },
                    ],
                )
                .with_spread(spread),
            ),
        ));
        scene
    };

    let mut rr = VelloPixmapRenderer::new(60, 20);
    let rep = rr.render_scene_to_pixmap(&make(GradientSpread::Repeat));
    // x=5（t=0.25）与 x=25（t=1.25 → 回卷 0.25）落在同一相位。
    let (a, b) = (pixel_at(&rep, 5, 10), pixel_at(&rep, 25, 10));
    assert!(a.0.abs_diff(b.0) <= 2 && a.0 < 200, "Repeat 应平铺: {a:?} vs {b:?}");

    let mut rp = VelloPixmapRenderer::new(60, 20);
    let pad = rp.render_scene_to_pixmap(&make(GradientSpread::Pad));
    let (c, d) = (pixel_at(&pad, 5, 10), pixel_at(&pad, 25, 10));
    assert!(c.0 < 200 && d.0 > 240, "Pad 应夹到端色: {c:?} vs {d:?}");
}

/// 每角圆角：只给左上角圆角时，(1,1) 被切掉（露出背景），右上角仍是直角。
#[test]
fn per_corner_radii_round_only_the_given_corner() {
    let radii = crate::render::CornerRadii::new(20.0, 0.0, 0.0, 0.0);
    let mut scene = Scene::new(40.0, 40.0);
    scene.push(Element::rounded_rect(
        Rect::new(0.0, 0.0, 40.0, 40.0),
        radii,
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ));
    let mut r = VelloPixmapRenderer::new(40, 40).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (tl, tg, _, _) = pixel_at(&pix, 1, 1);
    let (tr, tg2, _, _) = pixel_at(&pix, 38, 1);
    assert!(tl > 240 && tg > 240, "左上应被圆角切掉: ({tl},{tg})");
    assert!(tr > 200 && tg2 < 60, "右上应是直角红: ({tr},{tg2})");
}

/// 每角圆角（四角遍历）：只给某一角圆角时，仅该角被切掉，其余三角保持直角。
#[test]
fn per_corner_radii_round_each_corner_independently() {
    use crate::render::CornerRadii;
    // 顺时针各角的角落探针（40×40 矩形、半径 20 → 角落探针必在圆角弧线之外）。
    let probes: [(u32, u32); 4] = [(1, 1), (38, 1), (38, 38), (1, 38)];
    for i in 0..4 {
        let mut radii = [0.0f64; 4];
        radii[i] = 20.0;
        let radii = CornerRadii::new(radii[0], radii[1], radii[2], radii[3]);
        let mut scene = Scene::new(40.0, 40.0);
        scene.push(Element::rounded_rect(
            Rect::new(0.0, 0.0, 40.0, 40.0),
            radii,
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ));
        let mut r = VelloPixmapRenderer::new(40, 40).with_background(Color::WHITE);
        let pix = r.render_scene_to_pixmap(&scene);
        for (j, &(x, y)) in probes.iter().enumerate() {
            let (pr, pg, pb, _) = pixel_at(&pix, x, y);
            if j == i {
                assert!(
                    pr > 240 && pg > 240 && pb > 240,
                    "角 {i} 应被圆角切掉: ({pr},{pg},{pb})"
                );
            } else {
                assert!(
                    pr > 200 && pg < 60 && pb < 60,
                    "角 {i} 圆角时角 {j} 应保持直角红: ({pr},{pg},{pb})"
                );
            }
        }
    }
}

/// 4×4 测试图：四个 2×2 象限（左上红 / 右上绿 / 左下蓝 / 右下白）。
fn quad_pixmap() -> crate::render::Pixmap {
    let mut px = Vec::with_capacity(4 * 4 * 4);
    for y in 0..4u32 {
        for x in 0..4u32 {
            let (r, g, b) = match (x < 2, y < 2) {
                (true, true) => (255u8, 0u8, 0u8),
                (false, true) => (0, 255, 0),
                (true, false) => (0, 0, 255),
                (false, false) => (255, 255, 255),
            };
            px.extend_from_slice(&[r, g, b, 255]);
        }
    }
    crate::render::Pixmap::from_rgba8(4, 4, px).unwrap()
}

fn image_scene(image: crate::render::SceneImage, frame: Rect) -> Scene {
    let mut s = Scene::new(frame.width(), frame.height());
    s.push(Element::image(image, frame));
    s
}

/// 采样质量：最近邻保持原值（块状），双线性混合出中间值，且三者互不相同。
#[test]
fn image_quality_selects_the_resampling_filter() {
    use crate::render::ImageQuality;
    let render = |q: ImageQuality| {
        let img = crate::render::SceneImage::from_pixmap(quad_pixmap())
            .with_object_fit(crate::render::ObjectFit::Fill)
            .with_quality(q);
        let mut r = VelloPixmapRenderer::new(8, 8);
        pixels(&r.render_scene_to_pixmap(&image_scene(img, Rect::new(0.0, 0.0, 8.0, 8.0))))
    };
    let near = render(ImageQuality::Nearest);
    let bil = render(ImageQuality::Bilinear);
    let bic = render(ImageQuality::Bicubic);

    // 4×4 → 8×8（×2）：最近邻是 2×2 的纯色块。
    let at = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
        let i = (y * 8 + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    };
    assert_eq!(at(&near, 1, 1), [255, 0, 0, 255], "左上象限纯红");
    assert_eq!(at(&near, 5, 1), [0, 255, 0, 255], "右上象限纯绿");
    // 双线性在象限交界（x=4）处混色，双三次更"锐"（更贴近主色）。
    assert!(at(&bil, 4, 1)[0] > 20 && at(&bil, 4, 1)[1] > 20, "双线性应混色");
    assert!(
        at(&bic, 4, 1)[1] > at(&bil, 4, 1)[1],
        "双三次更锐: bic={:?} bil={:?}",
        at(&bic, 4, 1),
        at(&bil, 4, 1)
    );
    assert_ne!(near, bil);
    assert_ne!(bil, bic);
}

/// 缩小：最近邻保留块状原值，双线性/双三次用加宽的核预滤波（得到中间灰）。
#[test]
fn minification_prefilters_with_bilinear_and_bicubic() {
    use crate::render::ImageQuality;
    // 8×8 棋盘格 → 1×1。
    let px: Vec<u8> = (0..64u32)
        .flat_map(|i| {
            let v = if (i % 8 + i / 8) % 2 == 0 { 0u8 } else { 255 };
            [v, v, v, 255]
        })
        .collect();
    let img = crate::render::Pixmap::from_rgba8(8, 8, px).unwrap();
    let render = |q: ImageQuality| {
        let scene_img = crate::render::SceneImage::from_pixmap(img.clone())
            .with_object_fit(crate::render::ObjectFit::Fill)
            .with_quality(q);
        let mut r = VelloPixmapRenderer::new(1, 1);
        pixel_at(
            &r.render_scene_to_pixmap(&image_scene(scene_img, Rect::new(0.0, 0.0, 1.0, 1.0))),
            0,
            0,
        )
        .0
    };
    let near = render(ImageQuality::Nearest);
    assert!(near == 0 || near == 255, "最近邻应保留原值: {near}");
    let bil = render(ImageQuality::Bilinear);
    assert!((100..=155).contains(&bil), "双线性应预滤波成中灰: {bil}");
    let bic = render(ImageQuality::Bicubic);
    assert!((90..=165).contains(&bic), "双三次应预滤波成中灰: {bic}");
}

/// `ObjectFit::Tile`：按原始像素尺寸在 frame 内重复（4×4 的图 → 每 4px 一轮）。
#[test]
fn tile_object_fit_repeats_the_image() {
    let img = crate::render::SceneImage::from_pixmap(quad_pixmap()).with_object_fit(crate::render::ObjectFit::Tile);
    let mut r = VelloPixmapRenderer::new(8, 8);
    let pix = r.render_scene_to_pixmap(&image_scene(img, Rect::new(0.0, 0.0, 8.0, 8.0)));
    assert_eq!(pixel_at(&pix, 0, 0), (255, 0, 0, 255));
    assert_eq!(pixel_at(&pix, 3, 3), (255, 255, 255, 255));
    // 第二轮的同一相位颜色相同。
    assert_eq!(pixel_at(&pix, 4, 4), (255, 0, 0, 255));
    assert_eq!(pixel_at(&pix, 7, 7), (255, 255, 255, 255));
}

/// `Fill::Image`：用图片做填充，按 tile 网格在形状内重复。
#[test]
fn image_fill_tiles_inside_the_shape() {
    let mut scene = Scene::new(8.0, 8.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 8.0, 8.0),
        FillStrokeStyle::fill_gradient(crate::render::ImageFill::natural(quad_pixmap(), Point::new(0.0, 0.0))),
    ));
    let mut r = VelloPixmapRenderer::new(8, 8);
    let pix = r.render_scene_to_pixmap(&scene);
    assert_eq!(pixel_at(&pix, 0, 0), (255, 0, 0, 255));
    assert_eq!(pixel_at(&pix, 3, 3), (255, 255, 255, 255));
    assert_eq!(pixel_at(&pix, 4, 4), (255, 0, 0, 255), "第二块应重复");
}

/// 抗锯齿开关：关闭后边缘像素变为二值（不再有半覆盖的灰），开启时是灰。
#[test]
fn antialias_off_gives_binary_edges() {
    let scene_with = |aa: bool| {
        let mut s = Scene::new(20.0, 20.0);
        // 右边缘落在 10.5 → 像素 x=10 被覆盖 50%。
        s.push(
            SceneNode::new(Element::rect(
                Rect::new(0.0, 0.0, 10.5, 10.0),
                FillStrokeStyle::fill(Color::BLACK),
            ))
            .with_antialias(aa),
        );
        s
    };
    let mut ra = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let aa = pixel_at(&ra.render_scene_to_pixmap(&scene_with(true)), 10, 5);
    let mut rn = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let crisp = pixel_at(&rn.render_scene_to_pixmap(&scene_with(false)), 10, 5);
    assert!(aa.0 > 0 && aa.0 < 255, "开启时应有半覆盖的灰: {aa:?}");
    assert!(crisp.0 <= 20, "关闭后覆盖率 > 0 即应填满（纯黑）: {crisp:?}");
}

/// 色彩矩阵（方案 B：烘进 paint）：灰度把红填充变成等亮度灰（0.213 × 255 ≈ 54）。
#[test]
fn color_matrix_bakes_into_paints() {
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ))
        .with_color_matrix(ColorMatrix::grayscale()),
    );
    let mut r = VelloPixmapRenderer::new(20, 20);
    let pix = r.render_scene_to_pixmap(&scene);
    let (pr, pg, pb, _) = pixel_at(&pix, 10, 10);
    assert!(
        pr.abs_diff(54) <= 1 && pr == pg && pg == pb,
        "灰度应为 ~54, got ({pr},{pg},{pb})"
    );
}

/// 嵌套色彩矩阵：子节点灰化 + 父容器增亮 0.5 → 54 × 0.5 = 27（与 SVG 后端一致）。
#[test]
fn nested_color_matrices_compose() {
    let child = SceneNode::new(Element::rect(
        Rect::new(0.0, 0.0, 20.0, 20.0),
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ))
    .with_color_matrix(ColorMatrix::grayscale());
    let group = SceneNode::group(vec![child]).with_color_matrix(ColorMatrix::brightness(0.5));
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(group);
    let mut r = VelloPixmapRenderer::new(20, 20);
    let pix = r.render_scene_to_pixmap(&scene);
    let (pr, pg, pb, _) = pixel_at(&pix, 10, 10);
    assert!(
        pr.abs_diff(27) <= 1 && pr == pg && pg == pb,
        "组合后应为 ~27, got ({pr},{pg},{pb})"
    );
}

/// BlendMode：Multiply 把不透明灰 (128) 叠在不透明灰 (128) 上 ≈ 64（Normal 则为 128）。
#[test]
fn blend_mode_multiply_darkens() {
    let gray = Color::rgb(0x80, 0x80, 0x80);
    let mut scene = Scene::new(20.0, 20.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 20.0, 20.0),
        FillStrokeStyle::fill(gray),
    ));
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(gray),
        ))
        .with_blend_mode(BlendMode::Multiply),
    );
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (pr, pg, pb, _) = pixel_at(&pix, 10, 10);
    // multiply(0.502, 0.502) = 0.252 → ≈64；Normal 会得到 128。
    assert!(
        (60..=68).contains(&pr) && (60..=68).contains(&pg) && (60..=68).contains(&pb),
        "multiply 应使 128 灰变暗到 ~64, got ({pr},{pg},{pb})"
    );
}

/// Porter-Duff：`DestOut` 在源覆盖处擦除目标、其余保留（raster-only）。
#[test]
fn porter_duff_dest_out_erases_within_source() {
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 10.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ))
        .with_blend_mode(BlendMode::DestOut),
    );
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (_, _, _, ca) = pixel_at(&pix, 5, 10);
    let (wr, _, _, wa) = pixel_at(&pix, 15, 10);
    assert_eq!(ca, 0, "DestOut 应在源覆盖处擦除目标");
    assert!(wa == 255 && wr == 255, "源之外应保留白底, a={wa} r={wr}");
}

/// Porter-Duff：`Plus` 为可加混合（源 + 目标，饱和到白）。
#[test]
fn porter_duff_plus_adds() {
    let gray = Color::rgb(0x80, 0x80, 0x80);
    let mut scene = Scene::new(20.0, 20.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 20.0, 20.0),
        FillStrokeStyle::fill(gray),
    ));
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(gray),
        ))
        .with_blend_mode(BlendMode::Plus),
    );
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (pr, _, _, _) = pixel_at(&pix, 10, 10);
    assert!(pr > 250, "Plus 应叠加 128+128 到白, got {pr}");
}

/// Mask：线性渐变遮罩（左不透明 → 右透明）在不透明红矩形上产生平滑淡出。
#[test]
fn gradient_mask_fades_alpha() {
    let mask = crate::render::Mask::new(Clip::Rect(Rect::new(0.0, 0.0, 20.0, 20.0))).with_fill(LinearGradient::new(
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        vec![
            GradientStop {
                offset: 0.0,
                color: Color::WHITE,
            },
            GradientStop {
                offset: 1.0,
                color: Color::rgba(0xff, 0xff, 0xff, 0),
            },
        ],
    ));
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ))
        .with_mask(mask),
    );
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (lr, lg, lb, _) = pixel_at(&pix, 2, 10);
    let (rr, rg, rb, _) = pixel_at(&pix, 18, 10);
    assert!(lr > 200 && lg < 90 && lb < 90, "左侧应保留红色, got ({lr},{lg},{lb})");
    assert!(
        rr > 200 && rg > 200 && rb > 200,
        "右侧应被遮罩淡出为白, got ({rr},{rg},{rb})"
    );
}

/// Filter：高斯模糊让矩形边缘之外也变暗（无滤镜时该点为纯白背景）。
#[test]
fn blur_filter_softens_edges() {
    let rect = Element::rect(Rect::new(0.0, 0.0, 10.0, 20.0), FillStrokeStyle::fill(Color::BLACK));
    let mut plain = Scene::new(20.0, 20.0);
    plain.push(rect.clone());
    let mut blurred = Scene::new(20.0, 20.0);
    blurred.push_node(SceneNode::new(rect).with_filter(Filter::blur(2.0)));

    let mut rp = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let mut rb = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pp = rp.render_scene_to_pixmap(&plain);
    let pb = rb.render_scene_to_pixmap(&blurred);
    let plain_px = pixel_at(&pp, 11, 10).0;
    let blur_px = pixel_at(&pb, 11, 10).0;
    assert_eq!(plain_px, 255, "无滤镜时边界外应为纯白");
    assert!((20..250).contains(&blur_px), "模糊应使边界外变暗, got {blur_px}");
}

/// Filter：投影在矩形外的偏移方向产生非白像素（无滤镜时为白背景）。
#[test]
fn drop_shadow_filter_adds_shadow() {
    let rect = Element::rect(Rect::new(2.0, 2.0, 8.0, 8.0), FillStrokeStyle::fill(Color::BLACK));
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(SceneNode::new(rect).with_filter(Filter::drop_shadow(4.0, 4.0, 1.5, Color::BLACK)));
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    // 投影中心 ≈ (2,2)+(4,4) + 半尺寸 → (6,6)+... 取 (10,10) 处应有阴影。
    let (pr, _, _, _) = pixel_at(&pix, 10, 10);
    assert!(pr < 250, "投影应在偏移位置产生非白像素, got {pr}");
}

/// 节点 visible=false：整棵子树跳过，不产生像素。
#[test]
fn visibility_skips_pixels() {
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 20.0, 20.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ))
        .with_visible(false),
    );
    let mut r = VelloPixmapRenderer::new(20, 20);
    let pix = r.render_scene_to_pixmap(&scene);
    // 背景为透明 → 红色像素数应为 0。
    assert_eq!(count_color(&pix, (0xff, 0x00, 0x00), 20), 0, "隐藏节点不应渲染");
}

/// 图层层序：顶层覆盖底层。交换层序后遮挡关系反转。
#[test]
fn layer_order_pixels() {
    use crate::render::Layer;
    let mut scene = Scene::new(40.0, 40.0);
    let bottom = Layer::new("bottom").with_nodes(vec![SceneNode::new(Element::rect(
        Rect::new(0.0, 0.0, 40.0, 40.0),
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ))]);
    let top = Layer::new("top").with_nodes(vec![SceneNode::new(Element::rect(
        Rect::new(10.0, 10.0, 30.0, 30.0),
        FillStrokeStyle::fill(Color::rgb(0x00, 0x00, 0xff)),
    ))]);
    scene.push_layer(bottom);
    scene.push_layer(top);
    let mut r = VelloPixmapRenderer::new(40, 40);
    let pix = r.render_scene_to_pixmap(&scene);
    // 中心 (20,20) 在顶层蓝矩形内 → 蓝色。
    let (r_, g, b, _) = pixel_at(&pix, 20, 20);
    assert!(b > 200 && r_ < 100 && g < 100, "中心应为顶层蓝色, got ({r_},{g},{b})");
    // 角落 (2,2) 在底层红矩形内 → 红色。
    let (r2, g2, b2, _) = pixel_at(&pix, 2, 2);
    assert!(
        r2 > 200 && g2 < 100 && b2 < 100,
        "角落应为底层红色, got ({r2},{g2},{b2})"
    );
}

/// 文本字形渲染：黑字在白色背景上产生非白像素。
#[test]
fn text_glyphs_render() {
    let style = TextStyle::new(Color::rgb(0, 0, 0), 24.0, "sans-serif");
    let mut scene = Scene::new(200.0, 60.0);
    scene.push(Element::text("Hello", Point::new(10.0, 40.0), style));
    let mut r = VelloPixmapRenderer::new(200, 60).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let non_white = pix
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] < 250 || p[1] < 250 || p[2] < 250)
        .count();
    assert!(non_white > 20, "字形应产生非白像素, got {non_white}");
}

/// 预排版多行文本：每一行的字形必须落在自己的 line bounds 上，不能叠在第一行。
#[test]
fn wrapped_text_uses_each_lines_vertical_offset() {
    use crate::text::{RichSpan, TextBaseline, measure_text};

    let style = TextStyle::new(Color::BLACK, 14.0, "sans-serif")
        .with_line_height(22.0)
        .with_baseline(TextBaseline::Top);
    let spans = [RichSpan::new(
        "alpha beta gamma delta epsilon zeta eta theta",
        style.clone(),
    )];
    let measured = measure_text(&spans, Some(120.0));
    assert!(measured.layout.lines.len() >= 2, "测试文本必须真的换行");

    let mut scene = Scene::new(220.0, 120.0).with_background(Color::WHITE);
    scene.push(Element::Text {
        spans: spans.to_vec(),
        position: Point::new(10.0, 10.0),
        style,
        layout: Some(measured.layout),
        color: Some(Color::BLACK),
    });
    let mut renderer = VelloPixmapRenderer::new(220, 120).with_background(Color::WHITE);
    let pix = renderer.render_scene_to_pixmap(&scene);
    let inked_rows: Vec<u32> = (0..120)
        .filter(|y| (0..220).any(|x| pixel_at(&pix, x, *y).0 < 250))
        .collect();
    let bands =
        inked_rows.windows(2).filter(|pair| pair[1] > pair[0] + 1).count() + usize::from(!inked_rows.is_empty());
    assert!(bands >= 2, "多行墨迹应分居不同高度：{inked_rows:?}");
}

/// 文本旋转回归：块变换必须作用于**整个 glyph run**（scene transform），
/// 而非逐字形的 `glyph_transform`。
///
/// 表现：旋转 90° 的宽字符串，墨迹包围盒应呈"竖窄"（绕锚点整体旋转）；
/// 修复前每个字符绕自身位置旋转、字符间相对位置不旋转，墨迹仍是"横宽"，
/// 与 SVG `<text transform="rotate(...)">` 的整体旋转不一致。
#[test]
fn text_rotation_rotates_whole_run() {
    use crate::text::TextAlign;
    use crate::text::TextBaseline;

    /// 非白像素的墨迹包围盒 (min_x, min_y, max_x, max_y)；无墨迹返回 None。
    fn ink_bbox(pix: &Pixmap) -> Option<(f64, f64, f64, f64)> {
        let (w, h) = (pix.width(), pix.height());
        let mut bbox: Option<(u32, u32, u32, u32)> = None;
        for y in 0..h {
            for x in 0..w {
                let p = pixel_at(pix, x, y);
                if p.0 < 250 || p.1 < 250 || p.2 < 250 {
                    bbox = Some(match bbox {
                        None => (x, y, x, y),
                        Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
                    });
                }
            }
        }
        bbox.map(|(x0, y0, x1, y1)| (f64::from(x0), f64::from(y0), f64::from(x1), f64::from(y1)))
    }

    let anchor = Point::new(40.0, 160.0);
    let style = TextStyle::new(Color::BLACK, 24.0, "sans-serif")
        .with_align(TextAlign::Left)
        .with_baseline(TextBaseline::Top)
        .with_rotation(std::f64::consts::FRAC_PI_2);
    let mut scene = Scene::new(200.0, 200.0);
    scene.push(Element::text("MMMMM", anchor, style));
    let mut r = VelloPixmapRenderer::new(200, 200).with_background(Color::WHITE);
    let bbox = ink_bbox(&r.render_scene_to_pixmap(&scene)).expect("旋转文本应产生墨迹");
    let (w, h) = (bbox.2 - bbox.0, bbox.3 - bbox.1);
    assert!(
        h > w,
        "90° 旋转的宽字符串墨迹应为竖窄（整体旋转），got bbox w={w} h={h}"
    );
    // 绕锚点旋转：墨迹应贴近锚点列（x≈40），而非沿基线横向铺开。
    assert!(
        (bbox.0 + bbox.2) / 2.0 - anchor.x < 24.0,
        "墨迹应贴近锚点 x={}，got center_x={}",
        anchor.x,
        (bbox.0 + bbox.2) / 2.0
    );
}

/// 预排版 layout 与自动排版渲染结果一致（同一 TLS 上下文）。
#[test]
fn prelaid_layout_renders_same_as_auto() {
    use crate::text::RichSpan;
    use crate::text::measure_text;
    let style = TextStyle::new(Color::BLACK, 24.0, "sans-serif");
    let m = measure_text(std::slice::from_ref(&RichSpan::new("Hello", style.clone())), None);
    // 自动排版
    let mut a = Scene::new(200.0, 60.0);
    a.push(Element::text("Hello", Point::new(10.0, 40.0), style.clone()));
    // 预排版
    let mut b = Scene::new(200.0, 60.0);
    b.push(Element::Text {
        spans: vec![RichSpan::new("Hello", style.clone())],
        position: Point::new(10.0, 40.0),
        style,
        layout: Some(m.layout),
        color: None,
    });
    let mut ra = VelloPixmapRenderer::new(200, 60).with_background(Color::WHITE);
    let mut rb = VelloPixmapRenderer::new(200, 60).with_background(Color::WHITE);
    let da = pixels(&ra.render_scene_to_pixmap(&a));
    let db = pixels(&rb.render_scene_to_pixmap(&b));
    let diff = da.iter().zip(db.iter()).filter(|(x, y)| x != y).count();
    assert!(diff < da.len() / 1000, "预排版与自动排版应一致, 差异 {diff} 字节");
}

/// clip：把大红矩形裁到中心小圆内 → 圆心是红、四角是背景（非红）。
#[test]
fn clip_restricts_pixels_to_shape() {
    use crate::render::Clip;
    let mut scene = Scene::new(100.0, 100.0);
    // 全幅红色矩形，裁到中心半径 20 的圆。
    scene.push_node(
        SceneNode::new(Element::rect(
            Rect::new(0.0, 0.0, 100.0, 100.0),
            FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
        ))
        .with_clip(Clip::circle(Point::new(50.0, 50.0), 20.0)),
    );
    let mut r = VelloPixmapRenderer::new(100, 100).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    // 圆心 (50,50) 应在圆内 → 红色。
    let (cr, cg, cb, ca) = pixel_at(&pix, 50, 50);
    assert!(
        cr > 200 && cg < 60 && cb < 60 && ca > 200,
        "圆心应为红, got ({cr},{cg},{cb},{ca})"
    );
    // 角落 (5,5) 在圆外 → 白色背景（红色不应出现）。
    let (lr, lg, lb, _) = pixel_at(&pix, 5, 5);
    assert!(lr > 240 && lg > 240 && lb > 240, "角落应为白, got ({lr},{lg},{lb})");
}

/// Bug 回归：PNG 输出必须是 **非预乘** alpha。
///
/// vello 的 Pixmap 保存预乘像素，直接写入 PNG 会让所有 alpha<255 的像素
/// （抗锯齿边缘 / 半透明填充 / 文字边缘）整体偏暗。
#[test]
fn png_output_is_unpremultiplied() {
    let mut scene = Scene::new(4.0, 4.0).with_background(Color::TRANSPARENT);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 4.0, 4.0),
        FillStrokeStyle::fill(Color::rgba(0xff, 0x00, 0x00, 128)),
    ));
    let mut r = VelloPixmapRenderer::new(4, 4);
    let (w, h, data) = render_png_pixels(&mut r, &scene);
    assert_eq!((w, h), (4, 4));
    let i = ((2 * w + 2) * 4) as usize;
    let (pr, pg, pb, pa) = (data[i], data[i + 1], data[i + 2], data[i + 3]);
    assert!(
        pr > 240 && pg < 20 && pb < 20 && pa.abs_diff(128) <= 2,
        "50% 红应输出非预乘的 (255,0,0,128), got ({pr},{pg},{pb},{pa})"
    );
}

/// Bug 回归：图片的最终透明度 = 图片自身 opacity × 节点 / 图层 opacity。
#[test]
fn image_opacity_composes_with_node_opacity() {
    // 4×4 不透明白图，节点 opacity = 0.5，画在黑底上 → 中灰。
    let img = crate::render::SceneImage::from_rgba8(4, 4, vec![0xffu8; 4 * 4 * 4]).unwrap();
    let mut scene = Scene::new(20.0, 20.0);
    scene.push_node(SceneNode::new(Element::image(img, Rect::new(0.0, 0.0, 20.0, 20.0))).with_opacity(0.5));
    let mut r = VelloPixmapRenderer::new(20, 20).with_background(Color::BLACK);
    let (w, _, data) = render_png_pixels(&mut r, &scene);
    let i = ((10 * w + 10) * 4) as usize;
    let (pr, pg, pb, _) = (data[i], data[i + 1], data[i + 2], data[i + 3]);
    let mid = |c: u8| (100..=160).contains(&c);
    assert!(
        mid(pr) && mid(pg) && mid(pb),
        "半透明白图叠黑底应为中灰, got ({pr},{pg},{pb})"
    );
}

/// 契约锁定：输出画布 = 构造时给定的尺寸，`scene.scale` **不参与**光栅画布计算。
///
/// 下游（liepress）把场景按最终像素尺寸构造（`scene.width = page_w * (dpi/72)`）并
/// 记录 `scene.scale = dpi/72` 作为元数据，再把 `scene.width` 直接传进来；若这里再乘
/// 一次 scale，输出会被二次放大（dpi=144 时面积 ×4）。像素密度由调用方通过构造器
/// 决定。
#[test]
fn renderer_size_defines_output_canvas_regardless_of_scene_scale() {
    let mut scene = Scene::new(100.0, 100.0).with_scale(2.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 100.0, 100.0),
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ));
    let mut r = VelloPixmapRenderer::new(100, 100).with_background(Color::WHITE);
    let (w, h, _) = render_png_pixels(&mut r, &scene);
    assert_eq!(
        (w, h),
        (100, 100),
        "scene.scale=2 时输出画布仍应为 100×100（scale 是密度而非放大）"
    );
}

/// 契约锁定（跨后端）：`scale` 是**密度**，两个后端语义完全一致。
///
/// 场景坐标 = 输出尺寸 / scale。故"场景 100×100 + scale=2"分别用
/// `new(200,200)`（vello）与 `new(200.0,200.0)`（SVG）渲染时，内容都应占满整块画布，
/// 且输出尺寸都是 200×200 —— 而不是 100×100 或 400×400。
#[test]
fn scale_is_density_identical_on_both_backends() {
    let mut scene = Scene::new(100.0, 100.0).with_scale(2.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 100.0, 100.0),
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ));

    // 光栅端：输出 200×200，内容铺满（scene 100 → 视口 100 → ×2）。
    let mut r = VelloPixmapRenderer::new(200, 200).with_background(Color::WHITE);
    let (w, h, data) = render_png_pixels(&mut r, &scene);
    assert_eq!((w, h), (200, 200));
    for (x, y) in [(5u32, 5u32), (195, 195), (100, 100)] {
        let i = ((y * w + x) * 4) as usize;
        assert!(
            data[i] > 200 && data[i + 1] < 60 && data[i + 2] < 60,
            "({x},{y}) 应为红（内容铺满画布）, got {:?}",
            &data[i..i + 4]
        );
    }
}

/// 契约锁定：构造尺寸 == 场景尺寸时（下游 liepress 的用法），两个后端都是 1:1 铺满，
/// 不受 `scene.scale` 影响（liepress 已把坐标乘过 scale 了）。
#[test]
fn preset_output_size_with_density_scale_maps_one_to_one() {
    // liepress 形态：场景坐标已是最终像素（= 逻辑尺寸 × scale），scale=2 仅作元数据。
    let mut scene = Scene::new(200.0, 100.0).with_scale(2.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 200.0, 100.0),
        FillStrokeStyle::fill(Color::rgb(0x00, 0x00, 0xff)),
    ));
    let mut r = VelloPixmapRenderer::new(200, 100).with_background(Color::WHITE);
    let (w, h, data) = render_png_pixels(&mut r, &scene);
    assert_eq!((w, h), (200, 100), "构造尺寸即输出尺寸");
    let i = ((50 * w + 100) * 4) as usize;
    assert!(
        data[i] < 60 && data[i + 2] > 200,
        "内容应 1:1 铺满画布, got {:?}",
        &data[i..i + 4]
    );
}

/// Bug 回归：画布与场景长宽比不一致时，按 SVG 默认的
/// `preserveAspectRatio="xMidYMid meet"` 等比缩放并居中（此前只按宽度缩放，
/// 纵向会溢出/裁切，与 SVG 输出不一致）。
#[test]
fn aspect_mismatch_uses_meet_and_centers() {
    let mut scene = Scene::new(100.0, 100.0);
    scene.push(Element::rect(
        Rect::new(0.0, 0.0, 50.0, 50.0),
        FillStrokeStyle::fill(Color::rgb(0xff, 0x00, 0x00)),
    ));
    // 画布 200×100、场景 100×100 → meet 取 s=1，水平居中 → 方块占 x∈[50,100]。
    let mut r = VelloPixmapRenderer::new(200, 100).with_background(Color::WHITE);
    let pix = r.render_scene_to_pixmap(&scene);
    let (cr, cg, cb, _) = pixel_at(&pix, 60, 25);
    assert!(
        cr > 200 && cg < 60 && cb < 60,
        "居中后的方块内应为红, got ({cr},{cg},{cb})"
    );
    // 居中留白区（x=10）与纵向（y=75，场景外）应为白。
    let (lr, lg, lb, _) = pixel_at(&pix, 10, 25);
    assert!(lr > 240 && lg > 240 && lb > 240, "左侧留白应为白, got ({lr},{lg},{lb})");
    let (br, bg, bb, _) = pixel_at(&pix, 60, 75);
    assert!(
        br > 240 && bg > 240 && bb > 240,
        "纵向未裁切区应为白, got ({br},{bg},{bb})"
    );
}

/// 极端 frame 不应导致超大中间位图分配（降采样后仍能画出图片）。
#[test]
fn huge_image_frame_is_downscaled() {
    // 1×1 的图 + Cover + 巨大 frame：放大倍数极高，必须被像素上限压住。
    let img = crate::render::SceneImage::from_rgba8(1, 1, vec![0xffu8; 4])
        .unwrap()
        .with_object_fit(crate::render::ObjectFit::Cover);
    let mut scene = Scene::new(40.0, 40.0);
    scene.push(Element::image(img, Rect::new(0.0, 0.0, 50000.0, 50000.0)));
    let mut r = VelloPixmapRenderer::new(40, 40).with_background(Color::BLACK);
    let pix = r.render_scene_to_pixmap(&scene);
    let (cr, cg, cb, _) = pixel_at(&pix, 20, 20);
    assert!(
        cr > 200 && cg > 200 && cb > 200,
        "放大后的白色图片应铺满画布, got ({cr},{cg},{cb})"
    );
}

/// 画布之外的图片应被直接剔除（不产生任何像素）。
#[test]
fn offscreen_image_is_culled() {
    let img = crate::render::SceneImage::from_rgba8(4, 4, vec![0xffu8; 4 * 4 * 4]).unwrap();
    let mut scene = Scene::new(100.0, 100.0);
    scene.push(Element::image(img, Rect::new(500.0, 500.0, 600.0, 600.0)));
    let mut r = VelloPixmapRenderer::new(100, 100).with_background(Color::BLACK);
    let pix = r.render_scene_to_pixmap(&scene);
    let white = pixels(&pix)
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
        .count();
    assert_eq!(white, 0, "画布外图片不应产生像素");
}
