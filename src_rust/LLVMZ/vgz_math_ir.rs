pub(super) fn emit_common_panic_ir() -> &'static str {
    r#"
@.zen_err_oob = private unnamed_addr constant [40 x i8] c"Error de runtime: indice fuera de rango\00", align 1
@.zen_err_idx = private unnamed_addr constant [8 x i8] c"indice:\00", align 1
@.zen_err_len = private unnamed_addr constant [10 x i8] c"longitud:\00", align 1
@.zen_err_empty_pop = private unnamed_addr constant [48 x i8] c"Error de runtime: sacar_elemento en lista vacia\00", align 1
@.zen_err_null = private unnamed_addr constant [31 x i8] c"Error de runtime: puntero nulo\00", align 1
@.zen_err_div0 = private unnamed_addr constant [36 x i8] c"Error de runtime: division por cero\00", align 1
@.zen_err_overflow = private unnamed_addr constant [46 x i8] c"Error de runtime: desbordamiento de coleccion\00", align 1
@.zen_err_oom = private unnamed_addr constant [30 x i8] c"Error de runtime: sin memoria\00", align 1

define void @zen_rt_panic_oob(i64 %idx, i64 %len) {
entry:
  call void @zen_rt_eprint_str(ptr @.zen_err_oob)
  call void @zen_rt_eprint_str(ptr @.zen_err_idx)
  call void @zen_rt_eprint_i64(i64 %idx)
  call void @zen_rt_eprint_str(ptr @.zen_err_len)
  call void @zen_rt_eprint_i64(i64 %len)
  %ign = call i64 @zen_rt_exit(i64 101)
  ret void
}

define void @zen_rt_panic_empty_pop() {
entry:
  call void @zen_rt_eprint_str(ptr @.zen_err_empty_pop)
  %ign = call i64 @zen_rt_exit(i64 101)
  ret void
}

define void @zen_rt_panic_null() {
entry:
  call void @zen_rt_eprint_str(ptr @.zen_err_null)
  %ign = call i64 @zen_rt_exit(i64 101)
  ret void
}

define void @zen_rt_panic_div_zero() {
entry:
  call void @zen_rt_eprint_str(ptr @.zen_err_div0)
  %ign = call i64 @zen_rt_exit(i64 101)
  ret void
}

define void @zen_rt_panic_overflow() {
entry:
  call void @zen_rt_eprint_str(ptr @.zen_err_overflow)
  %ign = call i64 @zen_rt_exit(i64 101)
  ret void
}

define void @zen_rt_panic_oom() {
entry:
  call void @zen_rt_eprint_str(ptr @.zen_err_oom)
  %ign = call i64 @zen_rt_exit(i64 101)
  ret void
}
"#
}

pub(super) fn emit_common_fmod_ir() -> &'static str {
    r#"
define double @zen_rt_fmod(double %x, double %y) {
entry:
  %xb = bitcast double %x to i64
  %yb = bitcast double %y to i64
  %sx = and i64 %xb, -9223372036854775808
  %axb = and i64 %xb, 9223372036854775807
  %ayb = and i64 %yb, 9223372036854775807
  %ax = bitcast i64 %axb to double
  %ay = bitcast i64 %ayb to double
  %nan_x = fcmp uno double %ax, %ax
  %nan_y = fcmp uno double %ay, %ay
  %y_zero = fcmp oeq double %ay, 0.0
  %x_inf = icmp eq i64 %axb, 9218868437227405312
  %bad1 = or i1 %nan_x, %nan_y
  %bad2 = or i1 %y_zero, %x_inf
  %is_bad = or i1 %bad1, %bad2
  br i1 %is_bad, label %ret_nan, label %chk_inf_y

ret_nan:
  %nan_res = bitcast i64 9221120237041090560 to double
  ret double %nan_res

chk_inf_y:
  %y_inf = icmp eq i64 %ayb, 9218868437227405312
  br i1 %y_inf, label %ret_x, label %chk_lt

ret_x:
  ret double %x

chk_lt:
  %is_lt = fcmp olt double %ax, %ay
  br i1 %is_lt, label %ret_x, label %chk_eq

chk_eq:
  %is_eq = fcmp oeq double %ax, %ay
  br i1 %is_eq, label %ret_zero, label %chk_fast

ret_zero:
  %z_res = bitcast i64 %sx to double
  ret double %z_res

chk_fast:
  %q = fdiv double %ax, %ay
  %is_fast = fcmp olt double %q, 4503599627370496.0
  br i1 %is_fast, label %fast_path, label %scale_init

fast_path:
  %qi = fptosi double %q to i64
  %qt = sitofp i64 %qi to double
  %prod = fmul double %qt, %ay
  %r0 = fsub double %ax, %prod
  %r_neg = fcmp olt double %r0, 0.0
  %r_fix1 = fadd double %r0, %ay
  %r1 = select i1 %r_neg, double %r_fix1, double %r0
  %r_big = fcmp oge double %r1, %ay
  %r_fix2 = fsub double %r1, %ay
  %r2 = select i1 %r_big, double %r_fix2, double %r1
  %r2b = bitcast double %r2 to i64
  %r2s = or i64 %r2b, %sx
  %r2_out = bitcast i64 %r2s to double
  ret double %r2_out

scale_init:
  %rem_slot = alloca double, align 8
  %step_slot = alloca double, align 8
  store double %ax, ptr %rem_slot, align 8
  store double %ay, ptr %step_slot, align 8
  %half_ax = fmul double %ax, 0.5
  br label %scale_up

scale_up:
  %st = load double, ptr %step_slot, align 8
  %can_dbl = fcmp ole double %st, %half_ax
  br i1 %can_dbl, label %scale_dbl, label %reduce_loop

scale_dbl:
  %st2 = fadd double %st, %st
  store double %st2, ptr %step_slot, align 8
  br label %scale_up

reduce_loop:
  %rem = load double, ptr %rem_slot, align 8
  %done_lt = fcmp olt double %rem, %ay
  br i1 %done_lt, label %apply_fmod_sign, label %reduce_step

reduce_step:
  %cur_st = load double, ptr %step_slot, align 8
  %ge_st = fcmp oge double %rem, %cur_st
  br i1 %ge_st, label %do_sub, label %halve_st

do_sub:
  %rem_next = fsub double %rem, %cur_st
  store double %rem_next, ptr %rem_slot, align 8
  br label %halve_st

halve_st:
  %st_half = fmul double %cur_st, 0.5
  store double %st_half, ptr %step_slot, align 8
  br label %reduce_loop

apply_fmod_sign:
  %rb = bitcast double %rem to i64
  %rs = or i64 %rb, %sx
  %r_out = bitcast i64 %rs to double
  ret double %r_out
}
"#
}
