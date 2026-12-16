//! `#[view_model]`：在编译期读 XML，生成 View 结构体、字段 setter（写值 + 记脏）、
//! `flush`、动作枚举、重复区行视图与事件转发。
//!
//! 规格见 `docs/DESIGN.md` §9。生成物全部引用 `::weaveui::...` 全路径，本 crate 不依赖
//! `weaveui` 本身。结构体本身会被**重写**——注入一个 `u32` 脏位字段，所以属性必须写在
//! `#[derive(...)]` 之前。

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::{Error, Fields, GenericArgument, Ident, ItemStruct, LitStr, Result, Token, Type};

#[proc_macro_attribute]
pub fn view_model(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(attr as Args);
    let item = syn::parse_macro_input!(item as ItemStruct);
    expand(args, item).unwrap_or_else(Error::into_compile_error).into()
}

/// 宏参数：`file = "ui/counter.xml"`（相对 crate 根目录）。
struct Args {
    file: LitStr,
    /// 额外生成「持有 VM + 视图的 Widget 外壳」（VM 模式，省掉全部 `Widget` 样板）。
    ui: bool,
    /// `ui` 模式下窗口标题（缺省用 VM 类型名）。
    title: Option<String>,
    /// `ui` 模式下逻辑宽高。
    width: Option<u32>,
    height: Option<u32>,
}

impl Parse for Args {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut file = None;
        let mut ui = false;
        let mut title = None;
        let mut width = None;
        let mut height = None;
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "file" => {
                    input.parse::<Token![=]>()?;
                    file = Some(input.parse::<LitStr>()?);
                }
                "ui" => ui = true,
                "title" => {
                    input.parse::<Token![=]>()?;
                    title = Some(input.parse::<LitStr>()?.value());
                }
                "width" | "height" => {
                    input.parse::<Token![=]>()?;
                    let value: syn::LitInt = input.parse()?;
                    let value = value
                        .base10_parse::<u32>()
                        .map_err(|error| Error::new(value.span(), error))?;
                    if key == "width" {
                        width = Some(value);
                    } else {
                        height = Some(value);
                    }
                }
                other => {
                    return Err(Error::new(
                        key.span(),
                        format!("未知参数 `{other}`（支持 file / ui / title / width / height）"),
                    ));
                }
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }
        let file = file.ok_or_else(|| Error::new(Span::call_site(), "缺少 `file = \"路径\"`"))?;
        Ok(Self {
            file,
            ui,
            title,
            width,
            height,
        })
    }
}

/// XML 里出现的属性 → 绑定种类（`value` 还要结合字段类型再细分）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Attr {
    Text,
    Value,
    OnOff,
    Disabled,
    Test,
    TableRows,
}

/// 解析后的绑定种类（`value` 已按字段类型细分）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Str,
    Number,
    Bool,
    Enabled,
    Visible,
    TableRows,
}

struct RawBinding {
    node: String,
    field: String,
    attr: Attr,
}

struct RawAction {
    name: String,
    node: String,
    indexed: bool,
    /// 除了行下标之外，命令还带什么载荷（文本框内容 / 滑块数值）。
    payload: Payload,
}

/// 命令携带的载荷种类（决定 trait 方法的参数）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Payload {
    /// 只有点击：无参数。
    None,
    /// 文本变化：`value: &str`。
    Text,
    /// 数值变化：`value: f64`。
    Number,
}

impl Payload {
    /// 方法参数片段（行下标由 `indexed` 决定，单独拼）。
    fn param(self, indexed: bool) -> Vec<TokenStream2> {
        let mut params = Vec::new();
        if indexed {
            params.push(quote! { index: usize });
        }
        match self {
            Self::None => {}
            Self::Text => params.push(quote! { value: &str }),
            Self::Number => params.push(quote! { value: f64 }),
        }
        params
    }

    /// 从命令里取载荷并按顺序传给方法。
    fn args(self, indexed: bool) -> Vec<TokenStream2> {
        let mut args = Vec::new();
        if indexed {
            args.push(quote! { index });
        }
        match self {
            Self::None => {}
            Self::Text => args.push(quote! { value.as_ref() }),
            Self::Number => args.push(quote! { *value }),
        }
        args
    }
}

/// 一个 XML 作用域（主视图或某个重复区模板）里的 id / 绑定 / 动作。
#[derive(Default)]
struct Scope {
    ids: BTreeMap<String, String>,
    bindings: Vec<RawBinding>,
    actions: Vec<RawAction>,
}

/// `<for>` 重复区。
struct ForSpec {
    /// `<for>` 自己的 id（XML 字符串形式，`Built::node` 用）。
    id: String,
    /// `<for>` 自己的 id 转成的字段名（= 生成的 binder 字段）。
    ident: Ident,
    /// `each="{字段}"` 的字段名（VM 上的 `Vec<T>`）。
    each: String,
    /// `key="字段"`：数据项上用来对齐行的字段。
    key: String,
    /// 模板根元素的 id（`RowView::root` 用它）。
    root_id: String,
    /// 序列化后的模板 XML（逐行 `build_in` 用）。
    template_xml: String,
    /// 模板作用域：绑定字段属于**数据项**。
    scope: Scope,
}

/// `<Dialog>` 浮层。
struct DialogSpec {
    /// `<Dialog>` 的 id（= 生成的字段名）。
    ident: Ident,
    /// `open="{字段}"` 的字段名（VM 上的 `bool`）。
    open: String,
    /// 是否有遮罩（模态）。
    mask: bool,
    /// 关闭策略：Esc / 点外部。
    escape: bool,
    outside: bool,
    /// `on-dismiss="Close"`：框架送来的关闭请求映射成哪个动作。
    dismiss_action: Option<String>,
    /// 面板属性（`<Dialog padding="8">` 这类静态样式，落到控件的面板节点上）。
    attrs: Vec<(String, String)>,
    /// 内容模板（子元素序列化，建到 `Dialog::body` 里）。
    template_xml: String,
    /// 面板里的 id / 绑定 / 动作（绑定字段属于 **VM**）。
    scope: Scope,
}

/// `<Window>` 子窗口声明。
struct WindowSpec {
    /// `<Window>` 的 id（= 生成的 `WindowSlot` 字段名）。
    ident: Ident,
    /// `open="{字段}"`：VM 上的 `bool`。
    open: String,
    /// 子窗口的 VM 类型名（必须有 `ui` 模式生成的 `{Vm}App`）。
    vm_type: Ident,
    /// `on-close="Action"`：外部关窗时调用的命令（单元动作）。
    on_close: Option<String>,
    /// 窗口标题 / 尺寸。
    title: String,
    width: u32,
    height: u32,
}

struct Resolved {
    node: String,
    field: String,
    kind: Kind,
    is_string: bool,
    is_f64: bool,
    /// 值源是 `Ref<T>`（帧末按版本扫描）还是普通 VM 字段（setter + 脏位）。
    is_ref: bool,
}

/// 当前在哪个容器里走：决定动作是否带下标、哪些结构标签合法。
#[derive(Clone, Copy, PartialEq, Eq)]
enum WalkCtx {
    /// 主视图。
    Main,
    /// `<for>` 的行模板。
    Row,
    /// `<Dialog>` 的面板内容。
    Dialog,
}

fn expand(args: Args, item: ItemStruct) -> Result<TokenStream2> {
    let ident = &item.ident;
    let vis = &item.vis;

    if !item.generics.params.is_empty() {
        return Err(Error::new_spanned(&item.generics, "view_model 暂不支持泛型结构体"));
    }
    let Fields::Named(named) = &item.fields else {
        return Err(Error::new_spanned(&item.fields, "view_model 需要具名字段的结构体"));
    };

    let mut fields: BTreeMap<String, Type> = BTreeMap::new();
    for field in &named.named {
        let Some(name) = &field.ident else { continue };
        if name == "__weaveui_dirty" {
            return Err(Error::new_spanned(
                name,
                "`__weaveui_dirty` 由 `#[view_model]` 注入，请换个字段名",
            ));
        }
        fields.insert(name.to_string(), field.ty.clone());
    }

    // 读 XML：路径按 crate 根目录解析，生成代码里用绝对路径 `include_str!`，
    // 这样改 XML 会触发重编译，且不依赖调用方文件在哪个目录。
    let manifest =
        std::env::var("CARGO_MANIFEST_DIR").map_err(|_| Error::new(Span::call_site(), "缺少 CARGO_MANIFEST_DIR"))?;
    let relative = args.file.value();
    let path = Path::new(&manifest).join(&relative);
    let xml = std::fs::read_to_string(&path).map_err(|error| {
        Error::new(
            args.file.span(),
            format!("读取 XML 失败（{}）：{error}", path.display()),
        )
    })?;

    let (root_id, scope, fors, dialogs, windows) = parse_xml(&xml)?;

    if let Some(root) = &root_id {
        if let Some(binding) = scope.bindings.iter().find(|binding| &binding.node == root) {
            return Err(Error::new(
                Span::call_site(),
                format!(
                    "根元素 id=\"{root}\" 只作为 `view.root` 暴露，绑定 {{{}}} 请写到子元素上",
                    binding.field
                ),
            ));
        }
        if let Some(action) = scope.actions.iter().find(|action| &action.node == root) {
            return Err(Error::new(
                Span::call_site(),
                format!("根元素 id=\"{root}\" 上不能挂动作 \"{}\"，请包一层容器", action.name),
            ));
        }
    }

    // id → Rust 字段名（`-` 换 `_`，并校验是合法标识符）。
    // 根元素的 id 由 `view.root: NodeId` 承载，不再生成 Control 字段。
    let mut idents: BTreeMap<String, Ident> = BTreeMap::new();
    for id in scope.ids.keys().filter(|id| Some(*id) != root_id.as_ref()) {
        idents.insert(id.clone(), field_ident(id)?);
    }
    for spec in &fors {
        let id = &spec.ident;
        if idents.contains_key(&id.to_string()) {
            return Err(Error::new(Span::call_site(), format!("id=\"{id}\" 重复")));
        }
    }

    // 绑定 → 具体写入种类
    let resolved: Vec<Resolved> = scope
        .bindings
        .iter()
        .map(|binding| resolve_binding(binding, &fields))
        .collect::<Result<_>>()?;

    // 对话框：open 必须是 bool；面板绑定与主视图同规则（字段都属于 VM）
    for dialog in &dialogs {
        let Some(ty) = fields.get(&dialog.open) else {
            return Err(Error::new(
                Span::call_site(),
                format!("<Dialog> 的 open=\"{}\" 找不到字段", dialog.open),
            ));
        };
        if type_name(effective_type(ty)) != "bool" {
            return Err(Error::new(
                Span::call_site(),
                format!("<Dialog> 的 open 字段 `{}` 必须是 bool 或 Ref<bool>", dialog.open),
            ));
        }
    }
    // 子窗口：open 必须是 bool VM 字段
    for window in &windows {
        let Some(ty) = fields.get(&window.open) else {
            return Err(Error::new(
                Span::call_site(),
                format!("<Window> 的 open=\"{}\" 找不到字段", window.open),
            ));
        };
        if type_name(effective_type(ty)) != "bool" {
            return Err(Error::new(
                Span::call_site(),
                format!("<Window> 的 open 字段 `{}` 必须是 bool 或 Ref<bool>", window.open),
            ));
        }
    }
    let dialog_bindings: Vec<Vec<Resolved>> = dialogs
        .iter()
        .map(|dialog| {
            dialog
                .scope
                .bindings
                .iter()
                .map(|binding| resolve_binding(binding, &fields))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<_>>()?;

    // `each` 必须是 Vec
    for spec in &fors {
        let Some(ty) = fields.get(&spec.each) else {
            return Err(Error::new(
                Span::call_site(),
                format!("<for> 的 each=\"{}\" 找不到字段", spec.each),
            ));
        };
        if type_name(effective_type(ty)) != "Vec" {
            return Err(Error::new(
                Span::call_site(),
                format!("<for> 的 each 字段 `{}` 必须是 Vec<T> 或 Ref<Vec<T>>", spec.each),
            ));
        }
    }

    // 脏位：一个字段一位，按首次出现顺序编号；`each` 字段也占一位。
    let mut bits: BTreeMap<String, u32> = BTreeMap::new();
    let mut add_bit = |field: &str| -> Result<()> {
        // Ref 字段的版本号是自己的脏标记，不占 setter 的 u32 脏位。
        if is_ref_field(&fields, field) || bits.contains_key(field) {
            return Ok(());
        }
        let next = bits.len() as u32;
        if next >= 32 {
            return Err(Error::new(
                Span::call_site(),
                format!("绑定字段超过 32 个，`{field}` 放不下（脏位是 u32）"),
            ));
        }
        bits.insert(field.to_owned(), next);
        Ok(())
    };
    for binding in &resolved {
        add_bit(&binding.field)?;
    }
    for spec in &fors {
        add_bit(&spec.each)?;
    }
    // 对话框的 open 与面板绑定也占脏位：open 变了要开关浮层，面板字段变了要重放。
    for dialog in &dialogs {
        add_bit(&dialog.open)?;
    }
    for list in &dialog_bindings {
        for binding in list {
            add_bit(&binding.field)?;
        }
    }
    for window in &windows {
        add_bit(&window.open)?;
    }
    let each_fields: Vec<String> = fors.iter().map(|spec| spec.each.clone()).collect();

    // 动作枚举（同名动作必须同为索引 / 同为单元项）+ 生成的 trait 方法名
    let mut variants: BTreeMap<String, bool> = BTreeMap::new();
    let mut payloads: BTreeMap<String, Payload> = BTreeMap::new();
    let mut methods: BTreeMap<String, String> = BTreeMap::new();
    let mut add_variant = |name: &str, indexed: bool, payload: Payload| -> Result<()> {
        if let Some(&existing) = variants.get(name) {
            if existing != indexed {
                return Err(Error::new(
                    Span::call_site(),
                    format!("动作 \"{name}\" 同时用作索引动作与单元动作"),
                ));
            }
            if payloads[name] != payload {
                return Err(Error::new(
                    Span::call_site(),
                    format!("动作 \"{name}\" 在不同位置带不同载荷（文本 / 数值 / 无）"),
                ));
            }
        }
        let method = snake(name);
        if let Some(other) = methods.get(&method)
            && other != name
        {
            return Err(Error::new(
                Span::call_site(),
                format!("动作 \"{name}\" 与 \"{other}\" 生成的 trait 方法名都是 `{method}`"),
            ));
        }
        methods.insert(method, name.to_owned());
        variants.insert(name.to_owned(), indexed);
        payloads.insert(name.to_owned(), payload);
        Ok(())
    };
    for action in &scope.actions {
        add_variant(&action.name, action.indexed, action.payload)?;
    }
    for spec in &fors {
        for action in &spec.scope.actions {
            add_variant(&action.name, true, action.payload)?;
        }
    }
    for dialog in &dialogs {
        if let Some(name) = &dialog.dismiss_action {
            add_variant(name, false, Payload::None)?;
        }
        for action in &dialog.scope.actions {
            add_variant(&action.name, false, action.payload)?;
        }
    }
    for window in &windows {
        if let Some(name) = &window.on_close {
            add_variant(name, false, Payload::None)?;
        }
    }

    let action_ident = format_ident!("{}Action", ident);
    let view_ident = format_ident!("{}View", ident);
    let commands_ident = format_ident!("{}Commands", ident);

    // 由 XML 里的动作直接生成的 VM 接口：一个动作一个方法。
    let trait_methods = variants.iter().map(|(name, indexed)| {
        let method = format_ident!("{}", snake(name));
        let params = payloads[name].param(*indexed);
        quote! {
            /// XML 里声明的命令。
            fn #method(&mut self #(, #params)*);
        }
    });

    // dispatch 的 match 分支：Action → trait 方法
    let dispatch_arms: Vec<TokenStream2> = variants
        .iter()
        .map(|(name, indexed)| {
            let variant = format_ident!("{name}");
            let method = format_ident!("{}", snake(name));
            let payload = payloads[name];
            let pattern = if *indexed {
                quote! { #action_ident::#variant(index) }
            } else {
                quote! { #action_ident::#variant }
            };
            let args = payload.args(*indexed);
            match payload {
                Payload::None => quote! {
                    #pattern => {
                        vm.#method(#(#args),*);
                    }
                },
                Payload::Text => quote! {
                    #pattern => {
                        if let ::weaveui::dom::RawCommand::TextChanged { value, .. } = command {
                            vm.#method(#(#args),*);
                        }
                    }
                },
                Payload::Number => quote! {
                    #pattern => {
                        if let ::weaveui::dom::RawCommand::SliderChanged { value, .. } = command {
                            vm.#method(#(#args),*);
                        }
                    }
                },
            }
        })
        .collect();

    // InputNumber：文本变化来自内部 Input，点击步进按钮要先归一化成 TextChanged。
    // 这两组代码只对 `on-change` + 文本载荷的动作生成。
    let typing_lookups: Vec<TokenStream2> = scope
        .actions
        .iter()
        .filter(|action| !action.indexed && action.payload == Payload::Text)
        .map(|action| {
            let variant = format_ident!("{}", action.name);
            let control = &idents[&action.node];
            quote! {
                if self.#control.is_text_input(key) {
                    return Some(#action_ident::#variant);
                }
            }
        })
        .collect();

    let normalize_calls: Vec<TokenStream2> = scope
        .actions
        .iter()
        .filter(|action| !action.indexed && action.payload == Payload::Text)
        .map(|action| {
            let control = &idents[&action.node];
            quote! {
                if normalized.is_none()
                    && let ::weaveui::dom::RawCommand::Click { key: Some(key), .. } = command
                    && let Some(value) = self.#control.step_from_click(cx, *key)
                {
                    normalized = Some(::weaveui::dom::RawCommand::TextChanged {
                        target: cx.widget_id(),
                        key: self.#control.node(),
                        value: ::std::sync::Arc::from(value.as_str()),
                    });
                }
            }
        })
        .collect();

    let normalize_block = if normalize_calls.is_empty() {
        quote! {}
    } else {
        quote! {
            let normalized = {
                let mut normalized: Option<::weaveui::dom::RawCommand> = None;
                #(#normalize_calls)*
                normalized
            };
            let command = normalized.as_ref().unwrap_or(command);
        }
    };

    // 没有动作时不要生成"取出不可达的动作值"的代码：空枚举会让后面的语句变成
    // unreachable（`-D warnings` 下直接失败）。
    let dispatch_tail = if variants.is_empty() {
        quote! { let _ = command; false }
    } else {
        quote! {
            #normalize_block
            let action = match self.action_of(command) {
                Some(action) => action,
                None => return false,
            };
            match action {
                #(#dispatch_arms)*
            }
            true
        }
    };

    let variant_defs = variants.iter().map(|(name, indexed)| {
        let name = format_ident!("{name}");
        if *indexed {
            quote! { #name(usize) }
        } else {
            quote! { #name }
        }
    });

    // ---- 主视图字段 ----
    let view_fields = idents.values().map(|field| {
        quote! { pub #field: ::weaveui::markup::Control }
    });
    let takes = idents.iter().map(|(id, field)| {
        quote! { #field: built.take(#id) }
    });
    // 与运行时 `Built::owns` 同源：浮层里的选项行会脱离视图根 DOM 子树，
    // 但仍是本视图某个复合控件的行，必须按行池再判一次归属。
    let owns_lookups = idents.values().map(|field| {
        quote! { self.#field.index_of(key).is_some() }
    });

    let action_inserts = scope.actions.iter().filter(|action| !action.indexed).map(|action| {
        let variant = format_ident!("{}", action.name);
        let node = &action.node;
        quote! { actions.insert(built.node(#node), #action_ident::#variant); }
    });
    let action_lookups = scope.actions.iter().filter(|action| action.indexed).map(|action| {
        let variant = format_ident!("{}", action.name);
        let control = &idents[&action.node];
        quote! {
            if let Some(index) = self.#control.index_of(key) {
                return Some(#action_ident::#variant(index));
            }
        }
    });

    // ---- 重复区 ----
    let mut binder_fields = Vec::new();
    let mut binder_inits = Vec::new();
    let mut binder_lookups = Vec::new();
    let mut sync_calls = Vec::new();
    let mut each_branches = Vec::new();
    // Ref 字段的额外写入：元组是（字段, 版本变化时要跑的语句）。
    let mut ref_extras: Vec<(String, TokenStream2)> = Vec::new();
    let mut binder_idents = Vec::new();
    let mut row_types_defs: Vec<TokenStream2> = Vec::new();

    for spec in &fors {
        let binder = &spec.ident;
        let row_ident = format_ident!("{}{}Row", ident, pascal(&binder.to_string()));
        let row_action_ident = format_ident!("{}{}RowAction", ident, pascal(&binder.to_string()));
        binder_idents.push(binder.clone());

        let row_idents: BTreeMap<String, Ident> = spec
            .scope
            .ids
            .keys()
            .map(|id| Ok((id.clone(), field_ident(id)?)))
            .collect::<Result<_>>()?;
        let row_fields = row_idents.values().map(|field| {
            quote! { pub #field: ::weaveui::markup::Control }
        });
        let row_takes = row_idents.iter().map(|(id, field)| {
            quote! { #field: built.take(#id) }
        });
        let row_actions: Vec<&str> = {
            let mut names: Vec<&str> = spec.scope.actions.iter().map(|action| action.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            names
        };
        let row_variant_defs = row_actions.iter().map(|name| {
            let name = format_ident!("{name}");
            quote! { #name }
        });
        let row_action_inserts = spec.scope.actions.iter().map(|action| {
            let variant = format_ident!("{}", action.name);
            let node = &action.node;
            quote! { actions.insert(built.node(#node), #row_action_ident::#variant); }
        });
        let row_sync_fields = row_idents.values();
        let root_field = &row_idents[&spec.root_id];
        let template_xml = &spec.template_xml;

        // 行内绑定：字段属于数据项，类型对宏不可见 → 用 `Control::set_value` 等。
        let row_applies: Vec<TokenStream2> = spec
            .scope
            .bindings
            .iter()
            .map(|binding| {
                let control = &row_idents[&binding.node];
                let field = format_ident!("{}", binding.field);
                match binding.attr {
                    Attr::Text => quote! { row.#control.set_text(cx, &(item.#field).to_string()); },
                    Attr::Value => quote! {
                        row.#control.set_value(cx, ::std::clone::Clone::clone(&item.#field));
                    },
                    Attr::OnOff => quote! { row.#control.set_bool(cx, item.#field); },
                    Attr::Disabled => quote! { row.#control.set_enabled(cx, !item.#field); },
                    Attr::Test => quote! { row.#control.set_visible(cx, item.#field); },
                    Attr::TableRows => panic!("rows 绑定不能用在 <for> 里"),
                }
            })
            .collect();

        let each = format_ident!("{}", spec.each);
        let key = format_ident!("{}", spec.key);
        binder_fields.push(quote! { pub #binder: ::weaveui::markup::ListBinder<#row_ident> });
        let for_id = &spec.id;
        binder_inits.push(quote! {
            #binder: ::weaveui::markup::ListBinder::new(built.node(#for_id))
        });
        if is_ref_field(&fields, &spec.each) {
            let ref_each = quote! {
                self.#binder.sync(
                    cx,
                    &vm.#each.get(),
                    |item| ::std::clone::Clone::clone(&item.#key),
                    |cx, parent| #row_ident::build(cx, parent),
                    |row, cx, item| {
                        #(#row_applies)*
                    },
                );
            };
            ref_extras.push((spec.each.clone(), ref_each));
        } else {
            let sync_call = quote! {
                self.#binder.sync(
                    cx,
                    &vm.#each,
                    |item| ::std::clone::Clone::clone(&item.#key),
                    |cx, parent| #row_ident::build(cx, parent),
                    |row, cx, item| {
                        #(#row_applies)*
                    },
                );
            };
            let bit = bits[&spec.each];
            each_branches.push(quote! {
                if dirty & (1u32 << #bit) != 0 {
                    #sync_call
                }
            });
            sync_calls.push(sync_call);
        }

        // 行动作 → VM 级 `Name(index)`
        let arms = row_actions.iter().map(|name| {
            let variant = format_ident!("{name}");
            quote! { #row_action_ident::#variant => Some(#action_ident::#variant(index)) }
        });
        binder_lookups.push(quote! {
            if let Some((index, action)) = self.#binder.lookup(key, |row, node| row.action_of(node)) {
                return match action { #(#arms,)* };
            }
        });

        // 行视图定义
        row_types_defs.push(quote! {
            /// 重复区 `id="..."` 的行视图（模板物化一次，逐行复用）。
            #[allow(dead_code)]
            #vis struct #row_ident {
                #(#row_fields,)*
                actions: ::std::collections::HashMap<::weaveui::dom::Element, #row_action_ident>,
            }

            #[allow(dead_code, clippy::enum_variant_names)]
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            #vis enum #row_action_ident {
                #(#row_variant_defs,)*
            }

            #[allow(dead_code)]
            impl #row_ident {
                fn build(cx: &mut ::weaveui::widget::Ctx<'_>, parent: ::weaveui::dom::Element) -> Self {
                    let mut built = ::weaveui::markup::build_in(cx, parent, #template_xml);
                    let mut actions = ::std::collections::HashMap::new();
                    #(#row_action_inserts)*
                    Self {
                        #(#row_takes,)*
                        actions,
                    }
                }

                fn action_of(&self, node: ::weaveui::dom::Element) -> Option<#row_action_ident> {
                    self.actions.get(&node).copied()
                }

                fn on_command(
                    &mut self,
                    _command: &::weaveui::dom::RawCommand,
                    _cx: &mut ::weaveui::widget::Ctx<'_>,
                ) -> bool {
                    false
                }

                fn on_event(
                    &mut self,
                    _event: &::weaveui::dom::UiEvent,
                    _cx: &mut ::weaveui::widget::Ctx<'_>,
                ) -> ::weaveui::dom::EventFlow {
                    ::weaveui::dom::EventFlow::Pass
                }

                fn sync(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    #(self.#row_sync_fields.sync(cx);)*
                }
            }

            impl ::weaveui::markup::RowView for #row_ident {
                fn root(&self) -> ::weaveui::dom::Element {
                    self.#root_field.node()
                }
            }
        });
    }

    // 行视图定义在循环里累积（借用 row_idents 时不能直接用 quote 外的 vec，故二次收集）
    let row_defs = row_types_defs;

    // ---- 对话框（浮层）----
    let mut dialog_struct_fields = Vec::new();
    let mut dialog_inits = Vec::new();
    let mut dialog_defs: Vec<TokenStream2> = Vec::new();
    let mut dialog_blocks = Vec::new();
    let mut dialog_lookups = Vec::new();
    let mut dialog_events = Vec::new();
    let mut dialog_commands = Vec::new();
    let mut dialog_syncs = Vec::new();
    // Dialog 内的 InputNumber 文本 / 步进归一化：面板有独立 scope，不能靠主视图那一份。
    let mut dialog_normalize_blocks: Vec<TokenStream2> = Vec::new();

    for (dialog, bindings) in dialogs.iter().zip(&dialog_bindings) {
        let field = &dialog.ident;
        let dlg_ident = format_ident!("{}{}Dialog", ident, pascal(&field.to_string()));
        let open = format_ident!("{}", dialog.open);
        let template = &dialog.template_xml;
        let (mask, escape, outside) = (dialog.mask, dialog.escape, dialog.outside);
        let dismiss_policy = match (escape, outside) {
            (true, true) => quote! { ::weaveui::dom::DismissPolicy::All },
            (true, false) => quote! { ::weaveui::dom::DismissPolicy::Escape },
            (false, true) => quote! { ::weaveui::dom::DismissPolicy::Outside },
            (false, false) => quote! { ::weaveui::dom::DismissPolicy::None },
        };

        let inner_idents: BTreeMap<String, Ident> = dialog
            .scope
            .ids
            .keys()
            .map(|id| Ok((id.clone(), field_ident(id)?)))
            .collect::<Result<_>>()?;
        let inner_fields = inner_idents
            .values()
            .map(|field| quote! { pub #field: ::weaveui::markup::Control });
        let inner_takes = inner_idents
            .iter()
            .map(|(id, field)| quote! { #field: built.take(#id) });
        let inner_syncs = inner_idents.values();

        let applies = bindings.iter().map(apply_tokens);
        let action_inserts = dialog
            .scope
            .actions
            .iter()
            .filter(|action| !action.indexed)
            .map(|action| {
                let variant = format_ident!("{}", action.name);
                let node = &action.node;
                quote! { actions.insert(built.node(#node), #action_ident::#variant); }
            });
        let indexed_lookups = dialog
            .scope
            .actions
            .iter()
            .filter(|action| action.indexed)
            .map(|action| {
                let variant = format_ident!("{}", action.name);
                let control = &inner_idents[&action.node];
                quote! {
                    if let Some(index) = self.#control.index_of(key) {
                        return Some(#action_ident::#variant(index));
                    }
                }
            });
        let typing_lookups = dialog
            .scope
            .actions
            .iter()
            .filter(|action| !action.indexed && action.payload == Payload::Text)
            .map(|action| {
                let variant = format_ident!("{}", action.name);
                let control = &inner_idents[&action.node];
                quote! {
                    if self.#control.is_text_input(key) {
                        return Some(#action_ident::#variant);
                    }
                }
            });
        let normalize_calls: Vec<TokenStream2> = dialog
            .scope
            .actions
            .iter()
            .filter(|action| !action.indexed && action.payload == Payload::Text)
            .map(|action| {
                let control = &inner_idents[&action.node];
                quote! {
                    if __weaveui_dialog_normalized.is_none()
                        && let ::weaveui::dom::RawCommand::Click { key: Some(key), .. } = command
                        && let Some(value) = self.#control.step_from_click(cx, *key)
                    {
                        __weaveui_dialog_normalized = Some(::weaveui::dom::RawCommand::TextChanged {
                            target: cx.widget_id(),
                            key: self.#control.node(),
                            value: ::std::sync::Arc::from(value.as_str()),
                        });
                    }
                }
            })
            .collect();
        dialog_normalize_blocks.push(if normalize_calls.is_empty() {
            quote! {}
        } else {
            quote! {
                let mut __weaveui_dialog_normalized: Option<::weaveui::dom::RawCommand> = None;
                #(#normalize_calls)*
                let command = __weaveui_dialog_normalized.as_ref().unwrap_or(command);
            }
        });
        let dismiss = dialog.dismiss_action.as_ref().map(|name| {
            let variant = format_ident!("{name}");
            quote! {
                if let ::weaveui::dom::RawCommand::OverlayDismiss { key, .. } = command
                    && self.dialog.was_dismissed(*key)
                {
                    return Some(#action_ident::#variant);
                }
            }
        });

        dialog_struct_fields.push(quote! { pub #field: Option<#dlg_ident> });
        // 内容常驻：视图 build 时就建好 Dialog（关着时 `display: none`），
        // 开合只切浮层，不重建内容。
        dialog_inits.push(quote! { #field: Some(#dlg_ident::build(cx, root)) });
        let dialog_block = |open: TokenStream2| {
            quote! {
                if let Some(dialog) = &mut self.#field {
                    if #open {
                        dialog.open(cx);
                    } else {
                        dialog.close(cx);
                    }
                    dialog.apply(cx, vm);
                }
            }
        };
        if is_ref_field(&fields, &dialog.open) {
            ref_extras.push((dialog.open.clone(), dialog_block(quote! { vm.#open.get() })));
        } else {
            dialog_blocks.push(dialog_block(quote! { vm.#open }));
        }
        // 面板里的 Ref 绑定：对应字段一变就重放面板，不必等 open 再变。
        let mut panel_refs: Vec<String> = Vec::new();
        for binding in bindings.iter().filter(|binding| binding.is_ref) {
            if !panel_refs.contains(&binding.field) {
                panel_refs.push(binding.field.clone());
            }
        }
        for field_name in panel_refs {
            ref_extras.push((
                field_name,
                quote! {
                    if let Some(dialog) = &mut self.#field
                        && dialog.is_open()
                    {
                        dialog.apply(cx, vm);
                    }
                },
            ));
        }
        dialog_lookups.push(quote! {
            if let Some(dialog) = &self.#field
                && let Some(action) = dialog.action_for(command)
            {
                return Some(action);
            }
        });
        dialog_events.push(quote! {
            if let Some(dialog) = &mut self.#field
                && dialog.on_event(event, cx) == ::weaveui::dom::EventFlow::Handled
            {
                return ::weaveui::dom::EventFlow::Handled;
            }
        });
        dialog_commands.push(quote! {
            if let Some(dialog) = &mut self.#field
                && dialog.on_command(command, cx)
            {
                return ::weaveui::markup::CommandFlow::Consumed;
            }
        });
        dialog_syncs.push(quote! {
            if let Some(dialog) = &mut self.#field {
                dialog.sync(cx);
            }
        });

        let attr_pairs = dialog
            .attrs
            .iter()
            .map(|(name, value)| quote! { (#name.to_string(), #value.to_string()) });

        dialog_defs.push(quote! {
            /// `<Dialog>` 的浮层视图：控件壳 + 内容控件。
            #[allow(dead_code)]
            #vis struct #dlg_ident {
                dialog: ::weaveui::widget::Dialog,
                #(#inner_fields,)*
                actions: ::std::collections::HashMap<::weaveui::dom::Element, #action_ident>,
            }

            #[allow(dead_code)]
            impl #dlg_ident {
                fn build(
                    cx: &mut ::weaveui::widget::Ctx<'_>,
                    parent: ::weaveui::dom::Element,
                ) -> Self {
                    let dialog = ::weaveui::widget::Dialog::build(cx, parent, "");
                    dialog.set_mask(#mask);
                    dialog.set_dismiss(#dismiss_policy);
                    // `<Dialog>` 上的静态样式落到面板：控件默认样式是读-改-写，
                    // 用户写的 `padding` / `gap` 覆盖默认值。
                    ::weaveui::markup::apply_attrs(cx, dialog.panel(), &[#(#attr_pairs),*]);
                    let mut built = ::weaveui::markup::build_in(cx, dialog.body, #template);
                    let mut actions = ::std::collections::HashMap::new();
                    #(#action_inserts)*
                    Self {
                        #(#inner_takes,)*
                        dialog,
                        actions,
                    }
                }

                /// 隐藏持有根（内容常驻，关着时 `display: none`）。
                #[must_use]
                pub fn root(&self) -> ::weaveui::dom::Element {
                    self.dialog.root
                }

                /// 当前是否展开。
                #[must_use]
                pub fn is_open(&self) -> bool {
                    self.dialog.is_open()
                }

                fn open(&self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    self.dialog.open(cx);
                }

                fn close(&self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    self.dialog.close(cx);
                }

                /// 面板节点（样式声明挂在它身上）。
                #[must_use]
                pub fn panel(&self) -> ::weaveui::dom::Element {
                    self.dialog.panel()
                }

                /// 把 VM 值写进内容（幂等；开合期间每次 flush 都会重放）。
                fn apply(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>, vm: &#ident) {
                    let _ = cx;
                    #(#applies)*
                }

                fn action_for(&self, command: &::weaveui::dom::RawCommand) -> Option<#action_ident> {
                    #dismiss
                    let key = match command {
                        ::weaveui::dom::RawCommand::Click { key, .. } => (*key)?,
                        ::weaveui::dom::RawCommand::TextChanged { key, .. }
                        | ::weaveui::dom::RawCommand::SliderChanged { key, .. } => *key,
                        _ => return None,
                    };
                    if let Some(action) = self.actions.get(&key) {
                        return Some(*action);
                    }
                    #(#typing_lookups)*
                    #(#indexed_lookups)*
                    None
                }

                fn on_event(
                    &mut self,
                    event: &::weaveui::dom::UiEvent,
                    cx: &mut ::weaveui::widget::Ctx<'_>,
                ) -> ::weaveui::dom::EventFlow {
                    let _ = (event, cx);
                    ::weaveui::dom::EventFlow::Pass
                }

                fn on_command(
                    &mut self,
                    command: &::weaveui::dom::RawCommand,
                    cx: &mut ::weaveui::widget::Ctx<'_>,
                ) -> bool {
                    let _ = (command, cx);
                    false
                }

                fn sync(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    let _ = cx;
                    #(self.#inner_syncs.sync(cx);)*
                }
            }
        });
    }
    let dialog_normalize_prelude = quote! { #(#dialog_normalize_blocks)* };

    // ---- 子窗口（<Window>）----
    let mut window_struct_fields = Vec::new();
    let mut window_inits = Vec::new();
    let mut window_blocks = Vec::new();
    let mut window_close_events = Vec::new();
    // 外部关窗不产生脏位：重开判据必须每帧无条件重放，否则 open 仍为 true 时窗口永久关闭。
    let mut window_reopen_blocks: Vec<TokenStream2> = Vec::new();

    for window in &windows {
        let field = &window.ident;
        let open = format_ident!("{}", window.open);
        let child_vm = &window.vm_type;
        let child_app = format_ident!("{}App", child_vm);
        let title = &window.title;
        let width = window.width;
        let height = window.height;

        let on_close = window.on_close.as_ref().map(|name| {
            let method = format_ident!("{}", snake(name));
            quote! { <#ident as #commands_ident>::#method(vm); }
        });
        window_close_events.push(quote! {
            if self.#field.take_external_close() {
                #on_close
            }
        });

        window_struct_fields.push(quote! { pub #field: ::weaveui::window::WindowSlot });
        window_inits.push(quote! { #field: ::weaveui::window::WindowSlot::new() });
        let window_block = |open: TokenStream2| {
            quote! {
                if #open {
                    if let Some(launcher) = self.launcher.as_deref()
                        && !self.#field.is_open()
                    {
                        self.#field.open(
                            launcher,
                            ::weaveui::window::WindowOptions::new(#title)
                                .size(#width, #height)
                                .with_builder(|runtime, launcher| {
                                    let app = #child_app::new(#child_vm::default());
                                    let ui = <#child_app as ::weaveui::window::WindowApp>::build_ui(app, launcher);
                                    runtime.mount(ui);
                                }),
                        );
                    }
                } else if let Some(launcher) = self.launcher.as_deref() {
                    self.#field.close(launcher);
                }
            }
        };
        if is_ref_field(&fields, &window.open) {
            let open_expr = quote! { vm.#open.get() };
            ref_extras.push((window.open.clone(), window_block(open_expr.clone())));
            window_reopen_blocks.push(window_block(open_expr));
        } else {
            let open_expr = quote! { vm.#open };
            window_blocks.push(window_block(open_expr.clone()));
            window_reopen_blocks.push(window_block(open_expr));
        }
    }

    // `on-close` 要调用生成的命令 trait；只有声明了它的视图才加这个约束，
    // 避免 display-only 视图被迫实现空 trait。
    let flush_bound = if windows.iter().any(|window| window.on_close.is_some()) {
        quote! { where #ident: #commands_ident }
    } else {
        quote! {}
    };

    // ---- VM 模式的外壳（#[view_model(..., ui)]）----
    let ui_defs = if args.ui {
        let ui_ident = format_ident!("{}Ui", ident);
        let app_ident = format_ident!("{}App", ident);
        let window_title = args.title.clone().unwrap_or_else(|| ident.to_string());
        let window_width = args.width.unwrap_or(640);
        let window_height = args.height.unwrap_or(480);
        let has_actions = !variants.is_empty();
        // 有动作时必须实现命令 trait；没有动作时不加约束，display-only 视图零负担。
        let bound = if has_actions {
            quote! { where #ident: #commands_ident }
        } else {
            quote! {}
        };
        let on_command = if has_actions {
            quote! {
                let Some(view) = &mut self.view else {
                    return false;
                };
                if !view.dispatch(command, cx, &mut self.vm) {
                    return false;
                }
                // 先取走外部关窗事件（closed 回写 / on-close 动作），再重放绑定。
                view.flush(cx, &mut self.vm);
                view.apply_all(cx, &self.vm);
                true
            }
        } else {
            quote! { false }
        };
        quote! {
            /// VM 模式的壳：持有 VM 与视图，把 `Widget` 的全部样板转发掉。
            ///
            /// 业务只需要实现 [`#commands_ident`]；`build` / `on_event` / `on_command` /
            /// `sync` / `tick` 都由这里代劳。
            #[allow(dead_code)]
            #vis struct #ui_ident {
                vm: #ident,
                view: Option<#view_ident>,
                /// 打开其它窗口的通道（由窗口 App 注入）。
                launcher: Option<::std::sync::Arc<dyn ::weaveui::window::WindowLauncher>>,
            }

            #[allow(dead_code)]
            impl #ui_ident {
                /// 用一份 VM 建壳（视图在第一次 `build` 时物化）。
                pub fn new(vm: #ident) -> Self {
                    Self {
                        vm,
                        view: None,
                        launcher: None,
                    }
                }

                /// 注入窗口打开器：`<Window>` 绑定需要它。
                pub fn with_launcher(mut self, launcher: ::std::sync::Arc<dyn ::weaveui::window::WindowLauncher>) -> Self {
                    self.launcher = Some(launcher);
                    self
                }

                /// 读 VM。
                pub fn vm(&self) -> &#ident {
                    &self.vm
                }

                /// 改 VM：用生成的 `set_xxx` 才会记脏并被刷新。
                pub fn vm_mut(&mut self) -> &mut #ident {
                    &mut self.vm
                }

                /// 读视图（`build` 之后才有）。
                pub fn view(&self) -> Option<&#view_ident> {
                    self.view.as_ref()
                }

                /// 改视图句柄（逃生门）。
                pub fn view_mut(&mut self) -> Option<&mut #view_ident> {
                    self.view.as_mut()
                }

                /// 外部改过 VM 之后立即把脏字段写回（不等下一帧 `tick`）。
                pub fn refresh(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    if let Some(view) = &mut self.view {
                        view.flush(cx, &mut self.vm);
                    }
                }
            }

            impl ::weaveui::widget::Component for #ui_ident #bound {
                fn build(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>) -> ::weaveui::dom::Element {
                    let mut view = #view_ident::build(cx, &self.vm);
                    if let Some(launcher) = &self.launcher {
                        view.set_launcher(launcher.clone());
                    }
                    let root = view.root;
                    self.view = Some(view);
                    root
                }

                fn on(
                    &mut self,
                    event: &::weaveui::dom::UiEvent,
                    cx: &mut ::weaveui::widget::Ctx<'_>,
                ) -> ::weaveui::dom::EventFlow {
                    match &mut self.view {
                        Some(view) => view.on_event(event, cx),
                        None => ::weaveui::dom::EventFlow::Pass,
                    }
                }

                fn command(
                    &mut self,
                    command: &::weaveui::dom::RawCommand,
                    cx: &mut ::weaveui::widget::Ctx<'_>,
                ) -> bool {
                    #on_command
                }

                fn sync(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    if let Some(view) = &mut self.view {
                        view.sync(cx);
                    }
                }

                /// 每帧把外部改过的 VM（`vm_mut` + `set_xxx`）写回去。
                fn tick(&mut self, _dt: f64, cx: &mut ::weaveui::widget::Ctx<'_>) {
                    if let Some(view) = &mut self.view {
                        view.flush(cx, &mut self.vm);
                    }
                }
            }

            /// 窗口应用：交给 `::weaveui::window::run_app` 启动。
            #[allow(dead_code)]
            #vis struct #app_ident {
                vm: #ident,
            }

            #[allow(dead_code)]
            impl #app_ident {
                /// 用一份初始 VM 建窗口应用。
                pub fn new(vm: #ident) -> Self {
                    Self { vm }
                }
            }

            impl ::weaveui::window::WindowApp for #app_ident #bound {
                type Ui = #ui_ident;

                fn options(&self) -> ::weaveui::window::WindowOptions {
                    ::weaveui::window::WindowOptions::new(#window_title)
                        .size(#window_width, #window_height)
                }

                fn build_ui(self, launcher: ::std::sync::Arc<dyn ::weaveui::window::WindowLauncher>) -> Self::Ui {
                    #ui_ident::new(self.vm).with_launcher(launcher)
                }
            }
        }
    } else {
        quote! {}
    };

    // ---- 写入表达式 ----
    let bindings_all = resolved.iter().map(apply_tokens);
    let mut groups: BTreeMap<String, Vec<&Resolved>> = BTreeMap::new();
    for binding in resolved.iter().filter(|binding| !binding.is_ref) {
        groups.entry(binding.field.clone()).or_default().push(binding);
    }
    let flush_branches = groups.iter().map(|(field, list)| {
        let bit = bits[field];
        let applies = list.iter().map(|binding| apply_tokens(binding));
        quote! {
            if dirty & (1u32 << #bit) != 0 {
                #(#applies)*
            }
        }
    });
    // ---- setter ----
    let setters = bits.keys().map(|field| {
        let ty = &fields[field];
        let bit = bits[field];
        let field_ident = format_ident!("{}", field);
        let setter = format_ident!("set_{}", field);
        if each_fields.contains(field) {
            // 列表整体替换：不比较相等（`Vec<T>` 未必实现 PartialEq），永远记脏。
            quote! {
                pub fn #setter(&mut self, value: #ty) {
                    self.#field_ident = value;
                    self.__weaveui_dirty |= 1u32 << #bit;
                }
            }
        } else if type_name(ty) == "String" {
            quote! {
                pub fn #setter(&mut self, value: impl ::std::convert::Into<String>) {
                    let value = value.into();
                    if self.#field_ident == value {
                        return;
                    }
                    self.#field_ident = value;
                    self.__weaveui_dirty |= 1u32 << #bit;
                }
            }
        } else {
            quote! {
                pub fn #setter(&mut self, value: #ty) {
                    if self.#field_ident == value {
                        return;
                    }
                    self.#field_ident = value;
                    self.__weaveui_dirty |= 1u32 << #bit;
                }
            }
        }
    });

    let dispatch_binders = binder_idents.iter().map(|binder| {
        quote! {
            for row in self.#binder.iter_mut() {
                if row.on_command(command, cx) {
                    return true;
                }
            }
        }
    });
    let dispatch_dialogs = dialogs.iter().map(|dialog| {
        let field = &dialog.ident;
        quote! {
            if let Some(dialog) = &mut self.#field
                && dialog.on_command(command, cx)
            {
                return true;
            }
        }
    });
    let command_binders = binder_idents.iter().map(|binder| {
        quote! {
            for row in self.#binder.iter_mut() {
                if row.on_command(command, cx) {
                    return ::weaveui::markup::CommandFlow::Consumed;
                }
            }
        }
    });
    let binder_sync = binder_idents.iter().map(|binder| {
        quote! {
            for row in self.#binder.iter_mut() {
                row.sync(cx);
            }
        }
    });
    let sync_fields = idents.values();

    // Ref 绑定表：一字段一个 seen，版本变化时才重放该字段的所有写入。
    let mut ref_fields: Vec<String> = Vec::new();
    for binding in resolved.iter().filter(|binding| binding.is_ref) {
        if !ref_fields.contains(&binding.field) {
            ref_fields.push(binding.field.clone());
        }
    }
    for (field, _) in &ref_extras {
        if !ref_fields.contains(field) {
            ref_fields.push(field.clone());
        }
    }
    let ref_seen_fields = ref_fields.iter().map(|field| {
        let seen = format_ident!("__weaveui_ref_seen_{}", field);
        quote! { #seen: ::std::cell::Cell<u64> }
    });
    let ref_seen_inits = ref_fields.iter().map(|field| {
        let seen = format_ident!("__weaveui_ref_seen_{}", field);
        let source = format_ident!("{}", field);
        quote! { #seen: ::std::cell::Cell::new(vm.#source.version().get()) }
    });
    let ref_mark_seen = ref_fields.iter().map(|field| {
        let seen = format_ident!("__weaveui_ref_seen_{}", field);
        let source = format_ident!("{}", field);
        quote! { self.#seen.set(vm.#source.version().get()); }
    });
    let mut ref_groups: BTreeMap<String, Vec<TokenStream2>> = BTreeMap::new();
    for binding in resolved.iter().filter(|binding| binding.is_ref) {
        ref_groups
            .entry(binding.field.clone())
            .or_default()
            .push(apply_tokens(binding));
    }
    for (field, extra) in &ref_extras {
        ref_groups.entry(field.clone()).or_default().push(extra.clone());
    }
    let ref_scan_blocks = ref_groups.iter().map(|(field, applies)| {
        let seen = format_ident!("__weaveui_ref_seen_{}", field);
        let source = format_ident!("{}", field);
        quote! {
            {
                let version = vm.#source.version().get();
                if version != self.#seen.get() {
                    self.#seen.set(version);
                    #(#applies)*
                }
            }
        }
    });
    let ref_extras_all = ref_extras.iter().map(|(_, tokens)| tokens);

    let mut rewritten = item.clone();
    if let Fields::Named(target) = &mut rewritten.fields {
        target
            .named
            .push(syn::parse_quote! { #[doc(hidden)] __weaveui_dirty: u32 });
    }

    Ok(quote! {
        #rewritten

        #[allow(dead_code)]
        impl #ident {
            /// 未提交的脏位（测试 / 诊断用）。
            #[must_use]
            pub fn dirty(&self) -> u32 {
                self.__weaveui_dirty
            }

            /// 取走脏位（生成的 `flush` 内部用它）。
            pub fn take_dirty(&mut self) -> u32 {
                ::std::mem::take(&mut self.__weaveui_dirty)
            }

            #(#setters)*
        }

        /// XML 里 `on-click` / `on-change` 声明的动作。
        #[allow(dead_code, clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        #vis enum #action_ident {
            #(#variant_defs),*
        }

        /// 由 XML 生成的命令接口：**一个动作一个方法**，实现者提供业务操作。
        ///
        /// 参数由动作所在的控件决定：行 / 复合控件带 `index: usize`，
        /// `on-change` 在文本框上是 `value: &str`、在滑块上是 `value: f64`。
        #[allow(dead_code)]
        #vis trait #commands_ident {
            #(#trait_methods)*
        }

        #(#row_defs)*
        #(#dialog_defs)*

        /// XML 物化出的视图：每个 `id` 一个句柄字段。
        #[allow(dead_code)]
        #vis struct #view_ident {
            /// XML 根节点。
            pub root: ::weaveui::dom::Element,
            /// 根节点的主题基线（根不生成 `Control` 字段，但主题切换仍要重算）。
            root_structural: ::weaveui::markup::Structural,
            #(#view_fields,)*
            #(#binder_fields,)*
            #(#dialog_struct_fields,)*
            #(#window_struct_fields,)*
            #(#ref_seen_fields,)*
            actions: ::std::collections::HashMap<::weaveui::dom::Element, #action_ident>,
            /// 打开子窗口的通道（`ui` 模式自动注入，手动模式可 `set_launcher`）。
            launcher: Option<::std::sync::Arc<dyn ::weaveui::window::WindowLauncher>>,
        }

        #[allow(dead_code)]
        impl #view_ident {
            /// 注入窗口打开器（`<Window>` 绑定需要它）。
            pub fn set_launcher(
                &mut self,
                launcher: ::std::sync::Arc<dyn ::weaveui::window::WindowLauncher>,
            ) {
                self.launcher = Some(launcher);
            }

            /// 当前窗口打开器。
            pub fn launcher(&self) -> Option<&::std::sync::Arc<dyn ::weaveui::window::WindowLauncher>> {
                self.launcher.as_ref()
            }

            /// 物化 XML 并把当前 VM 值全量套用一次。
            pub fn build(
                cx: &mut ::weaveui::widget::Ctx<'_>,
                vm: &#ident,
            ) -> Self {
                let mut built = ::weaveui::markup::build(
                    cx,
                    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", #relative)),
                );
                let mut actions = ::std::collections::HashMap::new();
                #(#action_inserts)*
                let root = built.root();
                let mut view = Self {
                    root,
                    root_structural: built.root_structural(),
                    #(#takes,)*
                    #(#binder_inits,)*
                    #(#dialog_inits,)*
                    #(#window_inits,)*
                    #(#ref_seen_inits,)*
                    actions,
                    launcher: None,
                };
                view.apply_all(cx, vm);
                view
            }

            /// 全量套用一次（建树后调用；DOM 写入幂等，未变化不产生失效）。
            pub fn apply_all(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>, vm: &#ident) {
                #(#bindings_all)*
                #(#sync_calls)*
                #(#dialog_blocks)*
                #(#window_blocks)*
                #(#ref_extras_all)*
                self.mark_seen(vm);
            }

            /// 帧末扫描：只重放版本变化过的 `Ref` 绑定。
            ///
            /// 位置固定在命令与 tick 之后、布局之前，因此同一帧读到的文本宽度就是新值。
            pub fn scan(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>, vm: &#ident) {
                #(#ref_scan_blocks)*
            }

            /// 全量写入之后对齐版本号，避免下一帧重复写同一份值。
            fn mark_seen(&self, vm: &#ident) {
                #(#ref_mark_seen)*
            }

            /// 写脏字段 + 扫描 Ref：`vm.set_xxx(...)` 或直接 `Ref::set(...)` 之后调用。
            pub fn flush(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>, vm: &mut #ident) #flush_bound {
                // 先处理外部关窗（即使本帧没有脏位也要取走事件）。
                #(#window_close_events)*
                // 关窗本身不产生脏位：窗口开合判据必须每帧重放，open 仍为 true 时立即重开。
                #(#window_reopen_blocks)*
                let dirty = vm.take_dirty();
                if dirty != 0 {
                    #(#flush_branches)*
                    #(#each_branches)*
                    #(#dialog_blocks)*
                }
                self.scan(cx, vm);
            }

            /// 命令 → VM 接口：控件自管的命令自己消费，其余调 trait 方法。
            ///
            /// 返回是否消费。命令实现是黑盒，**调用方随后应 `apply_all(cx, &vm)`
            /// 重放一次绑定**（幂等写入，未变化的字段不产生失效）。
            ///
            /// 这是推荐入口：实现 [`#commands_ident`] 之后不需要再 match 动作枚举。
            #[allow(unused_variables)]
            pub fn dispatch<M: #commands_ident>(
                &mut self,
                command: &::weaveui::dom::RawCommand,
                cx: &mut ::weaveui::widget::Ctx<'_>,
                vm: &mut M,
            ) -> bool {
                #(#dispatch_binders)*
                #(#dispatch_dialogs)*
                #dialog_normalize_prelude
                #dispatch_tail
            }

            /// 命令入口：**先给控件自管**（折叠面板展开/收起），再映射业务动作。
            ///
            /// 手动模式：拿回动作枚举自己处理。自动模式用 [`Self::dispatch`]。
            pub fn handle_command(
                &mut self,
                command: &::weaveui::dom::RawCommand,
                cx: &mut ::weaveui::widget::Ctx<'_>,
            ) -> ::weaveui::markup::CommandFlow<#action_ident> {
                #(#command_binders)*
                #(#dialog_commands)*
                #dialog_normalize_prelude
                #normalize_block
                match self.action_of(command) {
                    Some(action) => ::weaveui::markup::CommandFlow::Action(action),
                    None => ::weaveui::markup::CommandFlow::Ignored,
                }
            }

            /// 命令 → 动作（点击 / 文本变化 / 滑块变化），不含控件自管的命令。
            #[must_use]
            pub fn action_of(&self, command: &::weaveui::dom::RawCommand) -> Option<#action_ident> {
                #(#dialog_lookups)*
                let key = match command {
                    ::weaveui::dom::RawCommand::Click { key, .. } => (*key)?,
                    ::weaveui::dom::RawCommand::TextChanged { key, .. }
                    | ::weaveui::dom::RawCommand::SliderChanged { key, .. } => *key,
                    _ => return None,
                };
                if let Some(action) = self.actions.get(&key) {
                    return Some(*action);
                }
                #(#typing_lookups)*
                #(#action_lookups)*
                #(#binder_lookups)*
                None
            }

            /// 命令目标是否落在本视图的 DOM 子树里（多视图宿主路由用）。
            #[must_use]
            pub fn owns(
                &self,
                cx: &::weaveui::widget::Ctx<'_>,
                command: &::weaveui::dom::RawCommand,
            ) -> bool {
                let Some(key) = command.key() else {
                    return false;
                };
                cx.belongs_to(self.root, key) #(|| #owns_lookups)*
            }

            /// 节点级事件转发：悬停 / 按下样式仍由控件自己实现。
            pub fn on_event(
                &mut self,
                event: &::weaveui::dom::UiEvent,
                cx: &mut ::weaveui::widget::Ctx<'_>,
            ) -> ::weaveui::dom::EventFlow {
                let _ = (event, cx);
                ::weaveui::dom::EventFlow::Pass
            }

            /// 主题变化：控件重建基线样式，再重放 XML 样式声明与显隐。
            pub fn sync(&mut self, cx: &mut ::weaveui::widget::Ctx<'_>) {
                self.root_structural.rebase(cx);
                #(self.#sync_fields.sync(cx);)*
                #(#binder_sync)*
                #(#dialog_syncs)*
            }
        }

        #ui_defs
    })
}

/// 绑定 → 具体写入种类（主视图与弹层共用；弹层的绑定字段同样属于 VM）。
fn resolve_binding(binding: &RawBinding, fields: &BTreeMap<String, Type>) -> Result<Resolved> {
    let Some(ty) = fields.get(&binding.field) else {
        return Err(Error::new(
            Span::call_site(),
            format!("绑定 {{{}}} 找不到字段 `{}`", binding.field, binding.field),
        ));
    };
    let is_ref = ref_inner(ty).is_some();
    let type_name = type_name(effective_type(ty));
    let is_string = type_name == "String";
    let is_f64 = type_name == "f64";
    let kind = match binding.attr {
        Attr::Text => Kind::Text,
        Attr::Value if is_string => Kind::Str,
        Attr::Value if is_numeric(&type_name) => Kind::Number,
        Attr::Value => {
            return Err(Error::new(
                Span::call_site(),
                format!(
                    "`value=\"{{{{{}}}}}\"` 需要 String 或数值字段，`{}` 是 {type_name}",
                    binding.field, binding.field
                ),
            ));
        }
        Attr::OnOff if type_name == "bool" => Kind::Bool,
        Attr::OnOff => {
            return Err(Error::new(
                Span::call_site(),
                format!(
                    "`on` / `checked` 绑定需要 bool 字段，`{}` 是 {type_name}",
                    binding.field
                ),
            ));
        }
        Attr::Disabled if type_name == "bool" => Kind::Enabled,
        Attr::Disabled => {
            return Err(Error::new(
                Span::call_site(),
                format!("`disabled` 绑定需要 bool 字段，`{}` 是 {type_name}", binding.field),
            ));
        }
        Attr::Test if type_name == "bool" => Kind::Visible,
        Attr::Test => {
            return Err(Error::new(
                Span::call_site(),
                format!("`test` 绑定需要 bool 字段，`{}` 是 {type_name}", binding.field),
            ));
        }
        Attr::TableRows => Kind::TableRows,
    };
    Ok(Resolved {
        node: binding.node.clone(),
        field: binding.field.clone(),
        kind,
        is_string,
        is_f64,
        is_ref,
    })
}

fn apply_tokens(binding: &Resolved) -> TokenStream2 {
    apply_to(binding, &quote!(vm))
}

fn apply_to(binding: &Resolved, receiver: &TokenStream2) -> TokenStream2 {
    let control = format_ident!("{}", binding.node.replace('-', "_"));
    let field = format_ident!("{}", binding.field);
    let value = if binding.is_ref {
        quote! { #receiver.#field.get() }
    } else {
        quote! { #receiver.#field }
    };
    match binding.kind {
        Kind::Text if binding.is_string => {
            quote! { self.#control.set_text(cx, #value.as_str()); }
        }
        Kind::Text => quote! { self.#control.set_text(cx, &(#value).to_string()); },
        Kind::Str => quote! { self.#control.set_str(cx, #value.as_str()); },
        Kind::Number if binding.is_f64 => quote! { self.#control.set_number(cx, #value); },
        Kind::Number => quote! { self.#control.set_number(cx, #value as f64); },
        Kind::Bool => quote! { self.#control.set_bool(cx, #value); },
        Kind::Enabled => quote! { self.#control.set_enabled(cx, !#value); },
        Kind::Visible => quote! { self.#control.set_visible(cx, #value); },
        Kind::TableRows => quote! { self.#control.set_rows(cx, #value.clone()); },
    }
}

/// `Ref<T>` 的内层类型；其它类型返回 `None`。
fn ref_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    let segment = path.path.segments.last()?;
    if segment.ident != "Ref" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    args.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    })
}

/// 绑定种类按 `Ref<T>` 的 `T` 判定，普通字段原样返回。
fn effective_type(ty: &Type) -> &Type {
    ref_inner(ty).unwrap_or(ty)
}

fn is_ref_field(fields: &BTreeMap<String, Type>, field: &str) -> bool {
    fields.get(field).is_some_and(|ty| ref_inner(ty).is_some())
}

fn type_name(ty: &Type) -> String {
    match ty {
        Type::Path(path) => path
            .path
            .segments
            .last()
            .map(|segment| segment.ident.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn is_numeric(name: &str) -> bool {
    matches!(
        name,
        "f64"
            | "f32"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
    )
}

fn field_ident(id: &str) -> Result<Ident> {
    let rust = id.replace('-', "_");
    let ident = syn::parse_str::<Ident>(&rust)
        .map_err(|_| Error::new(Span::call_site(), format!("id=\"{id}\" 不是合法的 Rust 标识符")))?;
    if ident == "root" || ident == "actions" {
        return Err(Error::new(
            Span::call_site(),
            format!("id=\"{id}\" 与生成的字段冲突（root / actions 是保留名）"),
        ));
    }
    Ok(ident)
}

fn pascal(name: &str) -> String {
    let mut out = String::new();
    for part in name.split(['-', '_']) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

type ParsedXml = (Option<String>, Scope, Vec<ForSpec>, Vec<DialogSpec>, Vec<WindowSpec>);

fn parse_xml(xml: &str) -> Result<ParsedXml> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|error| Error::new(Span::call_site(), format!("XML 解析失败：{error}")))?;
    let root = doc.root_element();
    if matches!(root.tag_name().name(), "for" | "Dialog") {
        return Err(Error::new(
            Span::call_site(),
            "根元素不能是 <for> / <Dialog>（Widget::build 没有父节点，请包一层容器）",
        ));
    }
    let mut scope = Scope::default();
    let mut fors = Vec::new();
    let mut dialogs = Vec::new();
    let mut windows = Vec::new();
    walk(root, &mut scope, &mut fors, &mut dialogs, &mut windows, WalkCtx::Main)?;
    let root_id = root.attribute("id").map(str::to_owned);
    Ok((root_id, scope, fors, dialogs, windows))
}

fn walk(
    node: roxmltree::Node<'_, '_>,
    scope: &mut Scope,
    fors: &mut Vec<ForSpec>,
    dialogs: &mut Vec<DialogSpec>,
    windows: &mut Vec<WindowSpec>,
    ctx: WalkCtx,
) -> Result<()> {
    let tag = node.tag_name().name().to_owned();

    if tag == "Window" {
        if ctx != WalkCtx::Main {
            return Err(Error::new(
                Span::call_site(),
                "<Window> 只能放在主视图里（行模板 / 弹层里暂不支持）",
            ));
        }
        let id = node
            .attribute("id")
            .ok_or_else(|| Error::new(Span::call_site(), "<Window> 需要 id"))?;
        if scope.ids.contains_key(id)
            || fors.iter().any(|spec| spec.ident == id)
            || dialogs.iter().any(|dialog| dialog.ident == id)
            || windows.iter().any(|window| window.ident == id)
        {
            return Err(Error::new(Span::call_site(), format!("XML 里 id=\"{id}\" 重复")));
        }
        let open = node.attribute("open").and_then(binding_ref).ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!("<Window id=\"{id}\"> 需要 open=\"{{字段}}\"（VM 上的 bool）"),
            )
        })?;
        let vm_type = node.attribute("vm").ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!("<Window id=\"{id}\"> 需要 vm=\"TypeName\"（另一个带 ui 模式的 view_model）"),
            )
        })?;
        let vm_type = syn::parse_str::<Ident>(vm_type)
            .map_err(|_| Error::new(Span::call_site(), format!("<Window id=\"{id}\"> 的 vm 不是合法类型名")))?;
        let title = node.attribute("title").unwrap_or(id).to_owned();
        let parse_size = |name: &str, default: u32| -> Result<u32> {
            match node.attribute(name) {
                None => Ok(default),
                Some(value) => value.parse::<u32>().map_err(|_| {
                    Error::new(
                        Span::call_site(),
                        format!("<Window id=\"{id}\"> 的 {name} 需要非负整数"),
                    )
                }),
            }
        };
        if node.attribute("closed").is_some() {
            return Err(Error::new(
                Span::call_site(),
                format!(
                    "<Window id=\"{id}\"> 不支持 closed 绑定；外部关窗请用 on-close=\"Action\" 命令，\
                     在命令实现里用 set_xxx 改 VM 状态"
                ),
            ));
        }
        let on_close = node
            .attribute("on-close")
            .map(|value| {
                syn::parse_str::<Ident>(value.trim())
                    .map(|ident| ident.to_string())
                    .map_err(|_| {
                        Error::new(
                            Span::call_site(),
                            format!("<Window id=\"{id}\"> 的 on-close 不是合法动作名"),
                        )
                    })
            })
            .transpose()?;
        let width = parse_size("width", 640)?;
        let height = parse_size("height", 480)?;
        if node.children().any(|child| child.is_element()) {
            return Err(Error::new(
                Span::call_site(),
                format!("<Window id=\"{id}\"> 不支持内联内容；把子窗口写进另一个 XML，并用 vm=\"TypeName\" 指向它"),
            ));
        }
        windows.push(WindowSpec {
            ident: field_ident(id)?,
            open: open.to_owned(),
            vm_type,
            on_close,
            title,
            width,
            height,
        });
        return Ok(());
    }

    if tag == "Dialog" {
        if ctx != WalkCtx::Main {
            return Err(Error::new(
                Span::call_site(),
                "<Dialog> 只能放在主视图里（行模板 / 弹层内部暂不支持）",
            ));
        }
        let id = node
            .attribute("id")
            .ok_or_else(|| Error::new(Span::call_site(), "<Dialog> 需要 id（它决定生成的字段名）"))?;
        if scope.ids.contains_key(id)
            || fors.iter().any(|spec| spec.ident == id)
            || dialogs.iter().any(|dialog| dialog.ident == id)
        {
            return Err(Error::new(Span::call_site(), format!("XML 里 id=\"{id}\" 重复")));
        }
        let open = node.attribute("open").and_then(binding_ref).ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!("<Dialog id=\"{id}\"> 需要 open=\"{{字段}}\"（VM 上的 bool）"),
            )
        })?;
        let mask = match node.attribute("mask") {
            Some(value) => parse_bool(value, "mask")?,
            None => true,
        };
        let dismiss_action = node
            .attribute("on-dismiss")
            .map(|value| syn::parse_str::<Ident>(value.trim()).map(|ident| ident.to_string()));
        let dismiss_action = match dismiss_action {
            Some(Ok(name)) => Some(name),
            Some(Err(_)) => {
                return Err(Error::new(
                    Span::call_site(),
                    format!("<Dialog id=\"{id}\"> 的 on-dismiss 不是合法的动作名"),
                ));
            }
            None => None,
        };
        let (escape, outside) = match node.attribute("dismiss") {
            Some("none") => (false, false),
            Some("escape") => (true, false),
            Some("outside") => (false, true),
            Some("all") => (true, true),
            Some(other) => {
                return Err(Error::new(
                    Span::call_site(),
                    format!("<Dialog id=\"{id}\"> 的 dismiss=\"{other}\" 非法（none/escape/outside/all）"),
                ));
            }
            // 默认：声明了 on-dismiss 才让框架拦截，否则拦截了也没人处理。
            None => (dismiss_action.is_some(), dismiss_action.is_some()),
        };
        if (escape || outside) && dismiss_action.is_none() {
            return Err(Error::new(
                Span::call_site(),
                format!("<Dialog id=\"{id}\"> 声明了 dismiss 但没有 on-dismiss=\"动作名\"，关闭请求没人处理"),
            ));
        }

        let mut attrs: Vec<(String, String)> = Vec::new();
        for attribute in node.attributes() {
            if matches!(attribute.name(), "id" | "open" | "mask" | "dismiss" | "on-dismiss") {
                continue;
            }
            let value = attribute.value();
            if value.contains('{') {
                return Err(Error::new(
                    Span::call_site(),
                    format!("<Dialog id=\"{id}\"> 的属性暂不支持绑定（`{{字段}}`）"),
                ));
            }
            attrs.push((attribute.name().to_owned(), value.to_owned()));
        }

        // `build_in` 只接受单根文档：内容统一裹一层无样式容器（面板样式由控件面板承担）。
        let mut template = format!("<Div id=\"{id}__body\">");
        let mut inner = Scope::default();
        let mut inner_fors = Vec::new();
        for child in node.children().filter(|child| child.is_element()) {
            walk(
                child,
                &mut inner,
                &mut inner_fors,
                &mut Vec::new(),
                &mut Vec::new(),
                WalkCtx::Dialog,
            )?;
            template.push_str(&serialize(child));
        }
        if !inner_fors.is_empty() {
            return Err(Error::new(
                Span::call_site(),
                format!("<Dialog id=\"{id}\"> 里暂时不支持 <for>"),
            ));
        }
        template.push_str("</Div>");

        dialogs.push(DialogSpec {
            ident: field_ident(id)?,
            open: open.to_owned(),
            mask,
            escape,
            outside,
            dismiss_action,
            attrs,
            template_xml: template,
            scope: inner,
        });
        return Ok(());
    }

    if tag == "for" {
        if ctx != WalkCtx::Main {
            return Err(Error::new(
                Span::call_site(),
                "不支持嵌套 <for>（行模板 / 弹层里再放重复区留给后续版本）",
            ));
        }
        let id = node
            .attribute("id")
            .ok_or_else(|| Error::new(Span::call_site(), "<for> 需要 id（它决定生成的 binder 字段名）"))?;
        if scope.ids.contains_key(id) || fors.iter().any(|spec| spec.ident == id) {
            return Err(Error::new(Span::call_site(), format!("XML 里 id=\"{id}\" 重复")));
        }
        let each = node.attribute("each").and_then(binding_ref).ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!("<for id=\"{id}\"> 需要 each=\"{{字段}}\"（VM 上的 Vec<T>）"),
            )
        })?;
        let key = node.attribute("key").ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!("<for id=\"{id}\"> 需要 key=\"字段\"（数据项上用来对齐行的字段）"),
            )
        })?;
        syn::parse_str::<Ident>(key).map_err(|_| {
            Error::new(
                Span::call_site(),
                format!("<for id=\"{id}\"> 的 key=\"{key}\" 不是合法的字段名"),
            )
        })?;
        let templates: Vec<roxmltree::Node<'_, '_>> = node.children().filter(|child| child.is_element()).collect();
        if templates.len() != 1 {
            return Err(Error::new(
                Span::call_site(),
                format!("<for id=\"{id}\"> 必须恰好有一个元素子节点作为行模板"),
            ));
        }
        let template = templates[0];
        let root_id = template.attribute("id").ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!(
                    "<for id=\"{id}\"> 的行模板根元素 <{}> 需要 id",
                    template.tag_name().name()
                ),
            )
        })?;
        let mut template_scope = Scope::default();
        walk(
            template,
            &mut template_scope,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            WalkCtx::Row,
        )?;
        fors.push(ForSpec {
            id: id.to_owned(),
            ident: field_ident(id)?,
            each: each.to_owned(),
            key: key.to_owned(),
            root_id: root_id.to_owned(),
            template_xml: serialize(template),
            scope: template_scope,
        });
        return Ok(());
    }

    let id = node.attribute("id").map(str::to_owned);
    if let Some(id) = &id {
        if let Some(previous) = scope.ids.insert(id.clone(), tag.clone()) {
            return Err(Error::new(
                Span::call_site(),
                format!("XML 里 id=\"{id}\" 重复（<{previous}> 与 <{tag}>）"),
            ));
        }
        if fors.iter().any(|spec| spec.ident == id) {
            return Err(Error::new(
                Span::call_site(),
                format!("XML 里 id=\"{id}\" 重复（与 <for> 冲突）"),
            ));
        }
    }

    for attribute in node.attributes() {
        let name = attribute.name();
        let value = attribute.value();

        if name.starts_with("on:") {
            return Err(Error::new(
                Span::call_site(),
                format!("<{tag}> 上的 {name} 写法不受支持；事件属性请用连字符，例如 on-click"),
            ));
        }

        if name.strip_prefix("on-").is_some() {
            let node = id.clone().ok_or_else(|| {
                Error::new(
                    Span::call_site(),
                    format!("<{tag}> 上的 {name}=\"{value}\" 需要 id 属性（动作按节点身份寻址）"),
                )
            })?;
            let variant = value.trim();
            syn::parse_str::<Ident>(variant).map_err(|_| {
                Error::new(
                    Span::call_site(),
                    format!("动作名 \"{variant}\" 不是合法的 Rust 标识符（例如 Increment）"),
                )
            })?;
            scope.actions.push(RawAction {
                name: variant.to_owned(),
                node,
                indexed: ctx == WalkCtx::Row
                    || matches!(tag.as_str(), "Tabs" | "Select" | "List" | "RadioGroup" | "Pagination"),
                payload: action_payload(&tag, name),
            });
            continue;
        }

        let Some(attr) = attr_of(name) else {
            // 绑定语法写在不受支持的属性上：报错，不要静默丢弃（`{...}` 一定是绑定意图）。
            if let Some(field) = binding_ref(value) {
                return Err(Error::new(
                    Span::call_site(),
                    format!(
                        "<{tag}> 的属性 {name}=\"{{{field}}}\" 不支持绑定\
                         （可绑定：text / value / current / page / selected / on / checked / disabled / test）"
                    ),
                ));
            }
            if name == "each" {
                return Err(Error::new(
                    Span::call_site(),
                    format!("each 只能写在 <for> 上，<{tag}> 不支持"),
                ));
            }
            continue;
        };
        let Some(field) = binding_ref(value) else {
            // 字面量（静态文本 / 初始值），不是绑定。
            continue;
        };
        let node = id.clone().ok_or_else(|| {
            Error::new(
                Span::call_site(),
                format!("<{tag}> 上的 {name}=\"{{{field}}}\" 需要 id 属性（绑定按节点句柄寻址）"),
            )
        })?;
        if attr == Attr::Test && tag != "if" {
            return Err(Error::new(
                Span::call_site(),
                format!("test 绑定只能写在 <if> 上，<{tag}> 不支持"),
            ));
        }
        let field = syn::parse_str::<Ident>(field).map_err(|_| {
            Error::new(
                Span::call_site(),
                format!("绑定 {{{field}}} 只支持直接字段（`a.b` 形式的路径留给后续版本）"),
            )
        })?;
        scope.bindings.push(RawBinding {
            node,
            field: field.to_string(),
            attr,
        });
    }

    for child in node.children().filter(|child| child.is_element()) {
        walk(child, scope, fors, dialogs, windows, ctx)?;
    }
    Ok(())
}

/// `mask="true"` 之类的布尔字面量属性。
fn parse_bool(value: &str, name: &str) -> Result<bool> {
    match value.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(Error::new(
            Span::call_site(),
            format!("属性 {name}=\"{other}\" 只支持 true / false"),
        )),
    }
}

/// 命令携带什么载荷：由属性名 + 标签决定（`on-change` 在文本/数值控件上才有值）。
fn action_payload(tag: &str, attribute: &str) -> Payload {
    if attribute != "on-change" {
        return Payload::None;
    }
    match tag {
        "Input" | "InputNumber" => Payload::Text,
        "Slider" => Payload::Number,
        _ => Payload::None,
    }
}

/// `PascalCase` → `snake_case`（`PickList` → `pick_list`）。
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (index, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.extend(ch.to_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn attr_of(name: &str) -> Option<Attr> {
    match name {
        "text" => Some(Attr::Text),
        // `current`（Steps）/ `page`（Pagination）/ `selected`（复合控件）都是数值写入
        "value" | "current" | "page" | "selected" => Some(Attr::Value),
        "on" | "checked" | "open" => Some(Attr::OnOff),
        "disabled" => Some(Attr::Disabled),
        "test" => Some(Attr::Test),
        "rows" => Some(Attr::TableRows),
        _ => None,
    }
}

/// `"{title}"` → `Some("title")`；字面量 → `None`。
fn binding_ref(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let inner = trimmed.strip_prefix('{')?.strip_suffix('}')?.trim();
    (!inner.is_empty()).then_some(inner)
}

/// 把模板元素重新序列化成 XML 字面量（逐行 `build_in` 用）。
fn serialize(node: roxmltree::Node<'_, '_>) -> String {
    let mut out = String::new();
    write_node(&mut out, node);
    out
}

fn write_node(out: &mut String, node: roxmltree::Node<'_, '_>) {
    let tag = node.tag_name().name();
    out.push('<');
    out.push_str(tag);
    for attribute in node.attributes() {
        out.push(' ');
        out.push_str(attribute.name());
        out.push_str("=\"");
        escape_into(out, attribute.value());
        out.push('"');
    }
    let has_content = node.children().any(|child| {
        child.is_element() || (child.is_text() && child.text().is_some_and(|text| !text.trim().is_empty()))
    });
    if !has_content {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in node.children() {
        if child.is_element() {
            write_node(out, child);
        } else if let Some(text) = child.text() {
            escape_into(out, text);
        }
    }
    out.push_str("</");
    out.push_str(tag);
    out.push('>');
}

fn escape_into(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
}
