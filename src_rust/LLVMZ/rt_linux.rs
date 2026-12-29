use super::rt_linux_fs::emit_linux_x64_fs_ir;
use super::rt_linux_sys::emit_linux_x64_sys_ir;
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
{fs}
{sys}
"#,
        common = emit_common_vgz_helpers_ir(),
        fs = emit_linux_x64_fs_ir(),
        sys = emit_linux_x64_sys_ir()
    )
}
