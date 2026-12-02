//! 输入框原语：编辑算法全部委托给 `editor::TextEditor`（parley `PlainEditor`）。
//!
//! 原语自己只保留不属于 parley 编辑模型的部分：撤销/重做（时钟合并窗口）、
//! 剪贴板副作用（`Effect::Clipboard`）、插入符滚入视野（视图滚动）与业务命令。
//! 组合串提交前不属于 `editor.text()`；组合期编辑键归输入法。

use std::sync::Arc;

use crate::dom::{EditAction, Effect, InputState, NodeData, RawCommand, RawEventKind};

use super::{PrimitiveCtx, repaint};

pub(super) fn on_event(ctx: &PrimitiveCtx<'_>, input: &mut InputState, event: &RawEventKind) -> Vec<Effect> {
    // 被动捕获面只借焦点和命中，不维护自己的文字；按键由 Runtime 以 RawCommand 上报。
    if matches!(ctx.data, NodeData::TextInput { passive: true, .. }) {
        return Vec::new();
    }
    match event {
        RawEventKind::PointerDown { x, y, .. } => {
            let offset = caret_offset_at(ctx, input, *x, *y);
            input.editor.select_byte_at(offset);
            match ctx.env.click_count() {
                2 => input.editor.select_word_at_offset(offset),
                3.. => input.editor.select_all(),
                _ => {}
            }
            ensure_caret_visible(ctx, input);
            vec![repaint(ctx)]
        }
        RawEventKind::PointerMove { x, y, .. } => {
            if !ctx.env.is_dragging() {
                return Vec::new();
            }
            let offset = caret_offset_at(ctx, input, *x, *y);
            input.editor.extend_to_byte(offset);
            ensure_caret_visible(ctx, input);
            vec![repaint(ctx)]
        }
        RawEventKind::KeyPress {
            name,
            text,
            ctrl,
            shift,
        } => {
            let before = input.editor.text();
            let snapshot = input.snapshot();
            if input.editor.is_composing() {
                // 组合期：编辑键归输入法；可打印字符先隐式提交组合串。
                if *ctrl || text.is_none() {
                    return Vec::new();
                }
                if let Some(text) = text {
                    input.editor.implicit_commit(text.as_ref());
                    return commit(ctx, input, before, snapshot);
                }
            }

            if *ctrl {
                let key = name.to_ascii_lowercase();
                match key.as_str() {
                    "z" if *shift => return travel(ctx, input, true),
                    "z" => return travel(ctx, input, false),
                    "y" => return travel(ctx, input, true),
                    "a" => input.editor.select_all(),
                    "c" => return copy(input),
                    "x" => return cut(ctx, input, before, snapshot),
                    "v" => return paste(ctx, input, before, snapshot),
                    // 按词移动 / 按词删除 / 文本首尾：与系统编辑器保持同一套约定。
                    "arrowleft" => input.editor.move_word(false, *shift),
                    "arrowright" => input.editor.move_word(true, *shift),
                    "home" => input.editor.move_to_edge(false, *shift),
                    "end" => input.editor.move_to_edge(true, *shift),
                    "backspace" => input.editor.delete_word_backward(),
                    "delete" => input.editor.delete_word_forward(),
                    _ => return Vec::new(),
                }
            } else {
                match name.as_ref() {
                    "Enter" => {
                        // 多行换行；单行不插入（未来可由业务命令消费）。
                        if matches!(ctx.data, NodeData::TextInput { multiline: true, .. }) {
                            input.editor.insert("\n");
                        } else {
                            return Vec::new();
                        }
                    }
                    "Backspace" => input.editor.backspace(),
                    "Delete" => input.editor.delete_forward(),
                    "ArrowLeft" => input.editor.move_left(*shift),
                    "ArrowRight" => input.editor.move_right(*shift),
                    // Home / End 停在当前行；Ctrl+Home / End 才是文本首尾。
                    "Home" => input.editor.move_to_line_edge(false, *shift),
                    "End" => input.editor.move_to_line_edge(true, *shift),
                    _ => match text {
                        Some(text) => input.editor.insert(text.as_ref()),
                        None => return Vec::new(),
                    },
                }
            }
            commit(ctx, input, before, snapshot)
        }
        // 语义编辑动作：右键菜单等非键盘入口，与快捷键走同一条实现。
        RawEventKind::Edit(action) => {
            let before = input.editor.text();
            let snapshot = input.snapshot();
            if input.editor.is_composing() {
                // 组合期不插入/删除，避免破坏输入法维护的草稿区间。
                return Vec::new();
            }
            match action {
                EditAction::Replace(text) => {
                    input.editor.select_all();
                    input.editor.insert(text.as_ref());
                    commit(ctx, input, before, snapshot)
                }
                EditAction::Cut => cut(ctx, input, before, snapshot),
                EditAction::Copy => copy(input),
                EditAction::Paste => paste(ctx, input, before, snapshot),
                EditAction::SelectAll => {
                    input.editor.select_all();
                    vec![repaint(ctx)]
                }
                EditAction::Undo => travel(ctx, input, false),
                EditAction::Redo => travel(ctx, input, true),
            }
        }
        RawEventKind::ImePreedit { text, cursor } => {
            if text.is_empty() {
                input.editor.clear_compose();
            } else {
                input.editor.set_compose(text.as_ref(), *cursor);
            }
            vec![repaint(ctx)]
        }
        RawEventKind::ImeCommit { text } => {
            let before = input.editor.text();
            let snapshot = input.snapshot();
            if !text.is_empty() {
                input.editor.commit_compose(text.as_ref());
            } else {
                input.editor.clear_compose();
            }
            commit(ctx, input, before, snapshot)
        }
        RawEventKind::ImeCancel | RawEventKind::Blur => {
            if input.editor.is_composing() {
                input.editor.clear_compose();
                vec![repaint(ctx)]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

/// 指针事件 → 编辑器的字节偏移（parley 二维命中）。
///
/// 用 `pointer_local`（已考虑祖先与本节点 transform）而不是事件里的世界坐标，
/// 与滚动条 / 滑块共用同一份坐标换算；内容盒几何与编辑器都在本层，不需要
/// Runtime 预计算（那会为每次指针事件克隆整份 `TextEditor`）。
fn caret_offset_at(ctx: &PrimitiveCtx<'_>, input: &mut InputState, x: f64, y: f64) -> usize {
    let point = ctx.local(x, y);
    let style = &ctx.style.layout;
    let local_x = (point.x - ctx.layout.origin.x - style.border.left - style.padding.left + input.scroll).max(0.0);
    let local_y = (point.y - ctx.layout.origin.y - style.border.top - style.padding.top).max(0.0);
    input.editor.caret_offset_at_point(local_x, local_y)
}

/// Ctrl+C / Ctrl+X 的第一步：把选中的文本交给宿主剪贴板。
fn copy(input: &InputState) -> Vec<Effect> {
    match input.editor.selected_text() {
        Some(text) if !text.is_empty() => vec![Effect::Clipboard(text)],
        _ => Vec::new(),
    }
}

/// 剪切：拷贝选区再删除；无选区时什么也不做（不拷全文）。
fn cut(
    ctx: &PrimitiveCtx<'_>,
    input: &mut InputState,
    before: String,
    snapshot: crate::dom::InputSnapshot,
) -> Vec<Effect> {
    let mut effects = copy(input);
    if input.editor.selected_text().is_some() {
        input.editor.delete_selection();
        effects.extend(commit(ctx, input, before, snapshot));
    }
    effects
}

/// 粘贴：单行输入框把换行折成空格，多行输入框只归一化换行符。
fn paste(
    ctx: &PrimitiveCtx<'_>,
    input: &mut InputState,
    before: String,
    snapshot: crate::dom::InputSnapshot,
) -> Vec<Effect> {
    match ctx.env.clipboard() {
        Some(text) => {
            let multiline = matches!(ctx.data, NodeData::TextInput { multiline: true, .. });
            input.editor.insert(&sanitize_paste(&text, multiline));
            commit(ctx, input, before, snapshot)
        }
        None => Vec::new(),
    }
}

fn edit_effects(ctx: &PrimitiveCtx<'_>, input: &InputState, before: &str) -> Vec<Effect> {
    let mut effects = vec![repaint(ctx)];
    let value = input.editor.text();
    if value != before
        && let Some(widget) = ctx.widget
    {
        effects.push(Effect::Command(RawCommand::TextChanged {
            target: widget,
            key: ctx.id,
            value: Arc::from(value.as_str()),
        }));
    }
    effects
}

/// 连续输入的合并窗口（秒）：窗口内的编辑算一步撤销。
const UNDO_COALESCE_SECONDS: f64 = 0.7;
/// 撤销栈上限。
const UNDO_LIMIT: usize = 100;

fn commit(
    ctx: &PrimitiveCtx<'_>,
    input: &mut InputState,
    before: String,
    snapshot: crate::dom::InputSnapshot,
) -> Vec<Effect> {
    if input.editor.text() != before {
        record_undo(ctx, input, snapshot);
    }
    ensure_caret_visible(ctx, input);
    edit_effects(ctx, input, &before)
}

fn record_undo(ctx: &PrimitiveCtx<'_>, input: &mut InputState, snapshot: crate::dom::InputSnapshot) {
    let clock = ctx.env.clock();
    let merge = clock - input.last_edit_clock < UNDO_COALESCE_SECONDS;
    input.last_edit_clock = clock;
    input.redo.clear();
    if merge && !input.undo.is_empty() {
        return;
    }
    input.undo.push(snapshot);
    if input.undo.len() > UNDO_LIMIT {
        input.undo.remove(0);
    }
}

fn travel(ctx: &PrimitiveCtx<'_>, input: &mut InputState, redo: bool) -> Vec<Effect> {
    let before = input.editor.text();
    let snapshot = if redo { input.redo.pop() } else { input.undo.pop() };
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let current = input.snapshot();
    if redo {
        input.undo.push(current);
    } else {
        input.redo.push(current);
    }
    input.last_edit_clock = f64::NEG_INFINITY;
    input.restore(snapshot);
    edit_effects(ctx, input, &before)
}

const CARET_MARGIN: f64 = 2.0;

fn ensure_caret_visible(ctx: &PrimitiveCtx<'_>, input: &mut InputState) {
    let width = ctx.style.layout.content_size(ctx.layout.bounds()).width;
    if width <= 0.0 {
        return;
    }
    let x = input.editor.caret_x();
    if x - input.scroll > width - CARET_MARGIN {
        input.scroll = x - width + CARET_MARGIN;
    } else if x - input.scroll < CARET_MARGIN {
        input.scroll = x - CARET_MARGIN;
    }
    input.scroll = input.scroll.max(0.0);
}

fn sanitize_paste(text: &str, multiline: bool) -> String {
    if multiline {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.replace("\r\n", " ").replace(['\r', '\n'], " ")
    }
}
