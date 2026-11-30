//! 简易 Grid 求解器：表单型二维对齐，复用 `FlexNode` 树与写回链路。
//!
//! 只支持行优先自动放置、`px / fr / auto` 列轨道、隐式行、行列 `gap`、
//! 跨列 / 跨行与基本对齐；不做命名区域、subgrid、`minmax()` / `repeat()`。

use crate::dom::{GridTrackSize, GridTracks};

use super::flex_node::FlexNode;
use super::measure::MeasureProvider;
use super::types::*;

#[derive(Debug, Clone, Copy)]
struct Cell {
    row: usize,
    col: usize,
    rows: usize,
    cols: usize,
}

/// 在 `FlexNode::layout_impl` 里按 `Display::Grid` 分派进来。
pub(crate) fn layout_grid(
    node: &mut FlexNode,
    parent_width: f64,
    parent_height: f64,
    parent_direction: Direction,
    action: LayoutAction,
    measures: &dyn MeasureProvider,
) {
    let dir = node.resolve_direction(parent_direction);
    node.layout_result.direction = dir;
    node.resolve_style_values();

    if action != LayoutAction::Layout {
        measure_only(node, dir, measures);
        return;
    }

    let columns = if node.style.grid_columns.is_empty() {
        1
    } else {
        node.style.grid_columns.len().min(GridTracks::MAX)
    };
    let cells = place_children(node, columns);
    let rows = cells.iter().map(|cell| cell.row + cell.rows).max().unwrap_or(1);
    let measured = measure_children(node, dir, measures);

    let pb_x = node.get_padding_and_border(FlexDirection::Row);
    let pb_y = node.get_padding_and_border(FlexDirection::Column);
    let avail_w = available(
        node.style.dim[0],
        parent_width - node.get_margin(FlexDirection::Row),
        pb_x,
    );
    let avail_h = available(
        node.style.dim[1],
        parent_height - node.get_margin(FlexDirection::Column),
        pb_y,
    );

    let widths = solve_columns(node, columns, &cells, &measured, avail_w);
    let mut heights = solve_rows(node, rows, &cells, &measured, avail_h);
    let offset_x = track_offset(node.style.justify_content, &widths, node.style.grid_gap.width, avail_w);
    let offset_y = track_offset(node.style.align_content, &heights, node.style.grid_gap.height, avail_h);
    if node.style.align_content == FlexAlign::Stretch && is_defined(avail_h) {
        stretch_rows(&mut heights, avail_h, node.style.grid_gap.height);
    }

    let origin_x = node.get_start_padding_and_border(FlexDirection::Row) + offset_x;
    let origin_y = node.get_start_padding_and_border(FlexDirection::Column) + offset_y;
    let aligns: Vec<FlexAlign> = (0..node.children.len()).map(|index| item_align(node, index)).collect();
    for (index, child) in node.children.iter_mut().enumerate() {
        let cell = cells[index];
        let cell_w = span_size(&widths, cell.col, cell.cols, node.style.grid_gap.width);
        let cell_h = span_size(&heights, cell.row, cell.rows, node.style.grid_gap.height);
        let align = aligns[index];
        let (measured_w, measured_h) = measured[index];
        let stretch_x = matches!(align, FlexAlign::Stretch);
        let stretch_y = matches!(align, FlexAlign::Stretch);
        let target_w = if stretch_x { cell_w } else { measured_w.max(0.0) };
        let target_h = if stretch_y { cell_h } else { measured_h.max(0.0) };
        child.layout(target_w, target_h, dir, measures);

        let actual_w = child.get_width().max(0.0);
        let actual_h = child.get_height().max(0.0);
        let x = origin_x
            + track_start(&widths, cell.col, node.style.grid_gap.width)
            + align_offset(align, cell_w, actual_w);
        let y = origin_y
            + track_start(&heights, cell.row, node.style.grid_gap.height)
            + align_offset(align, cell_h, actual_h);
        child.set_layout_start_position(FlexDirection::Row, x);
        child.set_layout_start_position(FlexDirection::Column, y);
        child.set_layout_end_position(FlexDirection::Row, cell_w - actual_w);
        child.set_layout_end_position(FlexDirection::Column, cell_h - actual_h);
    }

    let content_w = total_size(&widths, node.style.grid_gap.width);
    let content_h = total_size(&heights, node.style.grid_gap.height);
    let width = if is_defined(node.style.dim[0]) {
        node.style.dim[0]
    } else {
        content_w + pb_x
    };
    let height = if is_defined(node.style.dim[1]) {
        node.style.dim[1]
    } else {
        content_h + pb_y
    };
    node.set_layout_dimension(FlexDirection::Row, width.max(0.0));
    node.set_layout_dimension(FlexDirection::Column, height.max(0.0));
}

/// 仅测量：Grid 被 flex 父节点当作叶子测量时，给出内容尺寸即可。
fn measure_only(node: &mut FlexNode, dir: Direction, measures: &dyn MeasureProvider) {
    let measured = measure_children(node, dir, measures);
    let columns = if node.style.grid_columns.is_empty() {
        1
    } else {
        node.style.grid_columns.len()
    };
    let cells = place_children(node, columns);
    let rows = cells.iter().map(|cell| cell.row + cell.rows).max().unwrap_or(1);
    let mut width = 0.0;
    let mut height = 0.0;
    for c in 0..columns {
        width += measured
            .iter()
            .zip(&cells)
            .filter(|(_, cell)| cell.col <= c && c < cell.col + cell.cols)
            .map(|((w, _), cell)| w / cell.cols as f64)
            .fold(0.0, f64::max);
    }
    for r in 0..rows {
        height += measured
            .iter()
            .zip(&cells)
            .filter(|(_, cell)| cell.row <= r && r < cell.row + cell.rows)
            .map(|((_, h), cell)| h / cell.rows as f64)
            .fold(0.0, f64::max);
    }
    width += node.style.grid_gap.width * columns.saturating_sub(1) as f64;
    height += node.style.grid_gap.height * rows.saturating_sub(1) as f64;
    node.set_layout_dimension(
        FlexDirection::Row,
        width + node.get_padding_and_border(FlexDirection::Row),
    );
    node.set_layout_dimension(
        FlexDirection::Column,
        height + node.get_padding_and_border(FlexDirection::Column),
    );
}

/// 行优先自动放置：跳过已占用格，放不下就换行。
fn place_children(node: &FlexNode, columns: usize) -> Vec<Cell> {
    let mut occupied: Vec<Vec<bool>> = Vec::new();
    let mut out = Vec::with_capacity(node.children.len());
    let mut row = 0usize;
    let mut col = 0usize;
    for child in &node.children {
        let cols = (child.style.grid_item.column_span.max(1) as usize).min(columns);
        let rows = child.style.grid_item.row_span.max(1) as usize;
        loop {
            while occupied.len() <= row + rows {
                occupied.push(vec![false; columns]);
            }
            if col + cols <= columns && (col..col + cols).all(|c| !occupied[row][c]) {
                break;
            }
            col += 1;
            if col + cols > columns {
                col = 0;
                row += 1;
            }
        }
        for cells_in_row in occupied.iter_mut().skip(row).take(rows) {
            for slot in cells_in_row.iter_mut().skip(col).take(cols) {
                *slot = true;
            }
        }
        out.push(Cell { row, col, rows, cols });
        col += cols;
        if col >= columns {
            col = 0;
            row += 1;
        }
    }
    out
}

/// 先用无约束布局量一遍子项，拿到 auto/fr 轨道的内容尺寸。
fn measure_children(node: &mut FlexNode, dir: Direction, measures: &dyn MeasureProvider) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(node.children.len());
    for child in &mut node.children {
        child.layout(VALUE_UNDEFINED, VALUE_UNDEFINED, dir, measures);
        out.push((child.get_width().max(0.0), child.get_height().max(0.0)));
    }
    out
}

fn available(own: f64, parent: f64, padding_border: f64) -> f64 {
    let outer = if is_defined(own) { own } else { parent };
    if is_defined(outer) {
        (outer - padding_border).max(0.0)
    } else {
        VALUE_UNDEFINED
    }
}

fn solve_columns(node: &FlexNode, columns: usize, cells: &[Cell], measured: &[(f64, f64)], avail: f64) -> Vec<f64> {
    let mut widths: Vec<f64> = vec![0.0; columns];
    for (c, width) in widths.iter_mut().enumerate().take(columns) {
        if let GridTrackSize::Px(value) = node.style.grid_columns.get(c) {
            *width = value.max(0.0);
        }
    }
    // auto 轨道取内容最大宽；跨轨道项按轨道数均摊。
    for (index, cell) in cells.iter().enumerate() {
        let share: f64 = measured[index].0 / cell.cols.max(1) as f64;
        for (c, width) in widths.iter_mut().enumerate().skip(cell.col).take(cell.cols) {
            if matches!(node.style.grid_columns.get(c), GridTrackSize::Auto) {
                *width = (*width).max(share);
            }
        }
    }
    let weight: f64 = (0..columns)
        .map(|c| match node.style.grid_columns.get(c) {
            GridTrackSize::Fr(value) => value.max(0.0),
            _ => 0.0,
        })
        .sum();
    if is_defined(avail) && weight > 0.0 {
        let gaps = node.style.grid_gap.width * columns.saturating_sub(1) as f64;
        let fixed: f64 = widths.iter().sum();
        let remaining = (avail - gaps - fixed).max(0.0);
        for (c, width) in widths.iter_mut().enumerate().take(columns) {
            if let GridTrackSize::Fr(value) = node.style.grid_columns.get(c) {
                *width = remaining * value.max(0.0) / weight;
            }
        }
    } else if !is_defined(avail) && weight > 0.0 {
        // 宽度未定时 fr 退化为 auto：否则浮层 / 内容尺寸会把权重列算成 0。
        for (index, cell) in cells.iter().enumerate() {
            let share: f64 = measured[index].0 / cell.cols.max(1) as f64;
            for (c, width) in widths.iter_mut().enumerate().skip(cell.col).take(cell.cols) {
                if matches!(node.style.grid_columns.get(c), GridTrackSize::Fr(_)) {
                    *width = (*width).max(share);
                }
            }
        }
    }
    widths
}

fn solve_rows(node: &FlexNode, rows: usize, cells: &[Cell], measured: &[(f64, f64)], avail: f64) -> Vec<f64> {
    let mut heights: Vec<f64> = vec![0.0; rows];
    for (index, cell) in cells.iter().enumerate() {
        let share: f64 = measured[index].1 / cell.rows.max(1) as f64;
        for height in heights.iter_mut().skip(cell.row).take(cell.rows) {
            *height = (*height).max(share);
        }
    }
    if is_defined(avail) && node.style.align_content == FlexAlign::Stretch {
        stretch_rows(&mut heights, avail, node.style.grid_gap.height);
    }
    heights
}

fn stretch_rows(heights: &mut [f64], avail: f64, gap: f64) {
    if heights.is_empty() {
        return;
    }
    let used: f64 = heights.iter().sum::<f64>() + gap * heights.len().saturating_sub(1) as f64;
    let extra = (avail - used).max(0.0) / heights.len() as f64;
    for height in heights {
        *height += extra;
    }
}

fn track_offset(align: FlexAlign, tracks: &[f64], gap: f64, avail: f64) -> f64 {
    if !is_defined(avail) {
        return 0.0;
    }
    let leftover = (avail - total_size(tracks, gap)).max(0.0);
    match align {
        FlexAlign::Center => leftover / 2.0,
        FlexAlign::End => leftover,
        _ => 0.0,
    }
}

fn item_align(node: &FlexNode, index: usize) -> FlexAlign {
    let align = if node.children[index].style.align_self == FlexAlign::Auto {
        node.style.align_items
    } else {
        node.children[index].style.align_self
    };
    match align {
        FlexAlign::Start | FlexAlign::Center | FlexAlign::End | FlexAlign::Stretch => align,
        _ => FlexAlign::Start,
    }
}

fn align_offset(align: FlexAlign, cell: f64, actual: f64) -> f64 {
    match align {
        FlexAlign::Center => (cell - actual).max(0.0) / 2.0,
        FlexAlign::End => (cell - actual).max(0.0),
        _ => 0.0,
    }
}

fn track_start(tracks: &[f64], index: usize, gap: f64) -> f64 {
    tracks.iter().take(index).sum::<f64>() + gap * index as f64
}

fn span_size(tracks: &[f64], start: usize, count: usize, gap: f64) -> f64 {
    if count == 0 {
        return 0.0;
    }
    tracks.iter().skip(start).take(count).sum::<f64>() + gap * (count - 1) as f64
}

fn total_size(tracks: &[f64], gap: f64) -> f64 {
    tracks.iter().sum::<f64>() + gap * tracks.len().saturating_sub(1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{GridItem, GridTracks};
    use crate::geom::Size;
    use crate::layout::flex_node::FlexNode;
    use crate::layout::measure::NoMeasure;
    use crate::layout::style::FlexStyle;

    fn grid_root(width: f64) -> FlexNode {
        let style = FlexStyle {
            display_type: DisplayType::Grid,
            dim: [width, VALUE_UNDEFINED],
            grid_columns: GridTracks::new(&[GridTrackSize::Px(60.0), GridTrackSize::Fr(1.0)]),
            grid_gap: Size::new(8.0, 4.0),
            ..FlexStyle::default()
        };
        FlexNode::new(1, style)
    }

    /// 无显式宽高的叶子：内容尺寸来自 intrinsic，格内默认拉伸。
    fn leaf(id: u64) -> FlexNode {
        let mut node = FlexNode::new_leaf_with_id(id, 20.0, 10.0);
        node.style.dim = [VALUE_UNDEFINED; 2];
        node.intrinsic_size = Some((20.0, 10.0));
        node
    }

    #[test]
    fn grid_places_children_into_columns_and_stretches_them() {
        let mut root = grid_root(200.0);
        root.add_child(leaf(2));
        root.add_child(leaf(3));
        root.layout(200.0, 100.0, Direction::Ltr, &NoMeasure);

        assert_eq!(root.children[0].get_left(), 0.0);
        assert_eq!(root.children[0].get_width(), 60.0);
        assert_eq!(root.children[1].get_left(), 68.0, "列间距必须计入第二列起点");
        assert_eq!(root.children[1].get_width(), 132.0, "fr 吃掉剩余宽度");
    }

    #[test]
    fn grid_wraps_a_spanning_item_to_the_next_row() {
        let mut root = grid_root(200.0);
        root.add_child(leaf(2));
        root.add_child(leaf(3));
        let mut span = leaf(4);
        span.style.grid_item = GridItem {
            column_span: 2,
            row_span: 1,
        };
        root.add_child(span);
        root.layout(200.0, 100.0, Direction::Ltr, &NoMeasure);

        assert_eq!(root.children[2].get_left(), 0.0);
        assert_eq!(root.children[2].get_top(), 14.0, "行高 10 + 行间距 4");
        assert_eq!(root.children[2].get_width(), 200.0, "跨列项占满整行");
    }
}
