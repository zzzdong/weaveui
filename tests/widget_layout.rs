//! 布局与容器：间距、Grid、链式 child、Select 宽度与可选 PNG 探针。

#![allow(unused_imports)]

mod common;

use common::*;
use std::cell::Cell;
use std::rc::Rc;

use weaveui::dom::*;
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::*;
#[derive(Default)]
struct OverlayOnBuild;

impl Component for OverlayOnBuild {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.open_overlay(OverlaySpec::centered());
        root
    }
}

#[test]
fn unmount_closes_overlays_owned_by_the_widget() {
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(OverlayOnBuild).id;
    assert_eq!(runtime.store().overlays().len(), 1);
    assert!(runtime.unmount(id));
    assert!(runtime.store().overlays().is_empty(), "浮层是独立根，卸载必须显式收掉");
}

#[derive(Default)]
struct ReversedNumber {
    number: Option<InputNumber>,
}

impl Component for ReversedNumber {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.number = Some(InputNumber::build(cx, root, 15.0, 10.0, 0.0, 0.0));
        root
    }
}

#[test]
fn input_number_accepts_a_reversed_range_without_panicking() {
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(ReversedNumber::default()).id;
    let input = runtime
        .component_mut::<ReversedNumber>(id)
        .unwrap()
        .number
        .as_ref()
        .unwrap()
        .input_root();
    assert_eq!(number_value(&runtime, input), 10.0, "反向量程按升序夹取");
}

#[derive(Default)]
struct GapRow {
    a: Element,
    b: Element,
}

impl Component for GapRow {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let layout = LayoutStyle {
            width: Length::px(100.0),
            direction: weaveui::dom::FlexDirection::Row,
            justify_content: weaveui::dom::JustifyContent::SpaceBetween,
            gap: weaveui::geom::Size::new(10.0, 0.0),
            ..LayoutStyle::default()
        };
        cx.set_layout(root, layout);
        let item = LayoutStyle {
            width: Length::px(20.0),
            ..LayoutStyle::default()
        };
        self.a = cx.div_in(root);
        self.b = cx.div_in(root);
        cx.set_layout(self.a, item);
        cx.set_layout(self.b, item);
        Button::build(cx, self.a, "A");
        Button::build(cx, self.b, "B");
        root
    }
}

#[test]
fn space_between_accounts_for_the_row_gap() {
    let mut runtime = Runtime::new(200, 200);
    let id = runtime.mount(GapRow::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let (a_id, b_id) = {
        let row = runtime.component_mut::<GapRow>(id).unwrap();
        (row.a, row.b)
    };
    let a = runtime.store().get(a_id).unwrap().layout().bounds();
    let b = runtime.store().get(b_id).unwrap().layout().bounds();
    assert!((a.x0 - 0.0).abs() < 0.5, "首项贴左边：{a:?}");
    assert!((b.x0 - 80.0).abs() < 0.5, "gap 不能把末项推出容器：{b:?}");
}

#[derive(Default)]
struct GridHost {
    cells: [Element; 3],
}

impl Component for GridHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.edit_layout(root, |layout| layout.width = Length::px(200.0));
        let grid = Grid::build(cx, root, &[GridTrackSize::Px(60.0), GridTrackSize::Fr(1.0)]).with_gap(cx, 8.0, 4.0);
        for cell in &mut self.cells {
            *cell = cx.create_child(grid.root, NodeData::Div);
        }
        Grid::span_all(cx, self.cells[2], 2);
        root
    }
}

#[test]
fn grid_widget_places_and_spans_cells() {
    let mut runtime = Runtime::new(240, 160);
    let id = runtime.mount(GridHost::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let cells = runtime.component_mut::<GridHost>(id).unwrap().cells;
    let bounds: Vec<_> = cells
        .iter()
        .map(|cell| runtime.store().get(*cell).unwrap().layout().bounds())
        .collect();
    assert!((bounds[0].x0 - 0.0).abs() < 0.5, "首列起点：{:?}", bounds[0]);
    assert!((bounds[0].width() - 60.0).abs() < 0.5, "固定列宽");
    assert!((bounds[1].x0 - 68.0).abs() < 0.5, "列间距必须计入起点");
    assert!((bounds[1].width() - 132.0).abs() < 0.5, "fr 吃掉剩余宽度");
    assert!((bounds[2].x0 - 0.0).abs() < 0.5, "跨列项回到首列");
    assert!((bounds[2].width() - 200.0).abs() < 0.5, "跨列项占满整行");
}

#[derive(Default)]
struct ChainedHost {
    cells: [Element; 3],
}

impl Component for ChainedHost {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        let detached = cx.create(NodeData::Div);
        self.cells[2] = detached;
        Column::build(cx, root, 0.0)
            .child(cx, |cx, column| {
                self.cells[0] = cx.create_child(column, NodeData::Div);
            })
            .child(cx, |cx, column| {
                self.cells[1] = Row::build(cx, column, 0.0).root;
            })
            .child_element(cx, detached);
        root
    }
}

#[test]
fn containers_support_chained_child_building() {
    let mut runtime = Runtime::new(200, 160);
    let handle = runtime.mount(ChainedHost::default());
    let id = handle.id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let column_root = runtime.store().children(handle.root)[0];
    let children = runtime.store().children(column_root).to_vec();
    let cells = runtime.component_mut::<ChainedHost>(id).unwrap().cells;
    assert_eq!(
        children, cells,
        "链式 child 与 child_element 都按加入顺序挂载：{children:?} vs {cells:?}"
    );
}

#[test]
fn select_probe_png() {
    if std::env::var_os("WEAVEUI_SELECT_PROBE").is_none() {
        return;
    }
    struct Probe;
    impl Component for Probe {
        fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
            let root = cx.create(NodeData::Div);
            cx.edit_layout(root, |layout| {
                layout.width = Length::px(260.0);
                layout.height = Length::px(120.0);
                layout.padding = weaveui::geom::Edges::all(20.0);
            });
            let select = Select::build(cx, root, &["Alpha option", "Beta option"], Some(0));
            select.open(cx);
            root
        }
    }
    let mut runtime = Runtime::new(260, 120);
    runtime.mount(Probe);
    runtime.run_frame(&mut NoHost::default(), 0.016);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/out");
    std::fs::create_dir_all(&dir).expect("创建目录");
    let out = dir.join("select_probe.png");
    std::fs::write(&out, runtime.frame().to_png()).expect("写 PNG");
    println!("wrote {}", out.display());
}

#[derive(Default)]
struct SizedPicker {
    select: Option<Select>,
}

impl Component for SizedPicker {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        self.select = Some(Select::build(cx, root, &["Alpha", "Beta"], Some(0)).with_width(cx, 240.0));
        root
    }

    fn sync(&mut self, _cx: &mut Ctx<'_>) {}
}

#[test]
fn select_width_survives_sync() {
    let mut runtime = Runtime::new(300, 160);
    let id = runtime.mount(SizedPicker::default()).id;
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 0.016);
    let trigger = runtime
        .component_mut::<SizedPicker>(id)
        .unwrap()
        .select
        .as_ref()
        .unwrap()
        .root;
    let bounds = runtime.store().get(trigger).unwrap().layout().bounds();
    assert!(
        (bounds.width() - 240.0).abs() < 0.5,
        "sync 不得把宽度回滚到默认值：{bounds:?}"
    );
}

#[derive(Default)]
struct BasisInAutoColumn {
    child: Element,
}

impl Component for BasisInAutoColumn {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.create(NodeData::Div);
        cx.set_layout(
            root,
            LayoutStyle {
                width: Length::px(120.0),
                direction: FlexDirection::Column,
                ..LayoutStyle::default()
            },
        );
        self.child = cx.create_child(root, NodeData::Div);
        cx.set_layout(
            self.child,
            LayoutStyle {
                height: Length::px(100.0),
                flex_basis: Length::px(30.0),
                ..LayoutStyle::default()
            },
        );
        root
    }
}

#[test]
fn explicit_flex_basis_wins_when_parent_main_axis_is_auto() {
    let mut runtime = Runtime::new(300, 200);
    let id = runtime.mount(BasisInAutoColumn::default()).id;
    runtime.run_frame(&mut NoHost::default(), 0.016);
    let child = runtime.component_mut::<BasisInAutoColumn>(id).unwrap().child;
    let height = runtime.store().get(child).unwrap().layout().bounds().height();
    assert!(
        (height - 30.0).abs() < 0.5,
        "父容器主轴 Auto 时子项的显式 flex-basis 应优先于 height：{height}"
    );
}
