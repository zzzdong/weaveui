//! 虚拟列表：只挂载窗口内的行，滚动后按逻辑下标重绑。

use weaveui::dom::{Element, EventFlow, Length, RawCommand, UiEvent};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::{Component, Ctx, VirtualList};

const TOTAL: usize = 1000;
const ROW_HEIGHT: f64 = 32.0;
const VIEWPORT: f64 = 160.0;

#[derive(Default)]
struct Host {
    list: Option<VirtualList>,
    /// 下一帧 tick 时应用的选中项（测试驱动用）。
    select_to: Option<Option<usize>>,
}

impl Host {
    fn items() -> Vec<String> {
        (0..TOTAL).map(|index| format!("row {index}")).collect()
    }

    fn list(&self) -> &VirtualList {
        self.list.as_ref().expect("列表已建")
    }
}

impl Component for Host {
    fn build(&mut self, cx: &mut Ctx<'_>) -> Element {
        let root = cx.div();
        cx.edit_layout(root, |layout| {
            layout.width = Length::px(240.0);
            layout.height = Length::px(VIEWPORT);
        });
        let items = Self::items();
        let refs: Vec<&str> = items.iter().map(String::as_str).collect();
        self.list = Some(VirtualList::build(cx, root, &refs, ROW_HEIGHT, VIEWPORT));
        root
    }

    fn on(&mut self, event: &UiEvent, cx: &mut Ctx<'_>) -> EventFlow {
        self.list
            .as_mut()
            .map_or(EventFlow::Pass, |list| list.on_event(event, cx))
    }

    fn command(&mut self, command: &RawCommand, cx: &mut Ctx<'_>) -> bool {
        self.list.as_mut().is_some_and(|list| list.on_command(command, cx))
    }

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        if let Some(select) = self.select_to.take()
            && let Some(list) = &mut self.list
        {
            list.select(cx, select);
        }
    }

    fn sync(&mut self, cx: &mut Ctx<'_>) {
        if let Some(list) = &mut self.list {
            list.sync(cx);
        }
    }
}

fn mount() -> (Runtime, weaveui::id::WidgetId) {
    let mut runtime = Runtime::new(320, 240);
    let handle = runtime.mount(Host::default());
    (runtime, handle.id)
}

fn frame(runtime: &mut Runtime) {
    runtime.run_frame(&mut NoHost::default(), 1.0 / 60.0);
}

fn scroll_center(runtime: &mut Runtime, id: weaveui::id::WidgetId) {
    let root = runtime.component_mut::<Host>(id).expect("宿主存在").list().root;
    let bounds = runtime.store().get(root).expect("列表已布局").layout().bounds();
    runtime.pointer_move(
        (bounds.min_x() + bounds.max_x()) / 2.0,
        (bounds.min_y() + bounds.max_y()) / 2.0,
    );
}

#[test]
fn only_the_window_is_mounted() {
    let (mut runtime, id) = mount();
    frame(&mut runtime);

    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list();
    let range = list.visible_range();
    assert_eq!(range.start, 0, "初始窗口从第一行开始");
    // 视口 160 / 行高 32 = 5 行，加 2 行缓冲。
    assert_eq!(range.len(), 7, "只挂可见行 + 缓冲");

    let root = list.root;
    let children = runtime.store().children(root).len();
    assert_eq!(children, 1 + 7 + 1, "顶部占位 + 行池 + 底部占位");
}

#[test]
fn wheel_scrolls_the_window_and_rebinds_rows() {
    let (mut runtime, id) = mount();
    frame(&mut runtime);
    let root = runtime.component_mut::<Host>(id).expect("宿主存在").list().root;
    let first_row_before = runtime
        .component_mut::<Host>(id)
        .expect("宿主存在")
        .list()
        .row_root(0)
        .expect("第一行已挂");

    scroll_center(&mut runtime, id);
    frame(&mut runtime);
    runtime.wheel(0.0, 2.0 * ROW_HEIGHT);
    frame(&mut runtime);

    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list();
    assert_eq!(list.visible_range().start, 2, "滚动两行后窗口前移");

    // 池中第一个节点没变，但它绑定的逻辑行变了。
    let first_row_after = list.row_root(2).expect("第 2 行已挂");
    assert_eq!(first_row_before, first_row_after, "行节点被复用而不是重建");
    let label = runtime.store().get(first_row_after).expect("行节点存在").child_nodes()[0];
    let text = match runtime.store().get(label).expect("标签存在").data() {
        weaveui::dom::NodeData::Text { content, .. } => content.to_string(),
        other => panic!("行标签应为 Text，实际 {other:?}"),
    };
    assert_eq!(text, "row 2", "复用行的内容已重绑到新下标");
    assert!(runtime.store().get(root).is_some());
}

#[test]
fn selection_is_logical_and_survives_scrolling() {
    let (mut runtime, id) = mount();
    runtime.component_mut::<Host>(id).expect("宿主存在").select_to = Some(Some(500));
    frame(&mut runtime);

    // 选中项远在窗口之外：窗口不变，选中状态记在逻辑下标上。
    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list();
    assert_eq!(list.selected(), Some(500));
    assert_eq!(list.visible_range().start, 0);

    // 滚到选中项附近，窗口重绑后该行带着选中样式。
    scroll_center(&mut runtime, id);
    frame(&mut runtime);
    runtime.wheel(0.0, 500.0 * ROW_HEIGHT);
    frame(&mut runtime);

    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list();
    let range = list.visible_range();
    assert!(range.contains(&500), "选中项进入窗口：{range:?}");
    let row = list.row_root(500).expect("选中行已挂");
    let brand = runtime.component_mut::<Host>(id).expect("宿主存在").list().selected();
    assert_eq!(brand, Some(500));
    let background = runtime.store().get(row).expect("行存在").visual().background;
    assert_ne!(background, weaveui::geom::Color::TRANSPARENT, "选中行必须有背景色");
}

#[test]
fn click_maps_back_to_the_logical_index() {
    let (mut runtime, id) = mount();
    frame(&mut runtime);

    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list();
    let row = list.row_root(3).expect("第 3 行已挂");
    let index = list.index_of(row);
    assert_eq!(index, Some(3), "命中行返回逻辑下标，而不是池槽位");
}
