pub(super) fn emit_windows_io_ir() -> &'static str {
    r#"define ptr @zen_rt_read_file(ptr %path) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %empty, label %open_f
open_f:
  %hfile = call ptr @CreateFileA(ptr %path, i32 -2147483648, i32 1, ptr null, i32 3, i32 128, ptr null)
  %bad1 = icmp eq ptr %hfile, null
  %bad2 = icmp eq ptr %hfile, inttoptr (i64 -1 to ptr)
  %bad = or i1 %bad1, %bad2
  br i1 %bad, label %empty, label %init_buf
init_buf:
  %cap = alloca i64, align 8
  %len = alloca i64, align 8
  %bufp = alloca ptr, align 8
  %nread = alloca i32, align 4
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
  %avail32 = trunc i64 %avail to i32
  %dst = getelementptr inbounds i8, ptr %cur_buf, i64 %cur_len
  store i32 0, ptr %nread, align 4
  %ok = call i32 @ReadFile(ptr %hfile, ptr %dst, i32 %avail32, ptr %nread, ptr null)
  %is_fail = icmp eq i32 %ok, 0
  br i1 %is_fail, label %finish_close, label %check_n
check_n:
  %nr32 = load i32, ptr %nread, align 4
  %nr = zext i32 %nr32 to i64
  %more = icmp sgt i64 %nr, 0
  br i1 %more, label %adv, label %finish_close
adv:
  %nlen = add i64 %cur_len, %nr
  store i64 %nlen, ptr %len, align 8
  br label %read_check
finish_close:
  %c1 = call i32 @CloseHandle(ptr %hfile)
  %flen = load i64, ptr %len, align 8
  %fbuf = load ptr, ptr %bufp, align 8
  %zp = getelementptr inbounds i8, ptr %fbuf, i64 %flen
  store i8 0, ptr %zp, align 1
  ret ptr %fbuf
close_empty:
  %c2 = call i32 @CloseHandle(ptr %hfile)
  br label %empty
empty:
  ret ptr @zen_rt_empty_str
}

define i64 @zen_rt_write_file(ptr %path, ptr %content) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %fail, label %open_f
open_f:
  %hfile = call ptr @CreateFileA(ptr %path, i32 1073741824, i32 0, ptr null, i32 2, i32 128, ptr null)
  %bad1 = icmp eq ptr %hfile, null
  %bad2 = icmp eq ptr %hfile, inttoptr (i64 -1 to ptr)
  %bad = or i1 %bad1, %bad2
  br i1 %bad, label %fail, label %check_c
check_c:
  %cnull = icmp eq ptr %content, null
  br i1 %cnull, label %close_ok, label %do_write
do_write:
  %tot = call i64 @zen_rt_strlen(ptr %content)
  %tot32 = trunc i64 %tot to i32
  %written = alloca i32, align 4
  %ok = call i32 @WriteFile(ptr %hfile, ptr %content, i32 %tot32, ptr %written, ptr null)
  %c1 = call i32 @CloseHandle(ptr %hfile)
  %wok = icmp ne i32 %ok, 0
  %res = zext i1 %wok to i64
  ret i64 %res
close_ok:
  %c2 = call i32 @CloseHandle(ptr %hfile)
  ret i64 1
fail:
  ret i64 0
}

define i64 @zen_rt_file_exists(ptr %path) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %no, label %chk
chk:
  %attr = call i32 @GetFileAttributesA(ptr %path)
  %ok = icmp ne i32 %attr, -1
  %res = zext i1 %ok to i64
  ret i64 %res
no:
  ret i64 0
}

define i64 @zen_rt_is_dir(ptr %path) {
entry:
  %pnull = icmp eq ptr %path, null
  br i1 %pnull, label %no, label %chk
chk:
  %attr = call i32 @GetFileAttributesA(ptr %path)
  %valid = icmp ne i32 %attr, -1
  %masked = and i32 %attr, 16
  %is_d = icmp ne i32 %masked, 0
  %both = and i1 %valid, %is_d
  %res = zext i1 %both to i64
  ret i64 %res
no:
  ret i64 0
}

define ptr @zen_rt_list_dir(ptr %path) {
entry:
  %fdata = alloca [320 x i8], align 8
  %pi = alloca i64, align 8
  %ci = alloca i64, align 8
  %list = call ptr @zen_rt_list_new(i64 16)
  %lnull = icmp eq ptr %list, null
  %pnull = icmp eq ptr %path, null
  %bad_in = or i1 %lnull, %pnull
  br i1 %bad_in, label %ret_list, label %chk_len
chk_len:
  %plen = call i64 @zen_rt_strlen(ptr %path)
  %empty = icmp sle i64 %plen, 0
  br i1 %empty, label %ret_list, label %build_pat
build_pat:
  %psz = add i64 %plen, 4
  %pat = call ptr @zen_rt_alloc(i64 %psz)
  %pat_null = icmp eq ptr %pat, null
  br i1 %pat_null, label %ret_list, label %copy_pat_init
copy_pat_init:
  store i64 0, ptr %pi, align 8
  br label %copy_pat_loop
copy_pat_loop:
  %cpi = load i64, ptr %pi, align 8
  %pmore = icmp slt i64 %cpi, %plen
  br i1 %pmore, label %copy_pat_step, label %append_star
copy_pat_step:
  %psp = getelementptr inbounds i8, ptr %path, i64 %cpi
  %pbv = load i8, ptr %psp, align 1
  %pdp = getelementptr inbounds i8, ptr %pat, i64 %cpi
  store i8 %pbv, ptr %pdp, align 1
  %npi = add i64 %cpi, 1
  store i64 %npi, ptr %pi, align 8
  br label %copy_pat_loop
append_star:
  %pm1 = sub i64 %plen, 1
  %last_p = getelementptr inbounds i8, ptr %path, i64 %pm1
  %last_ch = load i8, ptr %last_p, align 1
  %is_f = icmp eq i8 %last_ch, 47
  %is_b = icmp eq i8 %last_ch, 92
  %has_sep = or i1 %is_f, %is_b
  br i1 %has_sep, label %put_star, label %put_sep_star
put_sep_star:
  %sp_pos = getelementptr inbounds i8, ptr %pat, i64 %plen
  store i8 92, ptr %sp_pos, align 1
  %p1_off = add i64 %plen, 1
  br label %put_star
put_star:
  %star_off = phi i64 [ %plen, %append_star ], [ %p1_off, %put_sep_star ]
  %st_pos = getelementptr inbounds i8, ptr %pat, i64 %star_off
  store i8 42, ptr %st_pos, align 1
  %nul_off = add i64 %star_off, 1
  %nul_pos = getelementptr inbounds i8, ptr %pat, i64 %nul_off
  store i8 0, ptr %nul_pos, align 1
  %hfind = call ptr @FindFirstFileA(ptr %pat, ptr %fdata)
  call void @zen_rt_free(ptr %pat)
  %hbad1 = icmp eq ptr %hfind, null
  %hbad2 = icmp eq ptr %hfind, inttoptr (i64 -1 to ptr)
  %hbad = or i1 %hbad1, %hbad2
  br i1 %hbad, label %ret_list, label %chk_entry
chk_entry:
  %fname = getelementptr inbounds i8, ptr %fdata, i64 44
  %c0 = load i8, ptr %fname, align 1
  %dot0 = icmp eq i8 %c0, 46
  br i1 %dot0, label %chk_dot1, label %copy_name
chk_dot1:
  %fp1 = getelementptr inbounds i8, ptr %fname, i64 1
  %c1 = load i8, ptr %fp1, align 1
  %is_cur = icmp eq i8 %c1, 0
  br i1 %is_cur, label %next_entry, label %chk_dot2
chk_dot2:
  %dot1 = icmp eq i8 %c1, 46
  br i1 %dot1, label %chk_dot2_end, label %copy_name
chk_dot2_end:
  %fp2 = getelementptr inbounds i8, ptr %fname, i64 2
  %c2 = load i8, ptr %fp2, align 1
  %is_parent = icmp eq i8 %c2, 0
  br i1 %is_parent, label %next_entry, label %copy_name
copy_name:
  %flen = call i64 @zen_rt_strlen(ptr %fname)
  %fsz = add i64 %flen, 1
  %copy = call ptr @zen_rt_alloc(i64 %fsz)
  %cnull = icmp eq ptr %copy, null
  br i1 %cnull, label %next_entry, label %copy_init
copy_init:
  store i64 0, ptr %ci, align 8
  br label %copy_loop
copy_loop:
  %cci = load i64, ptr %ci, align 8
  %cle = icmp sle i64 %cci, %flen
  br i1 %cle, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i8, ptr %fname, i64 %cci
  %bv = load i8, ptr %sp, align 1
  %dp = getelementptr inbounds i8, ptr %copy, i64 %cci
  store i8 %bv, ptr %dp, align 1
  %nci = add i64 %cci, 1
  store i64 %nci, ptr %ci, align 8
  br label %copy_loop
copy_done:
  %pv = ptrtoint ptr %copy to i64
  %ign = call i64 @zen_rt_list_push(ptr %list, i64 %pv)
  br label %next_entry
next_entry:
  %more = call i32 @FindNextFileA(ptr %hfind, ptr %fdata)
  %has_more = icmp ne i32 %more, 0
  br i1 %has_more, label %chk_entry, label %done_find
done_find:
  %fc = call i32 @FindClose(ptr %hfind)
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
  br i1 %at_end, label %mk_drive_chk, label %mk_mid_chk
mk_mid_chk:
  %cp = getelementptr inbounds i8, ptr %buf, i64 %i
  %ch = load i8, ptr %cp, align 1
  %is_f = icmp eq i8 %ch, 47
  %is_b = icmp eq i8 %ch, 92
  %is_sl = or i1 %is_f, %is_b
  br i1 %is_sl, label %mk_drive_chk, label %mk_next
mk_drive_chk:
  %is_i2 = icmp eq i64 %i, 2
  br i1 %is_i2, label %chk_colon, label %mk_prev_chk
chk_colon:
  %p_col = getelementptr inbounds i8, ptr %buf, i64 1
  %c_col = load i8, ptr %p_col, align 1
  %is_col = icmp eq i8 %c_col, 58
  br i1 %is_col, label %mk_next, label %mk_prev_chk
mk_prev_chk:
  %im1 = sub i64 %i, 1
  %pp = getelementptr inbounds i8, ptr %buf, i64 %im1
  %pch = load i8, ptr %pp, align 1
  %pf = icmp eq i8 %pch, 47
  %pb = icmp eq i8 %pch, 92
  %prev_sl = or i1 %pf, %pb
  br i1 %prev_sl, label %mk_next, label %mk_do
mk_do:
  %mp = getelementptr inbounds i8, ptr %buf, i64 %i
  %sv = load i8, ptr %mp, align 1
  store i8 %sv, ptr %saved, align 1
  store i8 0, ptr %mp, align 1
  %mok = call i32 @CreateDirectoryA(ptr %buf, ptr null)
  %s_val = load i8, ptr %saved, align 1
  store i8 %s_val, ptr %mp, align 1
  %ok0 = icmp ne i32 %mok, 0
  br i1 %ok0, label %mk_next, label %mk_err
mk_err:
  %err = call i32 @GetLastError()
  %eexist = icmp eq i32 %err, 183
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
  br i1 %pnull, label %fail, label %try_del
try_del:
  %ok1 = call i32 @DeleteFileA(ptr %path)
  %d1 = icmp ne i32 %ok1, 0
  br i1 %d1, label %ok, label %try_rmdir
try_rmdir:
  %ok2 = call i32 @RemoveDirectoryA(ptr %path)
  %d2 = icmp ne i32 %ok2, 0
  %res = zext i1 %d2 to i64
  ret i64 %res
ok:
  ret i64 1
fail:
  ret i64 0
}

define i64 @zen_rt_run_cmd(ptr %cmd) {
entry:
  %cnull = icmp eq ptr %cmd, null
  br i1 %cnull, label %fail, label %build_cmd
build_cmd:
  %full = call ptr @zen_rt_strcat(ptr @.zen_cmd_prefix, ptr %cmd)
  %si = alloca [104 x i8], align 8
  %pi = alloca [24 x i8], align 8
  %zi = alloca i64, align 8
  store i64 0, ptr %zi, align 8
  br label %z_loop
z_loop:
  %ci = load i64, ptr %zi, align 8
  %zok = icmp slt i64 %ci, 104
  br i1 %zok, label %z_step, label %z_done
z_step:
  %sp = getelementptr inbounds [104 x i8], ptr %si, i64 0, i64 %ci
  store i8 0, ptr %sp, align 1
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %zi, align 8
  br label %z_loop
z_done:
  store i32 104, ptr %si, align 4
  store i64 0, ptr %pi, align 8
  %pi1 = getelementptr inbounds i64, ptr %pi, i64 1
  store i64 0, ptr %pi1, align 8
  %pi2 = getelementptr inbounds i64, ptr %pi, i64 2
  store i64 0, ptr %pi2, align 8
  %created = call i32 @CreateProcessA(ptr null, ptr %full, ptr null, ptr null, i32 0, i32 0, ptr null, ptr null, ptr %si, ptr %pi)
  %ok = icmp ne i32 %created, 0
  br i1 %ok, label %wait_proc, label %fail
wait_proc:
  %hproc = load ptr, ptr %pi, align 8
  %hthr = load ptr, ptr %pi1, align 8
  %w = call i32 @WaitForSingleObject(ptr %hproc, i32 -1)
  %code32 = alloca i32, align 4
  store i32 -1, ptr %code32, align 4
  %got = call i32 @GetExitCodeProcess(ptr %hproc, ptr %code32)
  %c1 = call i32 @CloseHandle(ptr %hthr)
  %c2 = call i32 @CloseHandle(ptr %hproc)
  %res32 = load i32, ptr %code32, align 4
  %res64 = sext i32 %res32 to i64
  ret i64 %res64
fail:
  ret i64 -1
}

define i64 @vgz_renderizar_ventana() {
entry:
  %fb = load ptr, ptr @vgz_fb_ptr, align 8
  %is_null = icmp eq ptr %fb, null
  br i1 %is_null, label %done, label %write_ppm
write_ppm:
  %fw = load i64, ptr @vgz_fb_w, align 8
  %fh = load i64, ptr @vgz_fb_h, align 8
  %hdr = alloca [64 x i8], align 1
  %h0 = getelementptr inbounds i8, ptr %hdr, i64 0
  store i8 80, ptr %h0, align 1
  %h1 = getelementptr inbounds i8, ptr %hdr, i64 1
  store i8 54, ptr %h1, align 1
  %h2 = getelementptr inbounds i8, ptr %hdr, i64 2
  store i8 10, ptr %h2, align 1
  %pos1 = call i64 @zen_append_uint(ptr %hdr, i64 3, i64 %fw)
  %sp = getelementptr inbounds i8, ptr %hdr, i64 %pos1
  store i8 32, ptr %sp, align 1
  %pos2_in = add i64 %pos1, 1
  %pos2 = call i64 @zen_append_uint(ptr %hdr, i64 %pos2_in, i64 %fh)
  %nl1 = getelementptr inbounds i8, ptr %hdr, i64 %pos2
  store i8 10, ptr %nl1, align 1
  %p255_0 = add i64 %pos2, 1
  %s2 = getelementptr inbounds i8, ptr %hdr, i64 %p255_0
  store i8 50, ptr %s2, align 1
  %p255_1 = add i64 %pos2, 2
  %s5a = getelementptr inbounds i8, ptr %hdr, i64 %p255_1
  store i8 53, ptr %s5a, align 1
  %p255_2 = add i64 %pos2, 3
  %s5b = getelementptr inbounds i8, ptr %hdr, i64 %p255_2
  store i8 53, ptr %s5b, align 1
  %p255_3 = add i64 %pos2, 4
  %nl2 = getelementptr inbounds i8, ptr %hdr, i64 %p255_3
  store i8 10, ptr %nl2, align 1
  %hdr_len = add i64 %pos2, 5

  %hfile = call ptr @CreateFileA(ptr @.vgz_ppm_path, i32 1073741824, i32 0, ptr null, i32 2, i32 128, ptr null)
  %bad1 = icmp eq ptr %hfile, null
  %bad2 = icmp eq ptr %hfile, inttoptr (i64 -1 to ptr)
  %bad = or i1 %bad1, %bad2
  br i1 %bad, label %done, label %do_write
do_write:
  %written = alloca i32, align 4
  %hdr32 = trunc i64 %hdr_len to i32
  %w1 = call i32 @WriteFile(ptr %hfile, ptr %hdr, i32 %hdr32, ptr %written, ptr null)
  %px = mul i64 %fw, %fh
  %fb_bytes = mul i64 %px, 3
  %fb32 = trunc i64 %fb_bytes to i32
  %w2 = call i32 @WriteFile(ptr %hfile, ptr %fb, i32 %fb32, ptr %written, ptr null)
  %c = call i32 @CloseHandle(ptr %hfile)
  br label %done
done:
  ret i64 1
}

define i32 @mainCRTStartup() {
  %rc = call i32 @main()
  call void @ExitProcess(i32 %rc)
  ret i32 %rc
}

define void @__chkstk() #0 {
  call void asm sideeffect "ret", ""()
  unreachable
}

attributes #0 = { naked }
"#
}
