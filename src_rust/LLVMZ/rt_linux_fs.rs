pub(super) fn emit_linux_x64_fs_ir() -> &'static str {
    r#"
define ptr @zen_rt_read_file(ptr %path) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %empty, label %open_f
open_f:
  %fd = call i64 @zen_rt_sys_open(ptr %path, i64 0, i64 0)
  %bad_fd = icmp slt i64 %fd, 0
  br i1 %bad_fd, label %empty, label %init_buf
init_buf:
  %cap = alloca i64, align 8
  %len = alloca i64, align 8
  %bufp = alloca ptr, align 8
  %b0 = call ptr @zen_rt_alloc(i64 4096)
  %b0null = icmp eq ptr %b0, null
  br i1 %b0null, label %close_empty, label %setup
setup:
  store i64 4096, ptr %cap, align 8
  store i64 0, ptr %len, align 8
  store ptr %b0, ptr %bufp, align 8
  br label %read_check
read_check:
  %ccap = load i64, ptr %cap, align 8
  %clen = load i64, ptr %len, align 8
  %used1 = add i64 %clen, 1025
  %need_grow = icmp sgt i64 %used1, %ccap
  br i1 %need_grow, label %grow, label %do_read
grow:
  %ncap = mul i64 %ccap, 2
  %old = load ptr, ptr %bufp, align 8
  %nbuf = call ptr @zen_rt_alloc(i64 %ncap)
  %nnull = icmp eq ptr %nbuf, null
  br i1 %nnull, label %finish_close, label %copy_init
copy_init:
  %ci = alloca i64, align 8
  store i64 0, ptr %ci, align 8
  br label %copy_loop
copy_loop:
  %idx = load i64, ptr %ci, align 8
  %cok = icmp slt i64 %idx, %clen
  br i1 %cok, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i8, ptr %old, i64 %idx
  %bv = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %nbuf, i64 %idx
  store i8 %bv, ptr %dp, align 1
  %nidx = add i64 %idx, 1
  store i64 %nidx, ptr %ci, align 8
  br label %copy_loop
copy_done:
  call void @zen_rt_free(ptr %old)
  store ptr %nbuf, ptr %bufp, align 8
  store i64 %ncap, ptr %cap, align 8
  br label %do_read
do_read:
  %cur_cap = load i64, ptr %cap, align 8
  %cur_len = load i64, ptr %len, align 8
  %cur_buf = load ptr, ptr %bufp, align 8
  %max_r = sub i64 %cur_cap, 1
  %avail = sub i64 %max_r, %cur_len
  %dst = getelementptr inbounds i8, ptr %cur_buf, i64 %cur_len
  %n = call i64 @zen_rt_sys_read(i64 %fd, ptr %dst, i64 %avail)
  %is_eintr = icmp eq i64 %n, -4
  br i1 %is_eintr, label %do_read, label %check_read_res
check_read_res:
  %read_ok = icmp sgt i64 %n, 0
  br i1 %read_ok, label %adv, label %finish_close
adv:
  %nlen = add i64 %cur_len, %n
  store i64 %nlen, ptr %len, align 8
  br label %read_check
finish_close:
  %c_res = call i64 @zen_rt_sys_close(i64 %fd)
  %f_len = load i64, ptr %len, align 8
  %f_buf = load ptr, ptr %bufp, align 8
  %zp = getelementptr inbounds i8, ptr %f_buf, i64 %f_len
  store i8 0, ptr %zp, align 1
  ret ptr %f_buf
close_empty:
  %c2 = call i64 @zen_rt_sys_close(i64 %fd)
  br label %empty
empty:
  ret ptr @zen_rt_empty_str
}

define i64 @zen_rt_write_file(ptr %path, ptr %content) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %fail, label %open_f
open_f:
  %fd = call i64 @zen_rt_sys_open(ptr %path, i64 577, i64 420)
  %bad_fd = icmp slt i64 %fd, 0
  br i1 %bad_fd, label %fail, label %check_content
check_content:
  %cnull = icmp eq ptr %content, null
  br i1 %cnull, label %close_ok, label %init_w
init_w:
  %tot = call i64 @zen_rt_strlen(ptr %content)
  %off = alloca i64, align 8
  store i64 0, ptr %off, align 8
  br label %w_loop
w_loop:
  %cur = load i64, ptr %off, align 8
  %rem = sub i64 %tot, %cur
  %more = icmp sgt i64 %rem, 0
  br i1 %more, label %w_step, label %close_ok
w_step:
  %src = getelementptr inbounds i8, ptr %content, i64 %cur
  %wn = call i64 @zen_rt_sys_write(i64 %fd, ptr %src, i64 %rem)
  %is_eintr = icmp eq i64 %wn, -4
  br i1 %is_eintr, label %w_step, label %check_w
check_w:
  %wok = icmp sgt i64 %wn, 0
  br i1 %wok, label %w_adv, label %close_fail
w_adv:
  %ncur = add i64 %cur, %wn
  store i64 %ncur, ptr %off, align 8
  br label %w_loop
close_ok:
  %c1 = call i64 @zen_rt_sys_close(i64 %fd)
  ret i64 1
close_fail:
  %c2 = call i64 @zen_rt_sys_close(i64 %fd)
  br label %fail
fail:
  ret i64 0
}

define i64 @zen_rt_file_exists(ptr %path) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %no, label %chk
chk:
  %r = call i64 @zen_rt_sys_access(ptr %path, i64 0)
  %ok = icmp eq i64 %r, 0
  %z = zext i1 %ok to i64
  ret i64 %z
no:
  ret i64 0
}

define i64 @zen_rt_is_dir(ptr %path) {
entry:
  %st = alloca [144 x i8], align 8
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %no, label %do_stat
do_stat:
  %r = call i64 @zen_rt_sys_stat(ptr %path, ptr %st)
  %bad = icmp slt i64 %r, 0
  br i1 %bad, label %no, label %chk_mode
chk_mode:
  %mp = getelementptr inbounds i8, ptr %st, i64 24
  %mode = load i32, ptr %mp, align 4
  %fmt = and i32 %mode, 61440
  %is_d = icmp eq i32 %fmt, 16384
  %res = zext i1 %is_d to i64
  ret i64 %res
no:
  ret i64 0
}

define ptr @zen_rt_list_dir(ptr %path) {
entry:
  %dbuf = alloca [4096 x i8], align 8
  %off = alloca i64, align 8
  %ci = alloca i64, align 8
  %list = call ptr @zen_rt_list_new(i64 16)
  %lnull = icmp eq ptr %list, null
  %pnull = icmp eq ptr %path, null
  %bad_in = or i1 %lnull, %pnull
  br i1 %bad_in, label %ret_list, label %open_d
open_d:
  %fd = call i64 @zen_rt_sys_open(ptr %path, i64 65536, i64 0)
  %bad_fd = icmp slt i64 %fd, 0
  br i1 %bad_fd, label %ret_list, label %read_loop
read_loop:
  %nread = call i64 @zen_rt_sys_getdents64(i64 %fd, ptr %dbuf, i64 4096)
  %done_r = icmp sle i64 %nread, 0
  br i1 %done_r, label %close_d, label %init_off
init_off:
  store i64 0, ptr %off, align 8
  br label %entry_loop
entry_loop:
  %cur = load i64, ptr %off, align 8
  %more = icmp slt i64 %cur, %nread
  br i1 %more, label %parse_entry, label %read_loop
parse_entry:
  %ent = getelementptr inbounds i8, ptr %dbuf, i64 %cur
  %rp = getelementptr inbounds i8, ptr %ent, i64 16
  %r16 = load i16, ptr %rp, align 2
  %reclen = zext i16 %r16 to i64
  %bad_rec = icmp sle i64 %reclen, 0
  br i1 %bad_rec, label %close_d, label %chk_dots
chk_dots:
  %dname = getelementptr inbounds i8, ptr %ent, i64 19
  %c0 = load i8, ptr %dname, align 1
  %dot0 = icmp eq i8 %c0, 46
  br i1 %dot0, label %chk_dot1, label %copy_name
chk_dot1:
  %p1 = getelementptr inbounds i8, ptr %dname, i64 1
  %c1 = load i8, ptr %p1, align 1
  %is_cur = icmp eq i8 %c1, 0
  br i1 %is_cur, label %adv_entry, label %chk_dot2
chk_dot2:
  %dot1 = icmp eq i8 %c1, 46
  br i1 %dot1, label %chk_dot2_end, label %copy_name
chk_dot2_end:
  %p2 = getelementptr inbounds i8, ptr %dname, i64 2
  %c2 = load i8, ptr %p2, align 1
  %is_parent = icmp eq i8 %c2, 0
  br i1 %is_parent, label %adv_entry, label %copy_name
copy_name:
  %nlen = call i64 @zen_rt_strlen(ptr %dname)
  %alloc_sz = add i64 %nlen, 1
  %copy = call ptr @zen_rt_alloc(i64 %alloc_sz)
  %cnull = icmp eq ptr %copy, null
  br i1 %cnull, label %adv_entry, label %copy_init
copy_init:
  store i64 0, ptr %ci, align 8
  br label %copy_loop
copy_loop:
  %cci = load i64, ptr %ci, align 8
  %cle = icmp sle i64 %cci, %nlen
  br i1 %cle, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i8, ptr %dname, i64 %cci
  %bv = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %copy, i64 %cci
  store i8 %bv, ptr %dp, align 1
  %nci = add i64 %cci, 1
  store i64 %nci, ptr %ci, align 8
  br label %copy_loop
copy_done:
  %pv = ptrtoint ptr %copy to i64
  %ign = call i64 @zen_rt_list_push(ptr %list, i64 %pv)
  br label %adv_entry
adv_entry:
  %next = add i64 %cur, %reclen
  store i64 %next, ptr %off, align 8
  br label %entry_loop
close_d:
  %c_res = call i64 @zen_rt_sys_close(i64 %fd)
  br label %ret_list
ret_list:
  ret ptr %list
}

define i64 @zen_rt_create_dir(ptr %path) {
entry:
  %ci = alloca i64, align 8
  %idx = alloca i64, align 8
  %saved = alloca i8, align 1
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %fail, label %chk_len
chk_len:
  %len = call i64 @zen_rt_strlen(ptr %path)
  %empty = icmp sle i64 %len, 0
  br i1 %empty, label %fail, label %alloc_buf
alloc_buf:
  %asz = add i64 %len, 1
  %buf = call ptr @zen_rt_alloc(i64 %asz)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %fail, label %copy_init
copy_init:
  store i64 0, ptr %ci, align 8
  br label %copy_loop
copy_loop:
  %cci = load i64, ptr %ci, align 8
  %cle = icmp sle i64 %cci, %len
  br i1 %cle, label %copy_step, label %mk_init
copy_step:
  %sp = getelementptr inbounds i8, ptr %path, i64 %cci
  %bv = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %buf, i64 %cci
  store i8 %bv, ptr %dp, align 1
  %nci = add i64 %cci, 1
  store i64 %nci, ptr %ci, align 8
  br label %copy_loop
mk_init:
  store i64 1, ptr %idx, align 8
  br label %mk_loop
mk_loop:
  %i = load i64, ptr %idx, align 8
  %more = icmp sle i64 %i, %len
  br i1 %more, label %mk_chk, label %done_ok
mk_chk:
  %at_end = icmp eq i64 %i, %len
  br i1 %at_end, label %mk_prev_chk, label %mk_mid_chk
mk_mid_chk:
  %cp = getelementptr inbounds i8, ptr %buf, i64 %i
  %ch = load i8, ptr %cp, align 1
  %is_sl = icmp eq i8 %ch, 47
  br i1 %is_sl, label %mk_prev_chk, label %mk_next
mk_prev_chk:
  %im1 = sub i64 %i, 1
  %pp = getelementptr inbounds i8, ptr %buf, i64 %im1
  %pch = load i8, ptr %pp, align 1
  %prev_sl = icmp eq i8 %pch, 47
  br i1 %prev_sl, label %mk_next, label %mk_do
mk_do:
  %mp = getelementptr inbounds i8, ptr %buf, i64 %i
  %sv = load i8, ptr %mp, align 1
  store i8 %sv, ptr %saved, align 1
  store i8 0, ptr %mp, align 1
  %mr = call i64 @zen_rt_sys_mkdir(ptr %buf, i64 493)
  %s_val = load i8, ptr %saved, align 1
  store i8 %s_val, ptr %mp, align 1
  %ok0 = icmp eq i64 %mr, 0
  br i1 %ok0, label %mk_next, label %mk_err
mk_err:
  %eexist = icmp eq i64 %mr, -17
  br i1 %eexist, label %chk_existing, label %done_fail
chk_existing:
  %saved_c = load i8, ptr %saved, align 1
  store i8 0, ptr %mp, align 1
  %isdir = call i64 @zen_rt_is_dir(ptr %buf)
  store i8 %saved_c, ptr %mp, align 1
  %d_ok = icmp ne i64 %isdir, 0
  br i1 %d_ok, label %mk_next, label %done_fail
mk_next:
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %mk_loop
done_ok:
  call void @zen_rt_free(ptr %buf)
  ret i64 1
done_fail:
  call void @zen_rt_free(ptr %buf)
  ret i64 0
fail:
  ret i64 0
}

define i64 @zen_rt_delete_file(ptr %path) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %fail, label %try_unlink
try_unlink:
  %ru = call i64 @zen_rt_sys_unlink(ptr %path)
  %uok = icmp eq i64 %ru, 0
  br i1 %uok, label %ok, label %try_rmdir
try_rmdir:
  %rr = call i64 @zen_rt_sys_rmdir(ptr %path)
  %rok = icmp eq i64 %rr, 0
  %res = zext i1 %rok to i64
  ret i64 %res
ok:
  ret i64 1
fail:
  ret i64 0
}
"#
}
