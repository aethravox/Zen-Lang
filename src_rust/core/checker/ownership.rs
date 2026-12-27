use std::collections::{HashMap, HashSet};

use super::super::ast::{Expr, ZenType};
use super::super::diagnostics::{Diagnostic, Lang, Span};
use super::BorrowState;

/// Devuelve `true` si el tipo tiene semántica `Copy` (no transfiere propiedad al usarse).
/// Los tipos propietarios con recursos en heap (`texto`, `lista`, `mapa`, `estructura`, `puntero`, `&mut T`)
/// tienen semántica de movimiento (`Move`).
pub(super) fn is_copy_type(ty: &ZenType) -> bool {
    matches!(
        ty,
        ZenType::Int
            | ZenType::Float
            | ZenType::Bool
            | ZenType::Void
            | ZenType::Unknown
            | ZenType::Fn { .. }
            | ZenType::Ref { mutable: false, .. }
    )
}

/// Estado de propiedad (Ownership) y movimientos explícitos por ámbito.
#[derive(Debug, Clone, Default)]
pub(super) struct OwnershipState {
    /// Variables cuya propiedad fue transferida (`mover(x)` / `move(x)` o retorno por movimiento).
    pub(super) moved: HashMap<String, Span>,
    /// Variables declaradas en el ámbito actual (para detectar referencias colgantes al retornar).
    pub(super) locals: HashSet<String>,
}

impl OwnershipState {
    pub(super) fn declare_local(&mut self, name: &str) {
        self.locals.insert(name.to_string());
        self.moved.remove(name);
    }

    /// Reasignar un valor nuevo a una variable restaura su propiedad (como en Rust).
    pub(super) fn revive(&mut self, name: &str) {
        self.moved.remove(name);
    }

    pub(super) fn mark_moved(&mut self, name: &str, span: Span) {
        self.moved.insert(name.to_string(), span);
    }

    pub(super) fn check_usable(&self, name: &str, span: Span, lang: Lang) -> Result<(), Diagnostic> {
        if let Some(moved_at) = self.moved.get(name) {
            let msg = match lang {
                Lang::Spanish => format!(
                    "Uso después de movimiento (use-after-move) de '{}' (movida en línea {}). Usa '.clonar()' o presta '&{}'",
                    name, moved_at.line, name
                ),
                Lang::English => format!(
                    "Use after move of '{}' (moved at line {}). Use '.clone()' or borrow '&{}'",
                    name, moved_at.line, name
                ),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
        Ok(())
    }

    /// Valida y ejecuta una transferencia de propiedad explícita (`mover(x)` / `move(x)`).
    pub(super) fn transfer_move(
        &mut self,
        name: &str,
        ty: Option<&ZenType>,
        borrows: &BorrowState,
        span: Span,
        lang: Lang,
    ) -> Result<(), Diagnostic> {
        self.check_usable(name, span, lang)?;
        let (has_shared, has_mut, holder) = borrows.owner_borrow_status(name);
        if has_shared || has_mut {
            let hname = holder.unwrap_or_else(|| "?".to_string());
            let msg = match lang {
                Lang::Spanish => format!(
                    "No se puede mover '{}' mientras está prestada por '{}'",
                    name, hname
                ),
                Lang::English => format!(
                    "Cannot move '{}' while it is borrowed by '{}'",
                    name, hname
                ),
            };
            return Err(Diagnostic::new(span, lang, msg));
        }
        if ty.map(|t| !is_copy_type(t)).unwrap_or(true) {
            self.mark_moved(name, span);
        }
        Ok(())
    }

    /// Verifica que no se retorne un préstamo (`&x` o `&mut x`) hacia una variable local que morirá al salir.
    pub(super) fn check_no_dangling_return(
        &self,
        expr: &Expr,
        span: Span,
        lang: Lang,
    ) -> Result<(), Diagnostic> {
        if let Expr::Borrow { expr: inner, .. } = expr {
            if let Some(root) = BorrowState::root_var(inner) {
                if self.locals.contains(root) {
                    let msg = match lang {
                        Lang::Spanish => format!(
                            "No se puede retornar una referencia a la variable local '{}' (referencia colgante); retorna el valor por propiedad",
                            root
                        ),
                        Lang::English => format!(
                            "Cannot return reference to local variable '{}' (dangling reference); return the owned value instead",
                            root
                        ),
                    };
                    return Err(Diagnostic::new(span, lang, msg));
                }
            }
        }
        Ok(())
    }

    /// Fusiona el estado de movimiento después de `if`/`else`: si una variable se movió
    /// en cualquiera de las ramas, se considera posiblemente movida al salir.
    pub(super) fn merge_branches(&mut self, then_state: &OwnershipState, else_state: &OwnershipState) {
        for (name, sp) in &then_state.moved {
            self.moved.entry(name.clone()).or_insert(*sp);
        }
        for (name, sp) in &else_state.moved {
            self.moved.entry(name.clone()).or_insert(*sp);
        }
    }
}
