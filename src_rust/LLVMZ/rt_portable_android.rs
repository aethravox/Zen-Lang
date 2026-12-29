use super::rt_portable_android_io::emit_android_io_ir;
use super::vgz_ir::emit_common_vgz_helpers_ir;

fn emit_android_present_ir(ptr_align: &str) -> String {
    format!(
        r#"%struct.ANativeWindow_Buffer = type {{ i32, i32, i32, i32, ptr, [6 x i32] }}
declare i32 @ANativeWindow_setBuffersGeometry(ptr, i32, i32, i32)
declare i32 @ANativeWindow_lock(ptr, ptr, ptr)
declare i32 @ANativeWindow_unlockAndPost(ptr)
@zen_android_win = internal global ptr null, align {pa}
@zen_console_buf = internal global [4096 x i8] zeroinitializer, align 1
@zen_console_len = internal global i64 0, align 8
@.zen_and_title = private unnamed_addr constant [12 x i8] c"Zen Android\00", align 1
@.zen_and_hdr = private unnamed_addr constant [17 x i8] c"ZEN LANG ANDROID\00", align 1
@.zen_and_ok = private unnamed_addr constant [29 x i8] c"Programa ejecutado sin error\00", align 1
@.zen_nl = private unnamed_addr constant [1 x i8] c"\0A", align 1

define internal void @zen_console_append_bytes(ptr %s, i64 %len) {{
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %done, label %init
init:
  %cur0 = load i64, ptr @zen_console_len, align 8
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %loop
loop:
  %ii = load i64, ptr %i, align 8
  %in_s = icmp slt i64 %ii, %len
  %cur = add i64 %cur0, %ii
  %in_buf = icmp slt i64 %cur, 4094
  %ok = and i1 %in_s, %in_buf
  br i1 %ok, label %copy, label %finish
copy:
  %sp = getelementptr inbounds i8, ptr %s, i64 %ii
  %b = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds [4096 x i8], ptr @zen_console_buf, i64 0, i64 %cur
  store i8 %b, ptr %dp, align 1
  %ni = add i64 %ii, 1
  store i64 %ni, ptr %i, align 8
  br label %loop
finish:
  %final_cur = load i64, ptr %i, align 8
  %new_len = add i64 %cur0, %final_cur
  store i64 %new_len, ptr @zen_console_len, align 8
  %zp = getelementptr inbounds [4096 x i8], ptr @zen_console_buf, i64 0, i64 %new_len
  store i8 0, ptr %zp, align 1
  br label %done
done:
  ret void
}}

define internal void @zen_android_present(ptr %win) {{
entry:
  %wbuf = alloca %struct.ANativeWindow_Buffer, align 8
  %sy = alloca i64, align 8
  %sx = alloca i64, align 8
  %wnull = icmp eq ptr %win, null
  br i1 %wnull, label %done, label %check_fb
check_fb:
  %fb0 = load ptr, ptr @vgz_fb_ptr, align {pa}
  %fb_null = icmp eq ptr %fb0, null
  br i1 %fb_null, label %build_console_fb, label %lock_win
build_console_fb:
  %ign_o = call i64 @vgz_abrir_ventana(i64 360, i64 640, ptr @.zen_and_title)
  %ign_r = call i64 @vgz_dibujar_rect(i64 0, i64 0, i64 360, i64 46, i64 16, i64 185, i64 129)
  %ign_h = call i64 @vgz_dibujar_texto(i64 14, i64 16, ptr @.zen_and_hdr, i64 2, i64 11, i64 15, i64 23)
  %clen = load i64, ptr @zen_console_len, align 8
  %has_txt = icmp sgt i64 %clen, 0
  br i1 %has_txt, label %draw_console_txt, label %draw_default_ok
draw_console_txt:
  %ign_t1 = call i64 @vgz_dibujar_texto(i64 14, i64 62, ptr @zen_console_buf, i64 2, i64 226, i64 232, i64 240)
  br label %lock_win
draw_default_ok:
  %ign_t2 = call i64 @vgz_dibujar_texto(i64 14, i64 64, ptr @.zen_and_ok, i64 2, i64 56, i64 189, i64 248)
  br label %lock_win
lock_win:
  %fb = load ptr, ptr @vgz_fb_ptr, align {pa}
  %fb_bad = icmp eq ptr %fb, null
  br i1 %fb_bad, label %done, label %do_geom
do_geom:
  %g_rc = call i32 @ANativeWindow_setBuffersGeometry(ptr %win, i32 0, i32 0, i32 1)
  %l_rc = call i32 @ANativeWindow_lock(ptr %win, ptr %wbuf, ptr null)
  %l_fail = icmp ne i32 %l_rc, 0
  br i1 %l_fail, label %done, label %read_buf
read_buf:
  %pw = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 0
  %ph = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 1
  %ps = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 2
  %pf = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 3
  %pb = getelementptr inbounds %struct.ANativeWindow_Buffer, ptr %wbuf, i32 0, i32 4
  %w32 = load i32, ptr %pw, align 4
  %h32 = load i32, ptr %ph, align 4
  %s32 = load i32, ptr %ps, align 4
  %fmt = load i32, ptr %pf, align 4
  %bits = load ptr, ptr %pb, align {pa}
  %w = sext i32 %w32 to i64
  %h = sext i32 %h32 to i64
  %stride = sext i32 %s32 to i64
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %ok_w = icmp sgt i64 %w, 0
  %ok_h = icmp sgt i64 %h, 0
  %ok_s = icmp sgt i64 %stride, 0
  %ok_b = icmp ne ptr %bits, null
  %ok_fw = icmp sgt i64 %fw, 0
  %ok_fh = icmp sgt i64 %fh, 0
  %ok1 = and i1 %ok_w, %ok_h
  %ok2 = and i1 %ok_s, %ok_b
  %ok3 = and i1 %ok_fw, %ok_fh
  %ok12 = and i1 %ok1, %ok2
  %ok_all = and i1 %ok12, %ok3
  br i1 %ok_all, label %calc_fit, label %unlock
calc_fit:
  %fw_h = mul i64 %fw, %h
  %fh_w = mul i64 %fh, %w
  %h_lim = icmp sle i64 %fw_h, %fh_w
  %dw_hl = sdiv i64 %fw_h, %fh
  %dh_wl = sdiv i64 %fh_w, %fw
  %dw_raw = select i1 %h_lim, i64 %dw_hl, i64 %w
  %dh_raw = select i1 %h_lim, i64 %h, i64 %dh_wl
  %dw_ok = icmp sgt i64 %dw_raw, 0
  %dh_ok = icmp sgt i64 %dh_raw, 0
  %dw = select i1 %dw_ok, i64 %dw_raw, i64 1
  %dh = select i1 %dh_ok, i64 %dh_raw, i64 1
  %w_rem = sub i64 %w, %dw
  %h_rem = sub i64 %h, %dh
  %dx0 = sdiv i64 %w_rem, 2
  %dy0 = sdiv i64 %h_rem, 2
  %dx1 = add i64 %dx0, %dw
  %dy1 = add i64 %dy0, %dh
  %is_565 = icmp eq i32 %fmt, 4
  store i64 0, ptr %sy, align 8
  br label %y_loop
y_loop:
  %cy = load i64, ptr %sy, align 8
  %y_ok = icmp slt i64 %cy, %h
  br i1 %y_ok, label %y_body, label %unlock
y_body:
  store i64 0, ptr %sx, align 8
  %y_ge = icmp sge i64 %cy, %dy0
  %y_lt = icmp slt i64 %cy, %dy1
  %y_in = and i1 %y_ge, %y_lt
  %cy_off = sub i64 %cy, %dy0
  %fy_num = mul i64 %cy_off, %fh
  %fy = sdiv i64 %fy_num, %dh
  %fy_row = mul i64 %fy, %fw
  %dst_row = mul i64 %cy, %stride
  br label %x_loop
x_loop:
  %cx = load i64, ptr %sx, align 8
  %x_ok = icmp slt i64 %cx, %w
  br i1 %x_ok, label %x_body, label %y_next
x_body:
  %x_ge = icmp sge i64 %cx, %dx0
  %x_lt = icmp slt i64 %cx, %dx1
  %x_in = and i1 %x_ge, %x_lt
  %in_box = and i1 %y_in, %x_in
  br i1 %in_box, label %sample_fb, label %bg_px
sample_fb:
  %cx_off = sub i64 %cx, %dx0
  %fx_num = mul i64 %cx_off, %fw
  %fx = sdiv i64 %fx_num, %dw
  %fidx = add i64 %fy_row, %fx
  %foff = mul i64 %fidx, 3
  %fp0 = getelementptr inbounds i8, ptr %fb, i64 %foff
  %fo1 = add i64 %foff, 1
  %fp1 = getelementptr inbounds i8, ptr %fb, i64 %fo1
  %fo2 = add i64 %foff, 2
  %fp2 = getelementptr inbounds i8, ptr %fb, i64 %fo2
  %r_b = load i8, ptr %fp0, align 1
  %g_b = load i8, ptr %fp1, align 1
  %b_b = load i8, ptr %fp2, align 1
  %r_s = zext i8 %r_b to i32
  %g_s = zext i8 %g_b to i32
  %b_s = zext i8 %b_b to i32
  br label %write_px
bg_px:
  br label %write_px
write_px:
  %pr = phi i32 [ %r_s, %sample_fb ], [ 11, %bg_px ]
  %pg = phi i32 [ %g_s, %sample_fb ], [ 15, %bg_px ]
  %pb_v = phi i32 [ %b_s, %sample_fb ], [ 23, %bg_px ]
  %pidx = add i64 %dst_row, %cx
  br i1 %is_565, label %store_565, label %store_8888
store_8888:
  %g_sh = shl i32 %pg, 8
  %b_sh = shl i32 %pb_v, 16
  %rg = or i32 %pr, %g_sh
  %rgb = or i32 %rg, %b_sh
  %rgba = or i32 %rgb, -16777216
  %dp32 = getelementptr inbounds i32, ptr %bits, i64 %pidx
  store i32 %rgba, ptr %dp32, align 4
  br label %x_next
store_565:
  %r5 = lshr i32 %pr, 3
  %g6 = lshr i32 %pg, 2
  %b5 = lshr i32 %pb_v, 3
  %r5s = shl i32 %r5, 11
  %g6s = shl i32 %g6, 5
  %rg565 = or i32 %r5s, %g6s
  %p565_32 = or i32 %rg565, %b5
  %p565 = trunc i32 %p565_32 to i16
  %dp16 = getelementptr inbounds i16, ptr %bits, i64 %pidx
  store i16 %p565, ptr %dp16, align 2
  br label %x_next
x_next:
  %ncx = add i64 %cx, 1
  store i64 %ncx, ptr %sx, align 8
  br label %x_loop
y_next:
  %ncy = add i64 %cy, 1
  store i64 %ncy, ptr %sy, align 8
  br label %y_loop
unlock:
  %u_rc = call i32 @ANativeWindow_unlockAndPost(ptr %win)
  br label %done
done:
  ret void
}}

define void @zen_android_on_window_created(ptr %activity, ptr %win) {{
  store ptr %win, ptr @zen_android_win, align {pa}
  call void @zen_android_present(ptr %win)
  ret void
}}

define void @zen_android_on_window_redraw(ptr %activity, ptr %win) {{
  store ptr %win, ptr @zen_android_win, align {pa}
  call void @zen_android_present(ptr %win)
  ret void
}}

define void @zen_android_on_window_destroyed(ptr %activity, ptr %win) {{
  store ptr null, ptr @zen_android_win, align {pa}
  ret void
}}

define ptr @vgz_obtener_buffer() {{
  %p = load ptr, ptr @vgz_fb_ptr, align {pa}
  ret ptr %p
}}

define i64 @vgz_renderizar_ventana() {{
  %w = load ptr, ptr @zen_android_win, align {pa}
  %has_w = icmp ne ptr %w, null
  br i1 %has_w, label %do_present, label %ret_px
do_present:
  call void @zen_android_present(ptr %w)
  br label %ret_px
ret_px:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %px = mul i64 %fw, %fh
  ret i64 %px
}}
"#,
        pa = ptr_align
    )
}

fn emit_android_print_ir(is_32bit: bool) -> String {
    let write_i64_call = if is_32bit {
        "  %ol_s = trunc i64 %ol to i32\n  %w_i = call i32 @write(i32 1, ptr %op, i32 %ol_s)"
    } else {
        "  %w_i = call i64 @write(i32 1, ptr %op, i64 %ol)"
    };
    let write_str_calls = if is_32bit {
        "  %len_s = trunc i64 %len to i32\n  %w1 = call i32 @write(i32 1, ptr %s, i32 %len_s)\n  %w2 = call i32 @write(i32 1, ptr @.zen_nl, i32 1)"
    } else {
        "  %w1 = call i64 @write(i32 1, ptr %s, i64 %len)\n  %w2 = call i64 @write(i32 1, ptr @.zen_nl, i64 1)"
    };
    let ewrite_str_calls = if is_32bit {
        "  %len_s = trunc i64 %len to i32\n  %w1 = call i32 @write(i32 2, ptr %s, i32 %len_s)\n  %w2 = call i32 @write(i32 2, ptr @.zen_nl, i32 1)"
    } else {
        "  %w1 = call i64 @write(i32 2, ptr %s, i64 %len)\n  %w2 = call i64 @write(i32 2, ptr @.zen_nl, i64 1)"
    };
    format!(
        r#"define void @zen_rt_print_i64(i64 %n) {{
entry:
  store i64 %n, ptr @zen_last_print, align 8
  %buf = alloca [32 x i8], align 1
  %pos = alloca i64, align 8
  %cur = alloca i64, align 8
  %neg = alloca i1, align 1
  %nlp = getelementptr inbounds i8, ptr %buf, i64 31
  store i8 10, ptr %nlp, align 1
  store i64 31, ptr %pos, align 8
  %is_zero = icmp eq i64 %n, 0
  br i1 %is_zero, label %emit_zero, label %check_neg
emit_zero:
  %zp = getelementptr inbounds i8, ptr %buf, i64 30
  store i8 48, ptr %zp, align 1
  store i64 30, ptr %pos, align 8
  br label %flush
check_neg:
  %is_neg = icmp slt i64 %n, 0
  store i1 %is_neg, ptr %neg, align 1
  %abs_n = sub i64 0, %n
  %start_val = select i1 %is_neg, i64 %abs_n, i64 %n
  store i64 %start_val, ptr %cur, align 8
  br label %digits_loop
digits_loop:
  %v = load i64, ptr %cur, align 8
  %v0 = icmp eq i64 %v, 0
  br i1 %v0, label %maybe_sign, label %emit_digit
emit_digit:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %asc = add i64 %rem, 48
  %ch = trunc i64 %asc to i8
  %pc = load i64, ptr %pos, align 8
  %pn = sub i64 %pc, 1
  store i64 %pn, ptr %pos, align 8
  %sl = getelementptr inbounds i8, ptr %buf, i64 %pn
  store i8 %ch, ptr %sl, align 1
  br label %digits_loop
maybe_sign:
  %wn = load i1, ptr %neg, align 1
  br i1 %wn, label %emit_minus, label %flush
emit_minus:
  %pm = load i64, ptr %pos, align 8
  %pmn = sub i64 %pm, 1
  store i64 %pmn, ptr %pos, align 8
  %ms = getelementptr inbounds i8, ptr %buf, i64 %pmn
  store i8 45, ptr %ms, align 1
  br label %flush
flush:
  %si = load i64, ptr %pos, align 8
  %op = getelementptr inbounds i8, ptr %buf, i64 %si
  %ol = sub i64 32, %si
  call void @zen_console_append_bytes(ptr %op, i64 %ol)
{write_i64_call}
  ret void
}}

define void @zen_rt_print_str(ptr %s) {{
  %len = call i64 @zen_rt_strlen(ptr %s)
  store i64 %len, ptr @zen_last_print, align 8
  call void @zen_console_append_bytes(ptr %s, i64 %len)
  call void @zen_console_append_bytes(ptr @.zen_nl, i64 1)
{write_str_calls}
  ret void
}}

define void @zen_rt_eprint_str(ptr %s) {{
  %len = call i64 @zen_rt_strlen(ptr %s)
  call void @zen_console_append_bytes(ptr %s, i64 %len)
  call void @zen_console_append_bytes(ptr @.zen_nl, i64 1)
{ewrite_str_calls}
  ret void
}}

define void @zen_rt_eprint_i64(i64 %n) {{
  %s = call ptr @zen_rt_int_to_str(i64 %n)
  call void @zen_rt_eprint_str(ptr %s)
  call void @zen_rt_free(ptr %s)
  ret void
}}
"#
    )
}

pub(super) fn emit_android_nostd_rt_ir(triple: &str, is_32bit: bool) -> String {
    let ptr_align = if is_32bit { "4" } else { "8" };
    let mut s = String::with_capacity(44000);
    s.push_str(&format!(
        "; Zen Lang Android Bionic Runtime (VGZ + ANativeWindow + libc)\ntarget triple = \"{}\"\n\n\
@zen_heap = internal global [2097152 x i8] zeroinitializer, align 16\n\
@zen_heap_off = internal global i64 0, align 8\n\
@zen_free_lists = internal global [13 x ptr] zeroinitializer, align {pa}\n\
@zen_alloc_lock = internal global i64 0, align 8\n\
@vgz_fb_ptr = internal global ptr null, align {pa}\n\
@vgz_fb_w = internal global i64 0, align 8\n\
@vgz_fb_h = internal global i64 0, align 8\n\
@zen_last_print = internal global i64 0, align 8\n\n",
        triple,
        pa = ptr_align
    ));

    s.push_str(
        &concat!(
            "define ptr @zen_rt_alloc(i64 %size) {\nentry:\n",
            "  %too_small = icmp slt i64 %size, 1\n  %s_safe = select i1 %too_small, i64 1, i64 %size\n",
            "  %is_large = icmp sgt i64 %s_safe, 65536\n  br i1 %is_large, label %bump_large, label %spin\nspin:\n",
            "  %lk = cmpxchg ptr @zen_alloc_lock, i64 0, i64 1 acquire monotonic\n  %lok = extractvalue { i64, i1 } %lk, 1\n  br i1 %lok, label %cls_loop, label %spin\ncls_loop:\n",
            "  %cls = phi i64 [ 0, %spin ], [ %cls_next, %cls_step ]\n  %blk = phi i64 [ 16, %spin ], [ %blk_next, %cls_step ]\n  %fits = icmp sge i64 %blk, %s_safe\n  br i1 %fits, label %fl_check, label %cls_step\ncls_step:\n  %cls_next = add i64 %cls, 1\n  %blk_next = shl i64 %blk, 1\n  br label %cls_loop\nfl_check:\n",
            "  %tag = sub i64 -1, %cls\n  %fl_slot = getelementptr inbounds [13 x ptr], ptr @zen_free_lists, i64 0, i64 %cls\n  %head = load ptr, ptr %fl_slot, align __PA__\n  %has_free = icmp ne ptr %head, null\n  br i1 %has_free, label %fl_pop, label %bump_slab\nfl_pop:\n",
            "  %next_ptr_addr = getelementptr inbounds i8, ptr %head, i64 8\n  %fl_next = load ptr, ptr %next_ptr_addr, align __PA__\n  store ptr %fl_next, ptr %fl_slot, align __PA__\n  store i64 %tag, ptr %head, align 8\n  store ptr null, ptr %next_ptr_addr, align __PA__\n  store atomic i64 0, ptr @zen_alloc_lock release, align 8\n  %fl_user = getelementptr inbounds i8, ptr %head, i64 16\n  ret ptr %fl_user\nbump_slab:\n",
            "  %cur = load i64, ptr @zen_heap_off, align 8\n  %need = add i64 %blk, 16\n  %next = add i64 %cur, %need\n  %oob = icmp sgt i64 %next, 2097152\n  br i1 %oob, label %fail_unlk, label %slab_ok\nslab_ok:\n  store i64 %next, ptr @zen_heap_off, align 8\n  %base = getelementptr inbounds i8, ptr @zen_heap, i64 %cur\n  store i64 %tag, ptr %base, align 8\n  %nptr = getelementptr inbounds i8, ptr %base, i64 8\n  store ptr null, ptr %nptr, align __PA__\n  store atomic i64 0, ptr @zen_alloc_lock release, align 8\n  %user = getelementptr inbounds i8, ptr %base, i64 16\n  ret ptr %user\nfail_unlk:\n  store atomic i64 0, ptr @zen_alloc_lock release, align 8\n  ret ptr null\nbump_large:\n  %lk2 = cmpxchg ptr @zen_alloc_lock, i64 0, i64 1 acquire monotonic\n  %lok2 = extractvalue { i64, i1 } %lk2, 1\n  br i1 %lok2, label %bl_do, label %bump_large\nbl_do:\n  %lcur = load i64, ptr @zen_heap_off, align 8\n  %sz_adj = add i64 %s_safe, 15\n  %mask = and i64 %sz_adj, -16\n  %lneed = add i64 %mask, 16\n  %lnext = add i64 %lcur, %lneed\n  %loob = icmp sgt i64 %lnext, 2097152\n  br i1 %loob, label %fail_unlk, label %large_ok\nlarge_ok:\n  store i64 %lnext, ptr @zen_heap_off, align 8\n  %lbase = getelementptr inbounds i8, ptr @zen_heap, i64 %lcur\n  store i64 -200, ptr %lbase, align 8\n  %lnptr = getelementptr inbounds i8, ptr %lbase, i64 8\n  store ptr null, ptr %lnptr, align __PA__\n  store atomic i64 0, ptr @zen_alloc_lock release, align 8\n  %luser = getelementptr inbounds i8, ptr %lbase, i64 16\n  ret ptr %luser\n}\n\n",
            "define void @zen_rt_free(ptr %user_ptr) {\nentry:\n  %is_null = icmp eq ptr %user_ptr, null\n  br i1 %is_null, label %done, label %spin\nspin:\n  %lk = cmpxchg ptr @zen_alloc_lock, i64 0, i64 1 acquire monotonic\n  %lok = extractvalue { i64, i1 } %lk, 1\n  br i1 %lok, label %chk_cache, label %spin\nchk_cache:\n  %clp = load ptr, ptr @zen_long_str_ptr\n  %m_long = icmp eq ptr %user_ptr, %clp\n  br i1 %m_long, label %clr_long, label %chk_last_free\nclr_long:\n  store ptr null, ptr @zen_long_str_ptr\n  br label %chk_last_free\nchk_last_free:\n  %csp = load ptr, ptr @zen_last_str_ptr\n  %m_last = icmp eq ptr %user_ptr, %csp\n  br i1 %m_last, label %clr_last, label %chk_hdr\nclr_last:\n  store ptr null, ptr @zen_last_str_ptr\n  br label %chk_hdr\nchk_hdr:\n  %base = getelementptr inbounds i8, ptr %user_ptr, i64 -16\n  %tag = load i64, ptr %base, align 8\n  %ge_m13 = icmp sge i64 %tag, -13\n  %le_m1 = icmp sle i64 %tag, -1\n  %valid_cls = and i1 %ge_m13, %le_m1\n  br i1 %valid_cls, label %fl_push, label %unlk\nfl_push:\n  %cls = sub i64 -1, %tag\n  %fl_slot = getelementptr inbounds [13 x ptr], ptr @zen_free_lists, i64 0, i64 %cls\n  %old_head = load ptr, ptr %fl_slot, align __PA__\n  store i64 -100, ptr %base, align 8\n  %nptr_addr = getelementptr inbounds i8, ptr %base, i64 8\n  store ptr %old_head, ptr %nptr_addr, align __PA__\n  store ptr %base, ptr %fl_slot, align __PA__\n  br label %unlk\nunlk:\n  store atomic i64 0, ptr @zen_alloc_lock release, align 8\n  br label %done\ndone:\n  ret void\n}\n\n",
        )
        .replace("__PA__", ptr_align),
    );

    s.push_str(&emit_common_vgz_helpers_ir());
    s.push('\n');
    s.push_str(&emit_android_io_ir(is_32bit));
    s.push('\n');
    s.push_str(&emit_android_present_ir(ptr_align));
    s.push('\n');
    s.push_str(&emit_android_print_ir(is_32bit));
    s
}
