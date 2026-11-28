use syn::visit::{self, Visit};
use syn::{BinOp, Block, Expr, ExprIf};

pub(super) struct ControlFlow {
    pub(super) complexity: usize,
    pub(super) max_depth: usize,
    depth: usize,
    count_try_operator: bool,
}

impl ControlFlow {
    pub(super) fn measure(block: &Block, count_try_operator: bool) -> Self {
        let mut flow = Self {
            complexity: 1,
            max_depth: 0,
            depth: 0,
            count_try_operator,
        };
        flow.visit_block(block);
        flow
    }

    fn enter(&mut self) {
        self.depth += 1;
        self.max_depth = self.max_depth.max(self.depth);
    }

    fn visit_if_chain(&mut self, mut branch: &ExprIf) {
        self.enter();
        loop {
            self.complexity += 1;
            self.visit_expr(&branch.cond);
            self.visit_block(&branch.then_branch);
            match branch.else_branch.as_ref().map(|(_, expr)| expr.as_ref()) {
                // An else-if is another decision, but belongs to the same nesting level.
                Some(Expr::If(next)) => branch = next,
                Some(other) => {
                    self.visit_expr(other);
                    break;
                }
                None => break,
            }
        }
        self.depth -= 1;
    }
}

impl<'ast> Visit<'ast> for ControlFlow {
    fn visit_expr(&mut self, expr: &'ast Expr) {
        let nested = match expr {
            Expr::If(branch) => return self.visit_if_chain(branch),
            Expr::Closure(_) => return,
            Expr::While(_) | Expr::ForLoop(_) => {
                self.complexity += 1;
                true
            }
            Expr::Match(m) => {
                self.complexity += m.arms.len().saturating_sub(1)
                    + m.arms.iter().filter(|arm| arm.guard.is_some()).count();
                true
            }
            Expr::Loop(_) => true,
            Expr::Binary(binary) if matches!(binary.op, BinOp::And(_) | BinOp::Or(_)) => {
                self.complexity += 1;
                false
            }
            Expr::Try(_) if self.count_try_operator => {
                self.complexity += 1;
                false
            }
            _ => false,
        };
        if nested {
            self.enter();
        }
        visit::visit_expr(self, expr);
        self.depth -= usize::from(nested);
    }

    fn visit_item_fn(&mut self, _: &'ast syn::ItemFn) {}
    fn visit_impl_item_fn(&mut self, _: &'ast syn::ImplItemFn) {}
    fn visit_trait_item_fn(&mut self, _: &'ast syn::TraitItemFn) {}
}
