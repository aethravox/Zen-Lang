use crate::core::{Diagnostic, Lang, Span};

use super::builtins::call_fn;
use super::exec::exec_block;
use super::{ControlFlow, FastBuildHasher, FastMap, Val, VmState};

pub(super) fn invoke_callable(
    callee_val: Val,
    args: Vec<Val>,
    span: Span,
    lang: Lang,
    state: &mut VmState,
) -> Result<Val, Diagnostic> {
    match callee_val {
        Val::Closure {
            params,
            captures,
            body,
        } => {
            let mut local_env: FastMap<String, Val> = FastMap::with_capacity_and_hasher(
                captures.len() + params.len() + 4,
                FastBuildHasher,
            );
            for (cname, cval) in captures {
                local_env.insert(cname, cval);
            }
            for (idx, param) in params.iter().enumerate() {
                let val = args.get(idx).cloned().unwrap_or(Val::Int(0));
                local_env.insert(param.name.clone(), val);
            }
            match exec_block(&body, &mut local_env, state)? {
                ControlFlow::Return(v) => Ok(v),
                ControlFlow::Break | ControlFlow::Continue | ControlFlow::None => {
                    if let Some(code) = state.early_exit {
                        Ok(Val::Int(code))
                    } else {
                        Ok(Val::Int(0))
                    }
                }
            }
        }
        Val::FnRef(fname) => call_fn(&fname, args, span, lang, state),
        other => {
            let msg = match lang {
                Lang::Spanish => format!(
                    "El valor '{}' no es invocable como función",
                    other.display_str()
                ),
                Lang::English => format!(
                    "Value '{}' is not callable as a function",
                    other.display_str()
                ),
            };
            Err(Diagnostic::new(span, lang, msg))
        }
    }
}
