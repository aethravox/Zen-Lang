use super::emit_module::{coerce_val, sanitize_sym};
use super::ir_types::{ir_ty_name, ExternCAbi, IrCtx, IrValKind};

pub(super) fn emit_c_ffi_call(
    callee: &str,
    abi: &ExternCAbi,
    arg_regs: Vec<(String, IrValKind)>,
    out: &mut String,
    ctx: &mut IrCtx,
) -> (String, IrValKind) {
    let sym = sanitize_sym(callee);
    let mut formatted_args = Vec::with_capacity(arg_regs.len());
    for (idx, (r, k)) in arg_regs.into_iter().enumerate() {
        let c_ty = abi
            .params
            .get(idx)
            .map(|s| s.as_str())
            .unwrap_or_else(|| ir_ty_name(k));
        match c_ty {
            "i8" | "i16" | "i32" => {
                let i64_r = coerce_val(&r, k, IrValKind::I64, out, ctx);
                let trunc = ctx.next_tmp();
                out.push_str(&format!("  {} = trunc i64 {} to {}\n", trunc, i64_r, c_ty));
                formatted_args.push(format!("{} {}", c_ty, trunc));
            }
            "i64" => {
                let i64_r = coerce_val(&r, k, IrValKind::I64, out, ctx);
                formatted_args.push(format!("i64 {}", i64_r));
            }
            "float" => {
                let d_r = coerce_val(&r, k, IrValKind::F64, out, ctx);
                let f_r = ctx.next_tmp();
                out.push_str(&format!("  {} = fptrunc double {} to float\n", f_r, d_r));
                formatted_args.push(format!("float {}", f_r));
            }
            "double" => {
                let d_r = coerce_val(&r, k, IrValKind::F64, out, ctx);
                formatted_args.push(format!("double {}", d_r));
            }
            "ptr" => {
                let p_r = coerce_val(&r, k, IrValKind::Ptr, out, ctx);
                formatted_args.push(format!("ptr {}", p_r));
            }
            _ => {
                formatted_args.push(format!("{} {}", ir_ty_name(k), r));
            }
        }
    }
    match abi.ret.as_str() {
        "void" => {
            out.push_str(&format!(
                "  call void @{}({})\n",
                sym,
                formatted_args.join(", ")
            ));
            ("0".to_string(), IrValKind::I64)
        }
        "i8" | "i16" | "i32" => {
            let raw = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call {} @{}({})\n",
                raw,
                abi.ret,
                sym,
                formatted_args.join(", ")
            ));
            let ext_op = if abi.ret_unsigned { "zext" } else { "sext" };
            let ext = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = {} {} {} to i64\n",
                ext, ext_op, abi.ret, raw
            ));
            (ext, IrValKind::I64)
        }
        "float" => {
            let raw = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call float @{}({})\n",
                raw,
                sym,
                formatted_args.join(", ")
            ));
            let dv = ctx.next_tmp();
            out.push_str(&format!("  {} = fpext float {} to double\n", dv, raw));
            (dv, IrValKind::F64)
        }
        "double" => {
            let raw = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call double @{}({})\n",
                raw,
                sym,
                formatted_args.join(", ")
            ));
            (raw, IrValKind::F64)
        }
        "ptr" => {
            let raw = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call ptr @{}({})\n",
                raw,
                sym,
                formatted_args.join(", ")
            ));
            (raw, IrValKind::Ptr)
        }
        _ => {
            let raw = ctx.next_tmp();
            out.push_str(&format!(
                "  {} = call i64 @{}({})\n",
                raw,
                sym,
                formatted_args.join(", ")
            ));
            (raw, IrValKind::I64)
        }
    }
}
