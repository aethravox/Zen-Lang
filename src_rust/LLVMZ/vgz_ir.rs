use crate::vgz::FONT_5X7_GLYPHS;

use super::rt_lists_ir::emit_common_lists_ir;
use super::rt_maps_ir::emit_common_maps_ir;
use super::rt_strings_ir::emit_common_strings_ir;

pub(super) fn emit_common_vgz_helpers_ir() -> String {
    let mut font_escaped = String::with_capacity(FONT_5X7_GLYPHS.len() * 7 * 4);
    for glyph in &FONT_5X7_GLYPHS {
        for &b in glyph {
            font_escaped.push_str(&format!("\\{:02X}", b));
        }
    }
    let prefix = format!(
        "@vgz_font_5x7 = private unnamed_addr constant [770 x i8] c\"{}\", align 1\n\n",
        font_escaped
    );
    let vgz = r#"define i64 @vgz_abrir_ventana(i64 %w, i64 %h, ptr %title) {
entry:
  %old = load ptr, ptr @vgz_fb_ptr
  call void @zen_rt_free(ptr %old)
  %cw = call i64 @zen_clamp(i64 %w, i64 1, i64 1024)
  %ch = call i64 @zen_clamp(i64 %h, i64 1, i64 1024)
  %px_count = mul i64 %cw, %ch
  %byte_count = mul i64 %px_count, 3
  %fb = call ptr @zen_rt_alloc(i64 %byte_count)
  store ptr %fb, ptr @vgz_fb_ptr
  store i64 %cw, ptr @vgz_fb_w, align 8
  store i64 %ch, ptr @vgz_fb_h, align 8
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %clear_init
clear_init:
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %clear_loop
clear_loop:
  %i = load i64, ptr %idx, align 8
  %cond = icmp slt i64 %i, %px_count
  br i1 %cond, label %clear_px, label %done
clear_px:
  %off = mul i64 %i, 3
  %p0 = getelementptr inbounds i8, ptr %fb, i64 %off
  %off1 = add i64 %off, 1
  %p1 = getelementptr inbounds i8, ptr %fb, i64 %off1
  %off2 = add i64 %off, 2
  %p2 = getelementptr inbounds i8, ptr %fb, i64 %off2
  store i8 11, ptr %p0, align 1
  store i8 15, ptr %p1, align 1
  store i8 23, ptr %p2, align 1
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %clear_loop
done:
  ret i64 %px_count
}

define i64 @vgz_dibujar_rect(i64 %x, i64 %y, i64 %rw, i64 %rh, i64 %r, i64 %g, i64 %b) {
entry:
  %fb = load ptr, ptr @vgz_fb_ptr
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %bounds
bounds:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %x0 = call i64 @zen_clamp(i64 %x, i64 0, i64 %fw)
  %y0 = call i64 @zen_clamp(i64 %y, i64 0, i64 %fh)
  %x_end_raw = add i64 %x, %rw
  %y_end_raw = add i64 %y, %rh
  %x1 = call i64 @zen_clamp(i64 %x_end_raw, i64 0, i64 %fw)
  %y1 = call i64 @zen_clamp(i64 %y_end_raw, i64 0, i64 %fh)
  %cr = call i64 @zen_clamp(i64 %r, i64 0, i64 255)
  %cg = call i64 @zen_clamp(i64 %g, i64 0, i64 255)
  %cb = call i64 @zen_clamp(i64 %b, i64 0, i64 255)
  %br8 = trunc i64 %cr to i8
  %bg8 = trunc i64 %cg to i8
  %bb8 = trunc i64 %cb to i8

  %py = alloca i64, align 8
  %px = alloca i64, align 8
  store i64 %y0, ptr %py, align 8
  br label %y_loop
y_loop:
  %cy = load i64, ptr %py, align 8
  %y_ok = icmp slt i64 %cy, %y1
  br i1 %y_ok, label %x_init, label %done
x_init:
  store i64 %x0, ptr %px, align 8
  br label %x_loop
x_loop:
  %cx = load i64, ptr %px, align 8
  %x_ok = icmp slt i64 %cx, %x1
  br i1 %x_ok, label %draw_px, label %y_next
draw_px:
  %row_off = mul i64 %cy, %fw
  %px_idx = add i64 %row_off, %cx
  %byte_off = mul i64 %px_idx, 3
  %p0 = getelementptr inbounds i8, ptr %fb, i64 %byte_off
  %o1 = add i64 %byte_off, 1
  %p1 = getelementptr inbounds i8, ptr %fb, i64 %o1
  %o2 = add i64 %byte_off, 2
  %p2 = getelementptr inbounds i8, ptr %fb, i64 %o2
  store i8 %br8, ptr %p0, align 1
  store i8 %bg8, ptr %p1, align 1
  store i8 %bb8, ptr %p2, align 1
  %nx = add i64 %cx, 1
  store i64 %nx, ptr %px, align 8
  br label %x_loop
y_next:
  %ny = add i64 %cy, 1
  store i64 %ny, ptr %py, align 8
  br label %y_loop
done:
  ret i64 1
}

define i64 @vgz_limpiar_ventana(i64 %r, i64 %g, i64 %b) {
entry:
  %fb = load ptr, ptr @vgz_fb_ptr
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %init
init:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %total = mul i64 %fw, %fh
  %cr = call i64 @zen_clamp(i64 %r, i64 0, i64 255)
  %cg = call i64 @zen_clamp(i64 %g, i64 0, i64 255)
  %cb = call i64 @zen_clamp(i64 %b, i64 0, i64 255)
  %r8 = trunc i64 %cr to i8
  %g8 = trunc i64 %cg to i8
  %b8 = trunc i64 %cb to i8
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop
loop:
  %i = load i64, ptr %idx, align 8
  %ok = icmp slt i64 %i, %total
  br i1 %ok, label %step, label %done
step:
  %off = mul i64 %i, 3
  %p0 = getelementptr inbounds i8, ptr %fb, i64 %off
  %o1 = add i64 %off, 1
  %p1 = getelementptr inbounds i8, ptr %fb, i64 %o1
  %o2 = add i64 %off, 2
  %p2 = getelementptr inbounds i8, ptr %fb, i64 %o2
  store i8 %r8, ptr %p0, align 1
  store i8 %g8, ptr %p1, align 1
  store i8 %b8, ptr %p2, align 1
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %loop
done:
  ret i64 1
}

define i64 @vgz_dibujar_texto(i64 %x, i64 %y, ptr %text, i64 %scale, i64 %r, i64 %g, i64 %b) {
entry:
  %is_null = icmp eq ptr %text, null
  br i1 %is_null, label %done, label %init
init:
  %sc = call i64 @zen_clamp(i64 %scale, i64 1, i64 16)
  %cx = alloca i64, align 8
  %cy = alloca i64, align 8
  %idx = alloca i64, align 8
  %row = alloca i64, align 8
  %col = alloca i64, align 8
  store i64 %x, ptr %cx, align 8
  store i64 %y, ptr %cy, align 8
  store i64 0, ptr %idx, align 8
  br label %char_loop
char_loop:
  %ci = load i64, ptr %idx, align 8
  %cp = getelementptr inbounds i8, ptr %text, i64 %ci
  %ch_raw = load i8, ptr %cp, align 1
  %ch = zext i8 %ch_raw to i64
  %is_end = icmp eq i64 %ch, 0
  br i1 %is_end, label %done, label %check_nl
check_nl:
  %is_nl = icmp eq i64 %ch, 10
  br i1 %is_nl, label %do_nl, label %check_cr
do_nl:
  store i64 %x, ptr %cx, align 8
  %cur_y0 = load i64, ptr %cy, align 8
  %line_h = mul i64 9, %sc
  %ny = add i64 %cur_y0, %line_h
  store i64 %ny, ptr %cy, align 8
  %ci_nl = add i64 %ci, 1
  store i64 %ci_nl, ptr %idx, align 8
  br label %char_loop
check_cr:
  %is_cr = icmp eq i64 %ch, 13
  br i1 %is_cr, label %do_cr, label %check_c3
do_cr:
  %ci_cr = add i64 %ci, 1
  store i64 %ci_cr, ptr %idx, align 8
  br label %char_loop
check_c3:
  %is_c3 = icmp eq i64 %ch, 195
  br i1 %is_c3, label %handle_c3, label %check_c2
handle_c3:
  %ci_c3_next = add i64 %ci, 1
  %cp2 = getelementptr inbounds i8, ptr %text, i64 %ci_c3_next
  %b2_raw = load i8, ptr %cp2, align 1
  %b2 = zext i8 %b2_raw to i64
  %b2_0 = icmp eq i64 %b2, 0
  br i1 %b2_0, label %done, label %map_c3
map_c3:
  %ci_c3_end = add i64 %ci, 2
  store i64 %ci_c3_end, ptr %idx, align 8
  %m95 = icmp eq i64 %b2, 161
  %m96 = icmp eq i64 %b2, 169
  %m97 = icmp eq i64 %b2, 173
  %m98 = icmp eq i64 %b2, 179
  %m99 = icmp eq i64 %b2, 186
  %m100 = icmp eq i64 %b2, 177
  %m101 = icmp eq i64 %b2, 188
  %m102 = icmp eq i64 %b2, 129
  %m103 = icmp eq i64 %b2, 137
  %m104 = icmp eq i64 %b2, 141
  %m105 = icmp eq i64 %b2, 147
  %m106 = icmp eq i64 %b2, 154
  %m107 = icmp eq i64 %b2, 145
  %g0 = select i1 %m95, i64 95, i64 31
  %g1 = select i1 %m96, i64 96, i64 %g0
  %g2 = select i1 %m97, i64 97, i64 %g1
  %g3 = select i1 %m98, i64 98, i64 %g2
  %g4 = select i1 %m99, i64 99, i64 %g3
  %g5 = select i1 %m100, i64 100, i64 %g4
  %g6 = select i1 %m101, i64 101, i64 %g5
  %g7 = select i1 %m102, i64 102, i64 %g6
  %g8 = select i1 %m103, i64 103, i64 %g7
  %g9 = select i1 %m104, i64 104, i64 %g8
  %g10 = select i1 %m105, i64 105, i64 %g9
  %g11 = select i1 %m106, i64 106, i64 %g10
  %gc3 = select i1 %m107, i64 107, i64 %g11
  br label %draw_glyph
check_c2:
  %is_c2 = icmp eq i64 %ch, 194
  br i1 %is_c2, label %handle_c2, label %check_ascii
handle_c2:
  %ci_c2_next = add i64 %ci, 1
  %cp2b = getelementptr inbounds i8, ptr %text, i64 %ci_c2_next
  %b2b_raw = load i8, ptr %cp2b, align 1
  %b2b = zext i8 %b2b_raw to i64
  %b2b_0 = icmp eq i64 %b2b, 0
  br i1 %b2b_0, label %done, label %map_c2
map_c2:
  %ci_c2_end = add i64 %ci, 2
  store i64 %ci_c2_end, ptr %idx, align 8
  %m108 = icmp eq i64 %b2b, 161
  %m109 = icmp eq i64 %b2b, 191
  %gc2a = select i1 %m108, i64 108, i64 0
  %gc2 = select i1 %m109, i64 109, i64 %gc2a
  br label %draw_glyph
check_ascii:
  %ci_1 = add i64 %ci, 1
  store i64 %ci_1, ptr %idx, align 8
  %ge32 = icmp sge i64 %ch, 32
  %le126 = icmp sle i64 %ch, 126
  %is_asc = and i1 %ge32, %le126
  br i1 %is_asc, label %map_asc, label %char_loop
map_asc:
  %gasc = sub i64 %ch, 32
  br label %draw_glyph
draw_glyph:
  %gidx = phi i64 [ %gc3, %map_c3 ], [ %gc2, %map_c2 ], [ %gasc, %map_asc ]
  %base_x = load i64, ptr %cx, align 8
  %base_y = load i64, ptr %cy, align 8
  store i64 0, ptr %row, align 8
  br label %row_loop
row_loop:
  %ry = load i64, ptr %row, align 8
  %ry_ok = icmp slt i64 %ry, 7
  br i1 %ry_ok, label %row_body, label %advance_x
row_body:
  %g_base = mul i64 %gidx, 7
  %g_off = add i64 %g_base, %ry
  %gp = getelementptr inbounds [770 x i8], ptr @vgz_font_5x7, i64 0, i64 %g_off
  %bits_raw = load i8, ptr %gp, align 1
  %bits = zext i8 %bits_raw to i64
  store i64 0, ptr %col, align 8
  br label %col_loop
col_loop:
  %rx = load i64, ptr %col, align 8
  %rx_ok = icmp slt i64 %rx, 5
  br i1 %rx_ok, label %col_body, label %row_next
col_body:
  %shift = sub i64 4, %rx
  %shifted = lshr i64 %bits, %shift
  %bit = and i64 %shifted, 1
  %lit = icmp ne i64 %bit, 0
  br i1 %lit, label %plot_px, label %col_next
plot_px:
  %dx = mul i64 %rx, %sc
  %dy = mul i64 %ry, %sc
  %px_x = add i64 %base_x, %dx
  %px_y = add i64 %base_y, %dy
  %ign = call i64 @vgz_dibujar_rect(i64 %px_x, i64 %px_y, i64 %sc, i64 %sc, i64 %r, i64 %g, i64 %b)
  br label %col_next
col_next:
  %nrx = add i64 %rx, 1
  store i64 %nrx, ptr %col, align 8
  br label %col_loop
row_next:
  %nry = add i64 %ry, 1
  store i64 %nry, ptr %row, align 8
  br label %row_loop
advance_x:
  %adv = mul i64 6, %sc
  %next_cx = add i64 %base_x, %adv
  store i64 %next_cx, ptr %cx, align 8
  br label %char_loop
done:
  ret i64 1
}
"#;
    format!(
        "{}{}{}{}{}{}",
        prefix,
        emit_common_strings_ir(),
        emit_common_lists_ir(),
        emit_common_maps_ir(),
        emit_common_floats_ir(),
        vgz
    )
}

fn emit_common_floats_ir() -> &'static str {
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
"#
}
