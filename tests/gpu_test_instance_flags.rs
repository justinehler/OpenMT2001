//! Ensure every `wgpu::Instance::new` call strips `VK_EXT_debug_utils` on Linux
//! in test builds (#844, #1415). A raw `wgpu::Instance::new` that bypasses
//! `without_debug_utils_for_tests` lets parallel test threads race the Vulkan
//! loader inside `vkSetDebugUtilsObjectNameEXT`.
use std::{
    fs,
    path::{Path, PathBuf},
};
use syn::visit::{self, Visit};

#[derive(Default)]
struct ScopeCounts {
    name: String,
    instance_new: usize,
    without_debug_utils: usize,
}

#[derive(Default)]
struct InstanceAudit {
    file: String,
    stack: Vec<ScopeCounts>,
    total_instance_new: usize,
    unguarded: Vec<String>,
}

fn ends_with_segments(path: &syn::Path, expected: &[&str]) -> bool {
    let segments: Vec<_> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    segments.len() >= expected.len()
        && segments[segments.len() - expected.len()..]
            .iter()
            .zip(expected)
            .all(|(actual, want)| actual == want)
}

impl InstanceAudit {
    fn push_scope(&mut self, name: String) {
        self.stack.push(ScopeCounts {
            name,
            ..Default::default()
        });
    }

    fn pop_scope(&mut self) {
        let scope = self.stack.pop().expect("balanced scope stack");
        if scope.instance_new > scope.without_debug_utils {
            self.unguarded.push(format!(
                "{}::{} ({} Instance::new vs {} without_debug_utils_for_tests)",
                self.file, scope.name, scope.instance_new, scope.without_debug_utils
            ));
        }
    }
}

impl<'ast> Visit<'ast> for InstanceAudit {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.push_scope(item.sig.ident.to_string());
        visit::visit_item_fn(self, item);
        self.pop_scope();
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.push_scope(item.sig.ident.to_string());
        visit::visit_impl_item_fn(self, item);
        self.pop_scope();
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(expr_path) = &*call.func {
            if ends_with_segments(&expr_path.path, &["Instance", "new"]) {
                self.total_instance_new += 1;
                if let Some(scope) = self.stack.last_mut() {
                    scope.instance_new += 1;
                }
            } else if ends_with_segments(&expr_path.path, &["without_debug_utils_for_tests"])
                && let Some(scope) = self.stack.last_mut()
            {
                scope.without_debug_utils += 1;
            }
        }
        visit::visit_expr_call(self, call);
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_wgpu_instance_creation_strips_debug_utils_for_tests() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for subdir in ["src", "crates"] {
        collect_rs_files(&root.join(subdir), &mut files);
    }
    files.sort();

    let mut total_sites = 0;
    let mut unguarded = Vec::new();
    for path in files {
        let source = fs::read_to_string(&path).unwrap();
        if !source.contains("Instance::new") {
            continue;
        }
        let syntax = syn::parse_file(&source).unwrap_or_else(|error| {
            panic!("failed to parse {}: {error}", path.display());
        });
        let relative = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let mut audit = InstanceAudit {
            file: relative,
            ..Default::default()
        };
        audit.visit_file(&syntax);
        total_sites += audit.total_instance_new;
        unguarded.extend(audit.unguarded);
    }

    assert!(
        total_sites >= 7,
        "expected at least 7 wgpu::Instance::new sites across src/ and crates/, found {total_sites}"
    );
    assert!(
        unguarded.is_empty(),
        "wgpu::Instance::new sites missing without_debug_utils_for_tests:\n{}",
        unguarded.join("\n")
    );
}
