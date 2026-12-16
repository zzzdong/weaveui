//! 分层依赖守卫（`docs/DESIGN.md` §2）。
//!
//! 规格里的依赖方向此前只有文字约束，没有自动化保护。这里扫描源码模块之间的
//! `crate::<module>` 引用，任何越界依赖都让测试失败。
//!
//! 判定口径：
//! - 只扫描**代码**：`//` 行注释连同行尾注释一并剥离（规格文档注释里会提到被禁止的模块名）；
//! - 跳过 `#[cfg(test)]` 修饰的 item（常规是文件末尾的 `mod tests { .. }`），只跳过该项本身，
//!   不会因较早的 `#[cfg(test)]` 项丢弃文件剩余代码；
//! - 规则是**白名单**：每层列出允许依赖的模块，未列入即违规——新增反向依赖必须显式改这里，
//!   与「先改文档再改代码」同一纪律。

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// 一个模块允许依赖的同 crate 模块（白名单）。
struct Rule {
    /// 模块目录名（`src/<name>`）；根目录单文件用 `""` 表示。
    module: &'static str,
    allowed: &'static [&'static str],
}

const RULES: &[Rule] = &[
    // 底座：几何零跨模块依赖。
    Rule {
        module: "geom",
        allowed: &["geom"],
    },
    // 身份是叶子模块。
    Rule {
        module: "",
        allowed: &["geom", "text", "editor", "id"],
    },
    // 文本只依赖几何；独占 parley。
    Rule {
        module: "text",
        allowed: &["geom", "text"],
    },
    // 渲染是纯 IR + 光栅后端，不认识 DOM / 布局 / 运行时。
    Rule {
        module: "render",
        allowed: &["geom", "text", "render"],
    },
    // DOM 是结构真源：不得依赖布局 / 场景 / 运行时 / 控件 / 平台。
    Rule {
        module: "dom",
        allowed: &["dom", "geom", "id", "text", "editor"],
    },
    // 布局只读 DOM 与几何；测量经 `MeasureProvider` 注入，不认识文本引擎。
    // `id` 是叶子（slotmap key），引擎用它把 flex 节点关联回实体。
    Rule {
        module: "layout",
        allowed: &["layout", "dom", "geom", "id"],
    },
    // 场景只读 DOM + 渲染 + 文本 IR。
    Rule {
        module: "scene",
        allowed: &["scene", "dom", "geom", "render", "text"],
    },
    // 控件层不认识运行时 / 平台 / 场景。
    Rule {
        module: "widget",
        allowed: &["widget", "dom", "geom", "id", "text"],
    },
    // 运行时是组合根：不得依赖平台层（平台在它上面）。
    Rule {
        module: "runtime",
        allowed: &[
            "runtime", "dom", "geom", "layout", "render", "scene", "text", "widget", "editor", "id", "window",
        ],
    },
    // XML 视图层是控件的客户端。
    Rule {
        module: "markup",
        allowed: &["markup", "dom", "geom", "id", "text", "widget"],
    },
    // 窗口概念（不依赖 winit 的那部分）只被平台层与运行时使用。
    // `platform` 的唯一引用是 `#[cfg(feature = "winit")]` 下的启动器重导出。
    Rule {
        module: "window",
        allowed: &["window", "runtime", "widget", "dom", "geom", "id", "platform"],
    },
    // 平台层是最外层适配器，可以认识底层 dom/geom/runtime/scene/window；
    // 反向依赖 runtime → platform 已被 runtime 规则守卫，这里仅钉住正向允许集。
    Rule {
        module: "platform",
        allowed: &["platform", "dom", "geom", "runtime", "scene", "window"],
    },
];

/// 源码根目录。
fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// 去掉行注释与 `#[cfg(test)]` 项，返回仅剩的代码文本。
///
/// 只跳过 `#[cfg(test)]` **修饰的那一个 item**（常规是文件末尾的 `mod tests { .. }`），
/// 而不是从第一个 `#[cfg(test)]` 起丢掉文件剩余部分：否则一个早于测试模块的
/// `#[cfg(test)] use ...` 会让后面的所有越界依赖逃过守卫。
fn code_only(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut pending_test_item = false;
    let mut skip_depth = 0i32;
    for line in source.lines() {
        let trimmed = line.trim_start();
        if skip_depth > 0 {
            skip_depth += brace_delta(line);
            if skip_depth <= 0 {
                skip_depth = 0;
            }
            continue;
        }
        if pending_test_item {
            // 属性后可能有空行 / 更多属性；等到真正的 item 行再决定跳过范围。
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            pending_test_item = false;
            let depth = brace_delta(line);
            if depth > 0 {
                skip_depth = depth;
            }
            continue;
        }
        if trimmed.starts_with("#[cfg(test)]") {
            pending_test_item = true;
            continue;
        }
        // 行注释：源码里没有包含 `//` 的字符串字面量参与模块路径，直接截断即可。
        let code = match line.find("//") {
            Some(index) => &line[..index],
            None => line,
        };
        out.push_str(code);
        out.push('\n');
    }
    out
}

/// 一行里花括号的净增量；忽略字符串字面量与行注释里的括号。
fn brace_delta(line: &str) -> i32 {
    let mut depth = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '/' if chars.peek() == Some(&'/') => break,
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// 从清洗后的源码文本提取 `crate::<module>` 引用。
///
/// 同时处理两种写法：`crate::dom`（单路径）与 `crate::{dom, scene}`（分组导入）——
/// 分组导入若按单路径提取会得到空串，整组模块逃过扫描。
fn scan_modules(code: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for token in code.split("crate::").skip(1) {
        if let Some(group) = token.strip_prefix('{') {
            let body = group.split('}').next().unwrap_or(group);
            for part in body.split(',') {
                insert_module(&mut found, part.trim());
            }
        } else {
            insert_module(&mut found, token);
        }
    }
    found
}

fn insert_module(found: &mut BTreeSet<String>, token: &str) {
    let module: String = token
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if !module.is_empty() {
        found.insert(module);
    }
}

/// 收集一个目录下所有 Rust 源文件的 `crate::<module>` 引用。
fn referenced_modules(files: &[PathBuf]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for file in files {
        let source = fs::read_to_string(file).unwrap_or_else(|error| panic!("读取 {file:?} 失败: {error}"));
        let code = code_only(&source);
        found.extend(scan_modules(&code));
    }
    found
}

/// 递归收集目录下的 `.rs` 文件。
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).unwrap_or_else(|error| panic!("读取目录 {dir:?} 失败: {error}"));
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn code_only_skips_test_items_without_hiding_later_code() {
    let source = concat!(
        "#[cfg(test)]\n",
        "use crate::dom::HiddenUse;\n",
        "use crate::layout::VisibleUse;\n",
        "#[cfg(test)]\n",
        "mod tests {\n",
        "    use crate::scene::HiddenInTests;\n",
        "}\n",
        "use crate::widget::Tail;\n",
    );
    let code = code_only(source);
    assert!(!code.contains("crate::dom::HiddenUse"), "cfg(test) item 本身应跳过");
    assert!(code.contains("crate::layout::VisibleUse"), "正常代码必须继续扫描");
    assert!(!code.contains("crate::scene::HiddenInTests"), "测试模块内容应跳过");
    assert!(
        code.contains("crate::widget::Tail"),
        "测试模块之后的代码仍要扫描，不能被提前截断"
    );
}

#[test]
fn grouped_imports_are_scanned_per_member() {
    // `use crate::{a, b};` 的成员必须逐个进入扫描结果，否则整组越界依赖逃过守卫。
    let code = code_only("use crate::{dom, scene::Scene};\nuse crate::widget::Tail;\n");
    let modules = scan_modules(&code);
    assert!(modules.contains("dom"));
    assert!(modules.contains("scene"), "分组导入的每个成员都要被提取");
    assert!(modules.contains("widget"));
}

#[test]
fn widget_contract_stays_logical() {
    let path = source_root().join("widget/ctx.rs");
    let source = fs::read_to_string(&path).unwrap_or_else(|error| panic!("读取 {path:?} 失败: {error}"));
    let start = source.find("pub trait Widget").expect("Widget trait 必须存在");
    let rest = &source[start..];
    let end = rest.find("\n}\n").expect("Widget trait 必须有结束大括号");
    let contract = &rest[..end];
    for forbidden in ["fn measure", "fn arrange", "fn paint", "fn hit_test", "fn layout("] {
        assert!(
            !contract.contains(forbidden),
            "Widget 是逻辑控制器，不得承担视觉协议：出现 `{forbidden}`"
        );
    }
}

#[test]
fn modules_only_depend_on_their_allowed_layers() {
    let root = source_root();
    let mut violations: Vec<String> = Vec::new();

    for rule in RULES {
        let (dir, files) = if rule.module.is_empty() {
            // 根目录单文件（`lib.rs` / `editor.rs` / `id.rs`）。
            let entries: Vec<PathBuf> = fs::read_dir(&root)
                .expect("读取 src 目录")
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "rs"))
                .collect();
            (root.clone(), entries)
        } else {
            let dir = root.join(rule.module);
            if !dir.is_dir() {
                continue;
            }
            let files = rust_files(&dir);
            (dir, files)
        };

        let allowed: BTreeSet<&str> = rule.allowed.iter().copied().collect();
        for module in referenced_modules(&files) {
            // `crate::<自身模块名>` 是模块内部引用，规则表里已列；这里只报未列入者。
            if !allowed.contains(module.as_str()) {
                violations.push(format!(
                    "{} 依赖了 crate::{module}（允许: {:?}）",
                    dir.strip_prefix(&root).unwrap_or(&dir).display(),
                    rule.allowed
                ));
            }
        }
    }

    assert!(
        violations.is_empty(),
        "分层依赖越界（见 docs/DESIGN.md §2）:\n{}",
        violations.join("\n")
    );
}

#[test]
fn rules_cover_every_src_module() {
    // 每个 src 子目录 / 根文件集都必须在 RULES 中登记，新增模块不得绕过守卫。
    let root = source_root();
    let mut seen_modules = std::collections::BTreeSet::new();
    let mut root_file_count = 0usize;
    for entry in fs::read_dir(&root).expect("读取 src 目录").flatten() {
        let path = entry.path();
        if path.is_dir() {
            let dir_name = path.file_name().unwrap().to_string_lossy().to_string();
            if dir_name == "lib" {
                // Rust 2018+ 的 lib/ 内联根；把目录名作为模块名登记。
                seen_modules.insert(dir_name);
            } else {
                seen_modules.insert(dir_name);
            }
        } else if path.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
            root_file_count += 1;
        }
    }

    let covered: std::collections::BTreeSet<&str> = RULES.iter().map(|r| r.module).collect();
    // 根目录单文件（""）规则覆盖所有 .rs；有根 .rs 就必须登记 ""。
    if root_file_count > 0 {
        assert!(
            covered.contains(""),
            "src 根目录存在 .rs 文件但 RULES 里没有 module=\"\" 规则"
        );
    }
    for module in seen_modules {
        assert!(
            covered.contains(module.as_str()),
            "src/{module} 目录没有对应的 RULES 条目——请在 tests/architecture.rs 的 RULES 表里登记"
        );
    }
}

#[test]
fn leaf_modules_do_not_reach_upwards() {
    // `id` 是身份叶子：除了 slotmap 之类的第三方依赖，不应引用任何 crate 模块。
    let source = fs::read_to_string(source_root().join("id.rs")).expect("读取 id.rs");
    let code = code_only(&source);
    assert!(!code.contains("crate::"), "id.rs 是叶子模块，不得依赖其它 crate 模块");
}

#[test]
fn dom_does_not_reference_rendering_layers() {
    // 显式钉住最关键的一条：DOM 是结构真源，不能反向认识布局 / 场景 / 运行时。
    let files = rust_files(&source_root().join("dom"));
    let modules = referenced_modules(&files);
    for forbidden in ["layout", "scene", "runtime", "widget", "platform"] {
        assert!(!modules.contains(forbidden), "dom 不得依赖 crate::{forbidden}");
    }
}
