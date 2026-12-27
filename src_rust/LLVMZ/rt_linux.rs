use super::vgz_ir::emit_common_vgz_helpers_ir;

pub(super) fn emit_linux_x64_nostd_rt_ir() -> String {
    format!(
        r#"; Zen Lang Pure no_std Runtime (Linux x86_64 syscalls + Self-Hosting + VGZ Framebuffer)
target triple = "x86_64-unknown-linux-gnu"

declare i32 @main()

@.nl = private unnamed_addr constant [2 x i8] c"\0A\00", align 1
@.vgz_ppm_path = private unnamed_addr constant [14 x i8] c"vgz_frame.ppm\00", align 1
@.zen_sh_path = private unnamed_addr constant [8 x i8] c"/bin/sh\00", align 1
@.zen_sh_c = private unnamed_addr constant [3 x i8] c"-c\00", align 1

@vgz_fb_ptr = internal global ptr null, align 8
@vgz_fb_w = internal global i64 0, align 8
@vgz_fb_h = internal global i64 0, align 8
@zen_saved_argc = internal global i64 0, align 8
@zen_saved_argv = internal global ptr null, align 8
@zen_saved_envp = internal global ptr null, align 8
@zen_slab_ptr = internal global ptr null, align 8
@zen_slab_rem = internal global i64 0, align 8
@zen_free_lists = internal global [13 x ptr] zeroinitializer, align 8

define i64 @zen_rt_sys_read(i64 %fd, ptr %buf, i64 %len) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 0, i64 %fd, ptr %buf, i64 %len)
  ret i64 %r
}}

define i64 @zen_rt_sys_write(i64 %fd, ptr %buf, i64 %len) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 1, i64 %fd, ptr %buf, i64 %len)
  ret i64 %r
}}

define i64 @zen_rt_sys_open(ptr %path, i64 %flags, i64 %mode) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 2, ptr %path, i64 %flags, i64 %mode)
  ret i64 %r
}}

define i64 @zen_rt_sys_close(i64 %fd) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 3, i64 %fd)
  ret i64 %r
}}

define i64 @zen_rt_sys_access(ptr %path, i64 %mode) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 21, ptr %path, i64 %mode)
  ret i64 %r
}}

define i64 @zen_rt_sys_stat(ptr %path, ptr %statbuf) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 4, ptr %path, ptr %statbuf)
  ret i64 %r
}}

define i64 @zen_rt_sys_mkdir(ptr %path, i64 %mode) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 83, ptr %path, i64 %mode)
  ret i64 %r
}}

define i64 @zen_rt_sys_rmdir(ptr %path) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 84, ptr %path)
  ret i64 %r
}}

define i64 @zen_rt_sys_unlink(ptr %path) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 87, ptr %path)
  ret i64 %r
}}

define i64 @zen_rt_sys_getdents64(i64 %fd, ptr %buf, i64 %count) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 217, i64 %fd, ptr %buf, i64 %count)
  ret i64 %r
}}

define i64 @zen_rt_sys_fork() {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},~{{rcx}},~{{r11}},~{{memory}}"(i64 57)
  ret i64 %r
}}

define i64 @zen_rt_sys_execve(ptr %path, ptr %argv, ptr %envp) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},~{{rcx}},~{{r11}},~{{memory}}"(i64 59, ptr %path, ptr %argv, ptr %envp)
  ret i64 %r
}}

define i64 @zen_rt_sys_wait4(i64 %pid, ptr %status, i64 %opts, ptr %rusage) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},{{r10}},~{{rcx}},~{{r11}},~{{memory}}"(i64 61, i64 %pid, ptr %status, i64 %opts, ptr %rusage)
  ret i64 %r
}}

define i64 @zen_rt_exit(i64 %code) {{
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 60, i64 %code)
  ret i64 0
}}

define i64 @zen_rt_time_ms() {{
entry:
  %ts = alloca [2 x i64], align 8
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 228, i64 1, ptr %ts)
  %ok = icmp eq i64 %r, 0
  br i1 %ok, label %calc, label %fail
calc:
  %psec = getelementptr inbounds [2 x i64], ptr %ts, i64 0, i64 0
  %pnsec = getelementptr inbounds [2 x i64], ptr %ts, i64 0, i64 1
  %sec = load i64, ptr %psec, align 8
  %nsec = load i64, ptr %pnsec, align 8
  %ms_sec = mul i64 %sec, 1000
  %ms_nsec = sdiv i64 %nsec, 1000000
  %tot = add i64 %ms_sec, %ms_nsec
  ret i64 %tot
fail:
  ret i64 0
}}

define void @zen_rt_init_args(i64 %argc, ptr %argv) {{
entry:
  store i64 %argc, ptr @zen_saved_argc, align 8
  store ptr %argv, ptr @zen_saved_argv, align 8
  %env_off = add i64 %argc, 1
  %envp = getelementptr inbounds ptr, ptr %argv, i64 %env_off
  store ptr %envp, ptr @zen_saved_envp, align 8
  ret void
}}

define i64 @zen_rt_argc() {{
  %c = load i64, ptr @zen_saved_argc, align 8
  ret i64 %c
}}

define ptr @zen_rt_argv(i64 %idx) {{
entry:
  %c = load i64, ptr @zen_saved_argc, align 8
  %neg = icmp slt i64 %idx, 0
  %oob = icmp sge i64 %idx, %c
  %bad = or i1 %neg, %oob
  br i1 %bad, label %empty, label %load_arr
load_arr:
  %arr = load ptr, ptr @zen_saved_argv, align 8
  %null_arr = icmp eq ptr %arr, null
  br i1 %null_arr, label %empty, label %load_p
load_p:
  %pp = getelementptr inbounds ptr, ptr %arr, i64 %idx
  %s = load ptr, ptr %pp, align 8
  %null_s = icmp eq ptr %s, null
  br i1 %null_s, label %empty, label %ok
ok:
  ret ptr %s
empty:
  ret ptr @zen_rt_empty_str
}}

define ptr @zen_rt_alloc(i64 %size) {{
entry:
  %too_small = icmp slt i64 %size, 1
  %s_safe = select i1 %too_small, i64 1, i64 %size
  %is_large = icmp sgt i64 %s_safe, 65536
  br i1 %is_large, label %direct_mmap, label %cls_loop_init

cls_loop_init:
  br label %cls_loop

cls_loop:
  %cls = phi i64 [ 0, %cls_loop_init ], [ %cls_next, %cls_step ]
  %blk = phi i64 [ 16, %cls_loop_init ], [ %blk_next, %cls_step ]
  %fits = icmp sge i64 %blk, %s_safe
  br i1 %fits, label %fl_check, label %cls_step

cls_step:
  %cls_next = add i64 %cls, 1
  %blk_next = shl i64 %blk, 1
  br label %cls_loop

fl_check:
  %tag = sub i64 -1, %cls
  %fl_slot = getelementptr inbounds [13 x ptr], ptr @zen_free_lists, i64 0, i64 %cls
  %head = load ptr, ptr %fl_slot, align 8
  %has_free = icmp ne ptr %head, null
  br i1 %has_free, label %fl_pop, label %slab_try

fl_pop:
  %next_ptr_addr = getelementptr inbounds i8, ptr %head, i64 8
  %fl_next = load ptr, ptr %next_ptr_addr, align 8
  store ptr %fl_next, ptr %fl_slot, align 8
  store i64 %tag, ptr %head, align 8
  store ptr null, ptr %next_ptr_addr, align 8
  %fl_user = getelementptr inbounds i8, ptr %head, i64 16
  ret ptr %fl_user

slab_try:
  %need = add i64 %blk, 16
  %rem = load i64, ptr @zen_slab_rem, align 8
  %has_room = icmp sge i64 %rem, %need
  br i1 %has_room, label %slab_hit, label %slab_new

slab_hit:
  %cur = load ptr, ptr @zen_slab_ptr, align 8
  %next = getelementptr inbounds i8, ptr %cur, i64 %need
  %nrem = sub i64 %rem, %need
  store ptr %next, ptr @zen_slab_ptr, align 8
  store i64 %nrem, ptr @zen_slab_rem, align 8
  store i64 %tag, ptr %cur, align 8
  %cur_nptr = getelementptr inbounds i8, ptr %cur, i64 8
  store ptr null, ptr %cur_nptr, align 8
  %user = getelementptr inbounds i8, ptr %cur, i64 16
  ret ptr %user

slab_new:
  %s_addr = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},{{r10}},{{r8}},{{r9}},~{{rcx}},~{{r11}},~{{memory}}"(i64 9, i64 0, i64 2097152, i64 3, i64 34, i64 -1, i64 0)
  %s_err = icmp slt i64 %s_addr, 0
  br i1 %s_err, label %fail, label %slab_init

slab_init:
  %slab = inttoptr i64 %s_addr to ptr
  %s_next = getelementptr inbounds i8, ptr %slab, i64 %need
  %s_rem = sub i64 2097152, %need
  store ptr %s_next, ptr @zen_slab_ptr, align 8
  store i64 %s_rem, ptr @zen_slab_rem, align 8
  store i64 %tag, ptr %slab, align 8
  %slab_nptr = getelementptr inbounds i8, ptr %slab, i64 8
  store ptr null, ptr %slab_nptr, align 8
  %s_user = getelementptr inbounds i8, ptr %slab, i64 16
  ret ptr %s_user

direct_mmap:
  %size_ovf = icmp ugt i64 %s_safe, 9223372036854771712
  br i1 %size_ovf, label %fail, label %do_mmap
do_mmap:
  %s_p15 = add i64 %s_safe, 15
  %aligned = and i64 %s_p15, -16
  %raw_sz = add i64 %aligned, 16
  %addr = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},{{rdx}},{{r10}},{{r8}},{{r9}},~{{rcx}},~{{r11}},~{{memory}}"(i64 9, i64 0, i64 %raw_sz, i64 3, i64 34, i64 -1, i64 0)
  %is_err = icmp slt i64 %addr, 0
  br i1 %is_err, label %fail, label %ok

fail:
  ret ptr null

ok:
  %base = inttoptr i64 %addr to ptr
  store i64 %raw_sz, ptr %base, align 8
  %d_nptr = getelementptr inbounds i8, ptr %base, i64 8
  store ptr null, ptr %d_nptr, align 8
  %d_user = getelementptr inbounds i8, ptr %base, i64 16
  ret ptr %d_user
}}

define void @zen_rt_free(ptr %user_ptr) {{
entry:
  %is_null = icmp eq ptr %user_ptr, null
  br i1 %is_null, label %done, label %chk_cache

chk_cache:
  %clp = load ptr, ptr @zen_long_str_ptr
  %m_long = icmp eq ptr %user_ptr, %clp
  br i1 %m_long, label %clr_long, label %chk_last_free
clr_long:
  store ptr null, ptr @zen_long_str_ptr
  br label %chk_last_free
chk_last_free:
  %csp = load ptr, ptr @zen_last_str_ptr
  %m_last = icmp eq ptr %user_ptr, %csp
  br i1 %m_last, label %clr_last, label %chk_hdr
clr_last:
  store ptr null, ptr @zen_last_str_ptr
  br label %chk_hdr

chk_hdr:
  %base = getelementptr inbounds i8, ptr %user_ptr, i64 -16
  %raw_sz = load i64, ptr %base, align 8
  %is_mmap = icmp sgt i64 %raw_sz, 0
  br i1 %is_mmap, label %exec_unmap, label %chk_slab

chk_slab:
  %ge_m13 = icmp sge i64 %raw_sz, -13
  %le_m1 = icmp sle i64 %raw_sz, -1
  %valid_cls = and i1 %ge_m13, %le_m1
  br i1 %valid_cls, label %fl_push, label %done

fl_push:
  %cls = sub i64 -1, %raw_sz
  %fl_slot = getelementptr inbounds [13 x ptr], ptr @zen_free_lists, i64 0, i64 %cls
  %old_head = load ptr, ptr %fl_slot, align 8
  store i64 -100, ptr %base, align 8
  %nptr_addr = getelementptr inbounds i8, ptr %base, i64 8
  store ptr %old_head, ptr %nptr_addr, align 8
  store ptr %base, ptr %fl_slot, align 8
  br label %done

exec_unmap:
  %addr = ptrtoint ptr %base to i64
  %r = call i64 asm sideeffect "syscall", "={{rax}},{{rax}},{{rdi}},{{rsi}},~{{rcx}},~{{r11}},~{{memory}}"(i64 11, i64 %addr, i64 %raw_sz)
  br label %done
done:
  ret void
}}

define void @zen_rt_print_str(ptr %s) {{
entry:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %w1 = call i64 @zen_rt_sys_write(i64 1, ptr %s, i64 %len)
  %w2 = call i64 @zen_rt_sys_write(i64 1, ptr @.nl, i64 1)
  ret void
}}

define void @zen_rt_print_i64(i64 %n) {{
entry:
  %buf = alloca [32 x i8], align 1
  %pos = alloca i64, align 8
  %cur = alloca i64, align 8
  %neg = alloca i1, align 1
  %nl_p = getelementptr inbounds i8, ptr %buf, i64 31
  store i8 10, ptr %nl_p, align 1
  store i64 31, ptr %pos, align 8

  %is_zero = icmp eq i64 %n, 0
  br i1 %is_zero, label %emit_zero, label %check_neg

emit_zero:
  %z_p = getelementptr inbounds i8, ptr %buf, i64 30
  store i8 48, ptr %z_p, align 1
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
  %v_zero = icmp eq i64 %v, 0
  br i1 %v_zero, label %maybe_sign, label %emit_digit

emit_digit:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %ascii = add i64 %rem, 48
  %ch = trunc i64 %ascii to i8
  %p_cur = load i64, ptr %pos, align 8
  %p_next = sub i64 %p_cur, 1
  store i64 %p_next, ptr %pos, align 8
  %slot = getelementptr inbounds i8, ptr %buf, i64 %p_next
  store i8 %ch, ptr %slot, align 1
  br label %digits_loop

maybe_sign:
  %was_neg = load i1, ptr %neg, align 1
  br i1 %was_neg, label %emit_minus, label %flush

emit_minus:
  %p_m = load i64, ptr %pos, align 8
  %p_mnext = sub i64 %p_m, 1
  store i64 %p_mnext, ptr %pos, align 8
  %m_slot = getelementptr inbounds i8, ptr %buf, i64 %p_mnext
  store i8 45, ptr %m_slot, align 1
  br label %flush

flush:
  %start_idx = load i64, ptr %pos, align 8
  %out_ptr = getelementptr inbounds i8, ptr %buf, i64 %start_idx
  %out_len = sub i64 32, %start_idx
  %w = call i64 @zen_rt_sys_write(i64 1, ptr %out_ptr, i64 %out_len)
  ret void
}}

{common}

define ptr @zen_rt_read_file(ptr %path) {{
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
}}

define i64 @zen_rt_write_file(ptr %path, ptr %content) {{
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
}}

define i64 @zen_rt_file_exists(ptr %path) {{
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
}}

define i64 @zen_rt_is_dir(ptr %path) {{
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
}}

define ptr @zen_rt_list_dir(ptr %path) {{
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
}}

define i64 @zen_rt_create_dir(ptr %path) {{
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
}}

define i64 @zen_rt_delete_file(ptr %path) {{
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
}}

define i64 @zen_rt_run_cmd(ptr %cmd) {{
entry:
  %cnull = icmp eq ptr %cmd, null
  br i1 %cnull, label %fail, label %do_fork
do_fork:
  %pid = call i64 @zen_rt_sys_fork()
  %fork_err = icmp slt i64 %pid, 0
  br i1 %fork_err, label %fail, label %check_child
check_child:
  %is_child = icmp eq i64 %pid, 0
  br i1 %is_child, label %child, label %parent
child:
  %argv = alloca [4 x ptr], align 8
  %a0 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 0
  %a1 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 1
  %a2 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 2
  %a3 = getelementptr inbounds [4 x ptr], ptr %argv, i64 0, i64 3
  store ptr @.zen_sh_path, ptr %a0, align 8
  store ptr @.zen_sh_c, ptr %a1, align 8
  store ptr %cmd, ptr %a2, align 8
  store ptr null, ptr %a3, align 8
  %empty_env = alloca [1 x ptr], align 8
  store ptr null, ptr %empty_env, align 8
  %saved_env = load ptr, ptr @zen_saved_envp, align 8
  %env_null = icmp eq ptr %saved_env, null
  %envp = select i1 %env_null, ptr %empty_env, ptr %saved_env
  %ex = call i64 @zen_rt_sys_execve(ptr @.zen_sh_path, ptr %argv, ptr %envp)
  %ign = call i64 @zen_rt_exit(i64 127)
  unreachable
parent:
  %st = alloca i32, align 4
  store i32 0, ptr %st, align 4
  br label %wait_loop
wait_loop:
  %wr = call i64 @zen_rt_sys_wait4(i64 %pid, ptr %st, i64 0, ptr null)
  %is_eintr = icmp eq i64 %wr, -4
  br i1 %is_eintr, label %wait_loop, label %wait_done
wait_done:
  %w_err = icmp slt i64 %wr, 0
  br i1 %w_err, label %fail, label %decode_st
decode_st:
  %w32 = load i32, ptr %st, align 4
  %w64 = sext i32 %w32 to i64
  %sig = and i64 %w64, 127
  %normal = icmp eq i64 %sig, 0
  br i1 %normal, label %normal_exit, label %fail
normal_exit:
  %shifted = lshr i64 %w64, 8
  %code = and i64 %shifted, 255
  ret i64 %code
fail:
  ret i64 -1
}}

define i64 @vgz_renderizar_ventana() {{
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

  %fd = call i64 @zen_rt_sys_open(ptr @.vgz_ppm_path, i64 577, i64 420)
  %fd_bad = icmp slt i64 %fd, 0
  br i1 %fd_bad, label %done, label %do_write
do_write:
  %w1 = call i64 @zen_rt_sys_write(i64 %fd, ptr %hdr, i64 %hdr_len)
  %px = mul i64 %fw, %fh
  %fb_bytes = mul i64 %px, 3
  %w2 = call i64 @zen_rt_sys_write(i64 %fd, ptr %fb, i64 %fb_bytes)
  %c = call i64 @zen_rt_sys_close(i64 %fd)
  br label %done
done:
  ret i64 1
}}

define ptr @zen_rt_env_get(ptr %key) {{
entry:
  %k_null = icmp eq ptr %key, null
  br i1 %k_null, label %empty, label %chk_env
chk_env:
  %klen = call i64 @zen_rt_strlen(ptr %key)
  %k_empty = icmp eq i64 %klen, 0
  br i1 %k_empty, label %empty, label %load_envp
load_envp:
  %envp = load ptr, ptr @zen_saved_envp, align 8
  %e_null = icmp eq ptr %envp, null
  br i1 %e_null, label %empty, label %loop_init
loop_init:
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop_cond
loop_cond:
  %i = load i64, ptr %idx, align 8
  %ep = getelementptr inbounds ptr, ptr %envp, i64 %i
  %entry_s = load ptr, ptr %ep, align 8
  %end = icmp eq ptr %entry_s, null
  br i1 %end, label %empty, label %cmp_init
cmp_init:
  %j = alloca i64, align 8
  store i64 0, ptr %j, align 8
  br label %cmp_loop
cmp_loop:
  %cj = load i64, ptr %j, align 8
  %at_key_end = icmp eq i64 %cj, %klen
  br i1 %at_key_end, label %chk_eq, label %cmp_byte
cmp_byte:
  %kp = getelementptr inbounds i8, ptr %key, i64 %cj
  %sp = getelementptr inbounds i8, ptr %entry_s, i64 %cj
  %kb = load i8, ptr %kp, align 1
  %sb = load i8, ptr %sp, align 1
  %same = icmp eq i8 %kb, %sb
  br i1 %same, label %cmp_next, label %loop_next
cmp_next:
  %cj1 = add i64 %cj, 1
  store i64 %cj1, ptr %j, align 8
  br label %cmp_loop
chk_eq:
  %eqp = getelementptr inbounds i8, ptr %entry_s, i64 %klen
  %eqb = load i8, ptr %eqp, align 1
  %is_eq = icmp eq i8 %eqb, 61
  br i1 %is_eq, label %found, label %loop_next
found:
  %val_off = add i64 %klen, 1
  %val_p = getelementptr inbounds i8, ptr %entry_s, i64 %val_off
  %vlen = call i64 @zen_rt_strlen(ptr %val_p)
  %vsz = add i64 %vlen, 1
  %buf = call ptr @zen_rt_alloc(i64 %vsz)
  call void @zen_rt_memcpy(ptr %buf, ptr %val_p, i64 %vsz)
  ret ptr %buf
loop_next:
  %i1 = add i64 %i, 1
  store i64 %i1, ptr %idx, align 8
  br label %loop_cond
empty:
  ret ptr @zen_rt_empty_str
}}

define ptr @zen_rt_read_line() {{
entry:
  %cap = alloca i64, align 8
  %len = alloca i64, align 8
  %bufp = alloca ptr, align 8
  %ch = alloca i8, align 1
  store i64 128, ptr %cap, align 8
  store i64 0, ptr %len, align 8
  %init_buf = call ptr @zen_rt_alloc(i64 128)
  store ptr %init_buf, ptr %bufp, align 8
  br label %read_loop
read_loop:
  %n = call i64 @zen_rt_sys_read(i64 0, ptr %ch, i64 1)
  %eof = icmp sle i64 %n, 0
  br i1 %eof, label %finish, label %chk_nl
chk_nl:
  %b = load i8, ptr %ch, align 1
  %is_nl = icmp eq i8 %b, 10
  br i1 %is_nl, label %finish, label %chk_cap
chk_cap:
  %cur_len = load i64, ptr %len, align 8
  %cur_cap = load i64, ptr %cap, align 8
  %need = add i64 %cur_len, 2
  %full = icmp sgt i64 %need, %cur_cap
  br i1 %full, label %grow, label %append
grow:
  %new_cap = shl i64 %cur_cap, 1
  %new_buf = call ptr @zen_rt_alloc(i64 %new_cap)
  %old_buf = load ptr, ptr %bufp, align 8
  call void @zen_rt_memcpy(ptr %new_buf, ptr %old_buf, i64 %cur_len)
  call void @zen_rt_free(ptr %old_buf)
  store ptr %new_buf, ptr %bufp, align 8
  store i64 %new_cap, ptr %cap, align 8
  br label %append
append:
  %dst_buf = load ptr, ptr %bufp, align 8
  %dst_p = getelementptr inbounds i8, ptr %dst_buf, i64 %cur_len
  store i8 %b, ptr %dst_p, align 1
  %next_len = add i64 %cur_len, 1
  store i64 %next_len, ptr %len, align 8
  br label %read_loop
finish:
  %f_len = load i64, ptr %len, align 8
  %f_buf = load ptr, ptr %bufp, align 8
  %has_bytes = icmp sgt i64 %f_len, 0
  br i1 %has_bytes, label %chk_cr, label %terminate
chk_cr:
  %last_i = sub i64 %f_len, 1
  %last_p = getelementptr inbounds i8, ptr %f_buf, i64 %last_i
  %last_b = load i8, ptr %last_p, align 1
  %is_cr = icmp eq i8 %last_b, 13
  br i1 %is_cr, label %strip_cr, label %terminate
strip_cr:
  store i64 %last_i, ptr %len, align 8
  br label %terminate
terminate:
  %t_len = load i64, ptr %len, align 8
  %t_p = getelementptr inbounds i8, ptr %f_buf, i64 %t_len
  store i8 0, ptr %t_p, align 1
  ret ptr %f_buf
}}

define void @zen_rt_eprint_str(ptr %s) {{
entry:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %w1 = call i64 @zen_rt_sys_write(i64 2, ptr %s, i64 %len)
  %w2 = call i64 @zen_rt_sys_write(i64 2, ptr @.nl, i64 1)
  ret void
}}

define void @zen_rt_eprint_i64(i64 %n) {{
entry:
  %s = call ptr @zen_rt_int_to_str(i64 %n)
  call void @zen_rt_eprint_str(ptr %s)
  call void @zen_rt_free(ptr %s)
  ret void
}}

define void @_start() #0 {{
  call void asm sideeffect "movq (%rsp), %rdi\0Aleaq 8(%rsp), %rsi\0Aandq $$-16, %rsp\0Acall zen_rt_init_args\0Acall main\0Amovq %rax, %rdi\0Amovq $$60, %rax\0Asyscall", ""()
  unreachable
}}

attributes #0 = {{ naked }}
"#,
        common = emit_common_vgz_helpers_ir()
    )
}
