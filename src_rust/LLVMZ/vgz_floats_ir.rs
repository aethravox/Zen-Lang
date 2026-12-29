pub(super) fn emit_common_floats_ir() -> &'static str {
    r#"
define ptr @zen_rt_f64_to_str(double %x) {
entry:
  %out = call ptr @zen_rt_alloc(i64 64)
  %is_nan = fcmp uno double %x, %x
  br i1 %is_nan, label %emit_nan, label %check_sign

emit_nan:
  %n0 = getelementptr inbounds i8, ptr %out, i64 0
  %n1 = getelementptr inbounds i8, ptr %out, i64 1
  %n2 = getelementptr inbounds i8, ptr %out, i64 2
  %n3 = getelementptr inbounds i8, ptr %out, i64 3
  store i8 110, ptr %n0, align 1
  store i8 97, ptr %n1, align 1
  store i8 110, ptr %n2, align 1
  store i8 0, ptr %n3, align 1
  ret ptr %out

check_sign:
  %pos = alloca i64, align 8
  store i64 0, ptr %pos, align 8
  %is_neg = fcmp olt double %x, 0.0
  %neg_x = fneg double %x
  %abs_x = select i1 %is_neg, double %neg_x, double %x
  br i1 %is_neg, label %write_minus, label %check_inf

write_minus:
  %mp = getelementptr inbounds i8, ptr %out, i64 0
  store i8 45, ptr %mp, align 1
  store i64 1, ptr %pos, align 8
  br label %check_inf

check_inf:
  %is_inf = fcmp oeq double %abs_x, 0x7FF0000000000000
  %is_huge = fcmp oge double %abs_x, 0x43D0000000000000
  %bad_mag = or i1 %is_inf, %is_huge
  br i1 %bad_mag, label %emit_inf, label %split_parts

emit_inf:
  %ip0 = load i64, ptr %pos, align 8
  %ip1 = add i64 %ip0, 1
  %ip2 = add i64 %ip0, 2
  %ip3 = add i64 %ip0, 3
  %q0 = getelementptr inbounds i8, ptr %out, i64 %ip0
  %q1 = getelementptr inbounds i8, ptr %out, i64 %ip1
  %q2 = getelementptr inbounds i8, ptr %out, i64 %ip2
  %q3 = getelementptr inbounds i8, ptr %out, i64 %ip3
  store i8 105, ptr %q0, align 1
  store i8 110, ptr %q1, align 1
  store i8 102, ptr %q2, align 1
  store i8 0, ptr %q3, align 1
  ret ptr %out

split_parts:
  %int_raw = fptoui double %abs_x to i64
  %int_d = uitofp i64 %int_raw to double
  %frac_d = fsub double %abs_x, %int_d
  %scaled = fmul double %frac_d, 1000000.0
  %rounded = fadd double %scaled, 0.5
  %frac_raw = fptoui double %rounded to i64
  %carry = icmp uge i64 %frac_raw, 1000000
  %int_inc = add i64 %int_raw, 1
  %int_val = select i1 %carry, i64 %int_inc, i64 %int_raw
  %frac_val = select i1 %carry, i64 0, i64 %frac_raw
  %int_is_z = icmp eq i64 %int_val, 0
  %frac_is_z = icmp eq i64 %frac_val, 0
  %both_z = and i1 %int_is_z, %frac_is_z
  %pos_cur = load i64, ptr %pos, align 8
  %pos_adj = select i1 %both_z, i64 0, i64 %pos_cur
  store i64 %pos_adj, ptr %pos, align 8

  %ibuf = alloca [32 x i8], align 1
  %ic = alloca i64, align 8
  %ilen = alloca i64, align 8
  store i64 %int_val, ptr %ic, align 8
  store i64 32, ptr %ilen, align 8
  br i1 %int_is_z, label %int_emit_zero, label %int_loop

int_emit_zero:
  %izp = getelementptr inbounds i8, ptr %ibuf, i64 31
  store i8 48, ptr %izp, align 1
  store i64 31, ptr %ilen, align 8
  br label %copy_int

int_loop:
  %iv = load i64, ptr %ic, align 8
  %iv_z = icmp eq i64 %iv, 0
  br i1 %iv_z, label %copy_int, label %int_digit

int_digit:
  %rem = urem i64 %iv, 10
  %div = udiv i64 %iv, 10
  store i64 %div, ptr %ic, align 8
  %asc = add i64 %rem, 48
  %ch = trunc i64 %asc to i8
  %il0 = load i64, ptr %ilen, align 8
  %il1 = sub i64 %il0, 1
  store i64 %il1, ptr %ilen, align 8
  %islot = getelementptr inbounds i8, ptr %ibuf, i64 %il1
  store i8 %ch, ptr %islot, align 1
  br label %int_loop

copy_int:
  %ci = alloca i64, align 8
  %start_i = load i64, ptr %ilen, align 8
  store i64 %start_i, ptr %ci, align 8
  br label %copy_int_loop

copy_int_loop:
  %idx = load i64, ptr %ci, align 8
  %done_i = icmp uge i64 %idx, 32
  br i1 %done_i, label %check_frac, label %copy_int_step

copy_int_step:
  %src_p = getelementptr inbounds i8, ptr %ibuf, i64 %idx
  %src_b = load i8, ptr %src_p, align 1
  %op = load i64, ptr %pos, align 8
  %dst_p = getelementptr inbounds i8, ptr %out, i64 %op
  store i8 %src_b, ptr %dst_p, align 1
  %op1 = add i64 %op, 1
  store i64 %op1, ptr %pos, align 8
  %idx1 = add i64 %idx, 1
  store i64 %idx1, ptr %ci, align 8
  br label %copy_int_loop

check_frac:
  %f_zero = icmp eq i64 %frac_val, 0
  br i1 %f_zero, label %finish, label %emit_frac

emit_frac:
  %fbuf = alloca [6 x i8], align 1
  %fc = alloca i64, align 8
  %fi = alloca i64, align 8
  store i64 %frac_val, ptr %fc, align 8
  store i64 6, ptr %fi, align 8
  br label %frac_loop

frac_loop:
  %fidx = load i64, ptr %fi, align 8
  %f_done = icmp eq i64 %fidx, 0
  br i1 %f_done, label %trim_frac_init, label %frac_digit

frac_digit:
  %fidx1 = sub i64 %fidx, 1
  store i64 %fidx1, ptr %fi, align 8
  %fv = load i64, ptr %fc, align 8
  %frem = urem i64 %fv, 10
  %fdiv = udiv i64 %fv, 10
  store i64 %fdiv, ptr %fc, align 8
  %fasc = add i64 %frem, 48
  %fch = trunc i64 %fasc to i8
  %fslot = getelementptr inbounds i8, ptr %fbuf, i64 %fidx1
  store i8 %fch, ptr %fslot, align 1
  br label %frac_loop

trim_frac_init:
  %flen = alloca i64, align 8
  store i64 6, ptr %flen, align 8
  br label %trim_frac_loop

trim_frac_loop:
  %fl = load i64, ptr %flen, align 8
  %fl_z = icmp eq i64 %fl, 0
  br i1 %fl_z, label %finish, label %trim_frac_check

trim_frac_check:
  %fl_m1 = sub i64 %fl, 1
  %fl_p = getelementptr inbounds i8, ptr %fbuf, i64 %fl_m1
  %fl_b = load i8, ptr %fl_p, align 1
  %is_zch = icmp eq i8 %fl_b, 48
  br i1 %is_zch, label %trim_frac_dec, label %write_dot

trim_frac_dec:
  store i64 %fl_m1, ptr %flen, align 8
  br label %trim_frac_loop

write_dot:
  %dp = load i64, ptr %pos, align 8
  %dot_p = getelementptr inbounds i8, ptr %out, i64 %dp
  store i8 46, ptr %dot_p, align 1
  %dp1 = add i64 %dp, 1
  store i64 %dp1, ptr %pos, align 8
  %cf = alloca i64, align 8
  store i64 0, ptr %cf, align 8
  br label %copy_frac_loop

copy_frac_loop:
  %cfi = load i64, ptr %cf, align 8
  %fl_end = load i64, ptr %flen, align 8
  %cf_done = icmp uge i64 %cfi, %fl_end
  br i1 %cf_done, label %finish, label %copy_frac_step

copy_frac_step:
  %fsrc = getelementptr inbounds i8, ptr %fbuf, i64 %cfi
  %fb = load i8, ptr %fsrc, align 1
  %fop = load i64, ptr %pos, align 8
  %fdst = getelementptr inbounds i8, ptr %out, i64 %fop
  store i8 %fb, ptr %fdst, align 1
  %fop1 = add i64 %fop, 1
  store i64 %fop1, ptr %pos, align 8
  %cfi1 = add i64 %cfi, 1
  store i64 %cfi1, ptr %cf, align 8
  br label %copy_frac_loop

finish:
  %end_p = load i64, ptr %pos, align 8
  %nul_p = getelementptr inbounds i8, ptr %out, i64 %end_p
  store i8 0, ptr %nul_p, align 1
  ret ptr %out
}

define void @zen_rt_print_f64(double %x) {
entry:
  %s = call ptr @zen_rt_f64_to_str(double %x)
  call void @zen_rt_print_str(ptr %s)
  call void @zen_rt_free(ptr %s)
  ret void
}

define double @zen_rt_parse_f64(ptr %s) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %ret0, label %init

ret0:
  ret double 0.0

init:
  %idx = alloca i64, align 8
  %sign = alloca double, align 8
  %acc = alloca double, align 8
  %scale = alloca double, align 8
  %exp_sign = alloca i64, align 8
  %exp_val = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  store double 1.0, ptr %sign, align 8
  store double 0.0, ptr %acc, align 8
  store double 0.1, ptr %scale, align 8
  store i64 1, ptr %exp_sign, align 8
  store i64 0, ptr %exp_val, align 8
  br label %skip_ws

skip_ws:
  %wi = load i64, ptr %idx, align 8
  %wp = getelementptr inbounds i8, ptr %s, i64 %wi
  %wb = load i8, ptr %wp, align 1
  %w_sp = icmp eq i8 %wb, 32
  %w_tab = icmp eq i8 %wb, 9
  %w_nl = icmp eq i8 %wb, 10
  %w_cr = icmp eq i8 %wb, 13
  %w1 = or i1 %w_sp, %w_tab
  %w2 = or i1 %w_nl, %w_cr
  %is_ws = or i1 %w1, %w2
  br i1 %is_ws, label %ws_next, label %check_sign

ws_next:
  %wn = add i64 %wi, 1
  store i64 %wn, ptr %idx, align 8
  br label %skip_ws

check_sign:
  %si = load i64, ptr %idx, align 8
  %sp = getelementptr inbounds i8, ptr %s, i64 %si
  %sb = load i8, ptr %sp, align 1
  %is_minus = icmp eq i8 %sb, 45
  br i1 %is_minus, label %set_neg, label %check_plus

set_neg:
  store double -1.0, ptr %sign, align 8
  %sn = add i64 %si, 1
  store i64 %sn, ptr %idx, align 8
  br label %int_loop

check_plus:
  %is_plus = icmp eq i8 %sb, 43
  br i1 %is_plus, label %skip_plus, label %int_loop

skip_plus:
  %spn = add i64 %si, 1
  store i64 %spn, ptr %idx, align 8
  br label %int_loop

int_loop:
  %ii = load i64, ptr %idx, align 8
  %ip = getelementptr inbounds i8, ptr %s, i64 %ii
  %ib = load i8, ptr %ip, align 1
  %ge0 = icmp uge i8 %ib, 48
  %le9 = icmp ule i8 %ib, 57
  %is_d = and i1 %ge0, %le9
  br i1 %is_d, label %int_step, label %check_dot

int_step:
  %d64 = zext i8 %ib to i64
  %dv = sub i64 %d64, 48
  %df = uitofp i64 %dv to double
  %a0 = load double, ptr %acc, align 8
  %a1 = fmul double %a0, 10.0
  %a2 = fadd double %a1, %df
  store double %a2, ptr %acc, align 8
  %inext = add i64 %ii, 1
  store i64 %inext, ptr %idx, align 8
  br label %int_loop

check_dot:
  %is_dot = icmp eq i8 %ib, 46
  br i1 %is_dot, label %start_frac, label %check_exp

start_frac:
  %fn0 = add i64 %ii, 1
  store i64 %fn0, ptr %idx, align 8
  br label %frac_loop

frac_loop:
  %fi = load i64, ptr %idx, align 8
  %fp = getelementptr inbounds i8, ptr %s, i64 %fi
  %fb = load i8, ptr %fp, align 1
  %fge0 = icmp uge i8 %fb, 48
  %fle9 = icmp ule i8 %fb, 57
  %fis_d = and i1 %fge0, %fle9
  br i1 %fis_d, label %frac_step, label %check_exp_from_frac

frac_step:
  %fd64 = zext i8 %fb to i64
  %fdv = sub i64 %fd64, 48
  %fdf = uitofp i64 %fdv to double
  %sc = load double, ptr %scale, align 8
  %fadd = fmul double %fdf, %sc
  %fa0 = load double, ptr %acc, align 8
  %fa1 = fadd double %fa0, %fadd
  store double %fa1, ptr %acc, align 8
  %sc_next = fmul double %sc, 0.1
  store double %sc_next, ptr %scale, align 8
  %fnext = add i64 %fi, 1
  store i64 %fnext, ptr %idx, align 8
  br label %frac_loop

check_exp_from_frac:
  br label %check_exp

check_exp:
  %ei = load i64, ptr %idx, align 8
  %ep = getelementptr inbounds i8, ptr %s, i64 %ei
  %eb = load i8, ptr %ep, align 1
  %is_e = icmp eq i8 %eb, 101
  %is_E = icmp eq i8 %eb, 69
  %has_exp = or i1 %is_e, %is_E
  br i1 %has_exp, label %exp_sign_chk, label %apply_sign

exp_sign_chk:
  %en0 = add i64 %ei, 1
  store i64 %en0, ptr %idx, align 8
  %esp = getelementptr inbounds i8, ptr %s, i64 %en0
  %esb = load i8, ptr %esp, align 1
  %es_neg = icmp eq i8 %esb, 45
  br i1 %es_neg, label %set_exp_neg, label %chk_exp_plus

set_exp_neg:
  store i64 -1, ptr %exp_sign, align 8
  %esn = add i64 %en0, 1
  store i64 %esn, ptr %idx, align 8
  br label %exp_loop

chk_exp_plus:
  %es_plus = icmp eq i8 %esb, 43
  br i1 %es_plus, label %skip_exp_plus, label %exp_loop

skip_exp_plus:
  %espn = add i64 %en0, 1
  store i64 %espn, ptr %idx, align 8
  br label %exp_loop

exp_loop:
  %xi = load i64, ptr %idx, align 8
  %xp = getelementptr inbounds i8, ptr %s, i64 %xi
  %xb = load i8, ptr %xp, align 1
  %xge0 = icmp uge i8 %xb, 48
  %xle9 = icmp ule i8 %xb, 57
  %xis_d = and i1 %xge0, %xle9
  br i1 %xis_d, label %exp_step, label %apply_exp

exp_step:
  %xd64 = zext i8 %xb to i64
  %xdv = sub i64 %xd64, 48
  %ev0 = load i64, ptr %exp_val, align 8
  %ev_small = icmp slt i64 %ev0, 320
  %ev_mul = mul i64 %ev0, 10
  %ev_add = add i64 %ev_mul, %xdv
  %ev_next = select i1 %ev_small, i64 %ev_add, i64 %ev0
  store i64 %ev_next, ptr %exp_val, align 8
  %xnext = add i64 %xi, 1
  store i64 %xnext, ptr %idx, align 8
  br label %exp_loop

apply_exp:
  %ev_rem = load i64, ptr %exp_val, align 8
  %ev_done = icmp sle i64 %ev_rem, 0
  br i1 %ev_done, label %apply_sign, label %exp_mul_step

exp_mul_step:
  %ea = load double, ptr %acc, align 8
  %esgn = load i64, ptr %exp_sign, align 8
  %emul_pos = icmp sgt i64 %esgn, 0
  %factor = select i1 %emul_pos, double 10.0, double 0.1
  %ea_next = fmul double %ea, %factor
  store double %ea_next, ptr %acc, align 8
  %ev_dec = sub i64 %ev_rem, 1
  store i64 %ev_dec, ptr %exp_val, align 8
  br label %apply_exp

apply_sign:
  %final_acc = load double, ptr %acc, align 8
  %final_sgn = load double, ptr %sign, align 8
  %res = fmul double %final_acc, %final_sgn
  ret double %res
}
"#
}
