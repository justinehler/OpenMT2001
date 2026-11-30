use syn::visit::{self, Visit};

fn colour_receiver(expression: &syn::Expr) -> bool {
    matches!(expression, syn::Expr::Field(field)
        if matches!(&field.member, syn::Member::Named(name) if name == "hover_colour")
            || colour_receiver(&field.base))
}

#[derive(Default)]
struct Calls {
    upload: usize,
    strategic: usize,
    propagated: usize,
}

impl<'ast> Visit<'ast> for Calls {
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if colour_receiver(&call.receiver) {
            self.upload += usize::from(call.method == "upload");
            self.strategic += usize::from(call.method == "property_colours");
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_try(&mut self, expression: &'ast syn::ExprTry) {
        if let syn::Expr::MethodCall(call) = &*expression.expr
            && colour_receiver(&call.receiver)
        {
            self.propagated += 1;
        }
        visit::visit_expr_try(self, expression);
    }
}

#[test]
fn live_inspection_submits_both_hover_projections_without_propagating_lock_errors() {
    let source = include_str!("../src/bin/frontend/intro/draw/inspection.rs");
    let mut calls = Calls::default();
    calls.visit_file(&syn::parse_file(source).unwrap());
    assert_eq!(
        (calls.upload, calls.strategic),
        (1, 1),
        "both render paths must consume hover colour"
    );
    assert_eq!(
        calls.propagated, 0,
        "optional colour failures must not stop drawing"
    );
}
