//! 虚拟列表：只挂载窗口内的行，滚动后按逻辑下标重绑。

use weaveui::dom::{Element, Length, NodeData, WidgetId};
use weaveui::runtime::{NoHost, Runtime};
use weaveui::widget::{Component, Ctx, VirtualList, VirtualListAction};

const TOTAL: usize = 1000;
const ROW_HEIGHT: f64 = 32.0;
const VIEWPORT: f64 = 160.0;

#[derive(Default)]
struct Host {
    list: Option<VirtualList>,
    select_to: Option<Option<usize>>,
    selected: Option<usize>,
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

    fn tick(&mut self, _dt: f64, cx: &mut Ctx<'_>) {
        if let Some(select) = self.select_to.take()
            && let Some(list) = &self.list
        {
            list.select(cx, select);
        }
    }

    fn on_child_action(&mut self, _from: WidgetId, action: &mut dyn std::any::Any, _cx: &mut Ctx<'_>) -> bool {
        let Some(VirtualListAction::Selected(index)) = action.downcast_ref::<VirtualListAction>() else {
            return false;
        };
        self.selected = Some(*index);
        true
    }
}

fn mount() -> (Runtime, WidgetId) {
    let mut runtime = Runtime::new(320, 240);
    let handle = runtime.mount(Host::default());
    (runtime, handle.id)
}

fn frame(runtime: &mut Runtime) {
    let mut host = NoHost::default();
    runtime.run_frame(&mut host, 1.0 / 60.0);
}

fn scroll_center(runtime: &mut Runtime, id: WidgetId) {
    let root = runtime.component_mut::<Host>(id).expect("宿主存在").list().root;
    let bounds = runtime.store().get(root).expect("列表已布局").layout().bounds();
    runtime.pointer_move(
        (bounds.min_x() + bounds.max_x()) / 2.0,
        (bounds.min_y() + bounds.max_y()) / 2.0,
    );
}

fn visible_start(runtime: &Runtime, root: Element) -> usize {
    let top = runtime.store().children(root)[0];
    (runtime.store().get(top).expect("占位块存在").layout().bounds().height() / ROW_HEIGHT) as usize
}

fn row_for(runtime: &Runtime, list: &VirtualList, index: usize) -> Option<Element> {
    let expected = format!("row {index}");
    (0..list.pool_len()).find_map(|slot| {
        let row = list.row_slot(slot)?;
        let node = runtime.store().get(row)?;
        if node.style().layout.display == weaveui::dom::Display::None {
            return None;
        }
        let label = node.child_nodes()[0];
        match runtime.store().get(label)?.data() {
            NodeData::Text { content, .. } if content.as_ref() == expected => Some(row),
            _ => None,
        }
    })
}

#[test]
fn only_the_window_is_mounted() {
    let (mut runtime, id) = mount();
    frame(&mut runtime);

    let root = runtime.component_mut::<Host>(id).expect("宿主存在").list().root;
    assert_eq!(visible_start(&runtime, root), 0, "初始窗口从第一行开始");
    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list();
    assert_eq!(list.pool_len(), 7, "只挂可见行 + 缓冲");
    let children = runtime.store().children(root).len();
    assert_eq!(children, 1 + 7 + 1, "顶部占位 + 行池 + 底部占位");
}

#[test]
fn wheel_scrolls_the_window_and_rebinds_rows() {
    let (mut runtime, id) = mount();
    frame(&mut runtime);
    let root = runtime.component_mut::<Host>(id).expect("宿主存在").list().root;
    let first_before = {
        let list = runtime.component_mut::<Host>(id).expect("宿主存在").list().clone();
        row_for(&runtime, &list, 0).expect("第一行已挂")
    };

    scroll_center(&mut runtime, id);
    frame(&mut runtime);
    runtime.wheel(0.0, 2.0 * ROW_HEIGHT);
    frame(&mut runtime);

    assert_eq!(visible_start(&runtime, root), 2, "滚动两行后窗口前移");
    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list().clone();
    let first_after = row_for(&runtime, &list, 2).expect("第 2 行已挂");
    assert_eq!(first_before, first_after, "行节点被复用而不是重建");
}

#[test]
fn selection_is_logical_and_survives_scrolling() {
    let (mut runtime, id) = mount();
    runtime.component_mut::<Host>(id).expect("宿主存在").select_to = Some(Some(500));
    frame(&mut runtime);
    assert_eq!(
        runtime.component_mut::<Host>(id).unwrap().selected,
        None,
        "程序化选中不发点击动作"
    );
    let root = runtime.component_mut::<Host>(id).expect("宿主存在").list().root;
    assert_eq!(visible_start(&runtime, root), 0);

    scroll_center(&mut runtime, id);
    frame(&mut runtime);
    runtime.wheel(0.0, 500.0 * ROW_HEIGHT);
    frame(&mut runtime);

    let list = runtime.component_mut::<Host>(id).expect("宿主存在").list().clone();
    let row = row_for(&runtime, &list, 500).expect("选中行已挂");
    let background = runtime.store().get(row).expect("行存在").style().visual.background;
    assert_ne!(background, weaveui::geom::Color::TRANSPARENT, "选中行必须有背景色");
}

#[test]
fn click_maps_back_to_the_logical_index() {
    let (mut runtime, id) = mount();
    frame(&mut runtime);
    let row = {
        let list = runtime.component_mut::<Host>(id).expect("宿主存在").list().clone();
        row_for(&runtime, &list, 3).expect("第 3 行已挂")
    };
    let center = runtime.store().get(row).expect("行存在").layout().bounds().center();
    runtime.pointer_down(center.x, center.y);
    runtime.pointer_up(center.x, center.y);
    frame(&mut runtime);
    assert_eq!(
        runtime.component_mut::<Host>(id).expect("宿主存在").selected,
        Some(3),
        "命中行返回逻辑下标，而不是池槽位"
    );
}
