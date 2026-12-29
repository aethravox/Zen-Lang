use super::rt_windows_io::emit_windows_io_ir;
use super::vgz_ir::emit_common_vgz_helpers_ir;

pub(super) fn emit_windows_x64_nostd_rt_ir() -> String {
    format!(
        r#"; Zen Lang Pure no_std Runtime (Windows x86_64 Kernel32 + Self-Hosting + VGZ Framebuffer)
target triple = "x86_64-pc-windows-msvc"

declare i32 @main()
declare ptr @GetStdHandle(i32)
declare i32 @WriteFile(ptr, ptr, i32, ptr, ptr)
declare i32 @ReadFile(ptr, ptr, i32, ptr, ptr)
declare ptr @VirtualAlloc(ptr, i64, i32, i32)
declare i32 @VirtualFree(ptr, i64, i32)
declare ptr @CreateFileA(ptr, i32, i32, ptr, i32, i32, ptr)
declare i32 @CloseHandle(ptr)
declare i32 @GetFileAttributesA(ptr)
declare i32 @CreateDirectoryA(ptr, ptr)
declare i32 @DeleteFileA(ptr)
declare i32 @RemoveDirectoryA(ptr)
declare i32 @GetLastError()
declare ptr @FindFirstFileA(ptr, ptr)
declare i32 @FindNextFileA(ptr, ptr)
declare i32 @FindClose(ptr)
declare ptr @GetCommandLineA()
declare i32 @CreateProcessA(ptr, ptr, ptr, ptr, i32, i32, ptr, ptr, ptr, ptr)
declare i32 @WaitForSingleObject(ptr, i32)
declare i32 @GetExitCodeProcess(ptr, ptr)
declare i64 @GetTickCount64()
declare void @ExitProcess(i32)
declare i32 @GetEnvironmentVariableA(ptr, ptr, i32)
declare void @Sleep(i32)
declare i32 @SwitchToThread()
declare ptr @CreateThread(ptr, i64, ptr, ptr, i32, ptr)
declare i32 @GetCurrentThreadId()

@.nl = private unnamed_addr constant [2 x i8] c"\0A\00", align 1
@.vgz_ppm_path = private unnamed_addr constant [14 x i8] c"vgz_frame.ppm\00", align 1
@.zen_cmd_prefix = private unnamed_addr constant [12 x i8] c"cmd.exe /c \00", align 1

@_fltused = global i32 1, align 4
@zen_alloc_lock = internal global i64 0, align 8
@vgz_fb_ptr = internal global ptr null, align 8
@vgz_fb_w = internal global i64 0, align 8
@vgz_fb_h = internal global i64 0, align 8

define ptr @zen_rt_alloc(i64 %size) {{
  %sz = add i64 %size, 1
  %p = call ptr @VirtualAlloc(ptr null, i64 %sz, i32 12288, i32 4)
  ret ptr %p
}}

define void @zen_rt_free(ptr %p) {{
  %is_null = icmp eq ptr %p, null
  br i1 %is_null, label %done, label %spin
spin:
  %lk = cmpxchg ptr @zen_alloc_lock, i64 0, i64 1 acquire monotonic
  %ok = extractvalue {{ i64, i1 }} %lk, 1
  br i1 %ok, label %do_free, label %spin
do_free:
  %clp = load ptr, ptr @zen_long_str_ptr
  %m_long = icmp eq ptr %p, %clp
  br i1 %m_long, label %clr_long, label %chk_last_free
clr_long:
  store ptr null, ptr @zen_long_str_ptr
  br label %chk_last_free
chk_last_free:
  %csp = load ptr, ptr @zen_last_str_ptr
  %m_last = icmp eq ptr %p, %csp
  br i1 %m_last, label %clr_last, label %exec_free
clr_last:
  store ptr null, ptr @zen_last_str_ptr
  br label %exec_free
exec_free:
  store atomic i64 0, ptr @zen_alloc_lock release, align 8
  %r = call i32 @VirtualFree(ptr %p, i64 0, i32 32768)
  br label %done
done:
  ret void
}}

define i64 @zen_rt_exit(i64 %code) {{
  %c32 = trunc i64 %code to i32
  call void @ExitProcess(i32 %c32)
  ret i64 0
}}

define i64 @zen_rt_time_ms() {{
  %ms = call i64 @GetTickCount64()
  ret i64 %ms
}}

define internal void @zen_win_write_stdout(ptr %buf, i64 %len) {{
  %h = call ptr @GetStdHandle(i32 -11)
  %is_null = icmp eq ptr %h, null
  br i1 %is_null, label %done, label %do_write
do_write:
  %written = alloca i32, align 4
  %len32 = trunc i64 %len to i32
  %ok = call i32 @WriteFile(ptr %h, ptr %buf, i32 %len32, ptr %written, ptr null)
  br label %done
done:
  ret void
}}

define void @zen_rt_print_str(ptr %s) {{
  %len = call i64 @zen_rt_strlen(ptr %s)
  call void @zen_win_write_stdout(ptr %s, i64 %len)
  call void @zen_win_write_stdout(ptr @.nl, i64 1)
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
  call void @zen_win_write_stdout(ptr %out_ptr, i64 %out_len)
  ret void
}}

{common}

define internal i64 @zen_win_scan_cmdline(i64 %target_idx, ptr %out_ptr_slot) {{
entry:
  %cmd = call ptr @GetCommandLineA()
  %cnull = icmp eq ptr %cmd, null
  br i1 %cnull, label %done_zero, label %init
done_zero:
  ret i64 0
init:
  %pos = alloca i64, align 8
  %count = alloca i64, align 8
  store i64 0, ptr %pos, align 8
  store i64 0, ptr %count, align 8
  br label %skip_ws
skip_ws:
  %p0 = load i64, ptr %pos, align 8
  %cp0 = getelementptr inbounds i8, ptr %cmd, i64 %p0
  %ch0 = load i8, ptr %cp0, align 1
  %is_end0 = icmp eq i8 %ch0, 0
  br i1 %is_end0, label %finish, label %chk_ws
chk_ws:
  %is_sp = icmp eq i8 %ch0, 32
  %is_tab = icmp eq i8 %ch0, 9
  %is_ws = or i1 %is_sp, %is_tab
  br i1 %is_ws, label %adv_ws, label %start_arg
adv_ws:
  %np0 = add i64 %p0, 1
  store i64 %np0, ptr %pos, align 8
  br label %skip_ws
start_arg:
  %cur_idx = load i64, ptr %count, align 8
  %next_cnt = add i64 %cur_idx, 1
  store i64 %next_cnt, ptr %count, align 8
  %capture = icmp eq i64 %cur_idx, %target_idx
  %start_p = load i64, ptr %pos, align 8
  %in_q = alloca i1, align 1
  store i1 false, ptr %in_q, align 1
  br label %arg_scan
arg_scan:
  %p1 = load i64, ptr %pos, align 8
  %cp1 = getelementptr inbounds i8, ptr %cmd, i64 %p1
  %ch1 = load i8, ptr %cp1, align 1
  %end1 = icmp eq i8 %ch1, 0
  br i1 %end1, label %end_arg, label %chk_q
chk_q:
  %is_q = icmp eq i8 %ch1, 34
  br i1 %is_q, label %toggle_q, label %chk_delim
toggle_q:
  %q0 = load i1, ptr %in_q, align 1
  %q1 = xor i1 %q0, true
  store i1 %q1, ptr %in_q, align 1
  %np1 = add i64 %p1, 1
  store i64 %np1, ptr %pos, align 8
  br label %arg_scan
chk_delim:
  %q_cur = load i1, ptr %in_q, align 1
  br i1 %q_cur, label %step_arg, label %chk_ws2
chk_ws2:
  %sp2 = icmp eq i8 %ch1, 32
  %tab2 = icmp eq i8 %ch1, 9
  %ws2 = or i1 %sp2, %tab2
  br i1 %ws2, label %end_arg, label %step_arg
step_arg:
  %np2 = add i64 %p1, 1
  store i64 %np2, ptr %pos, align 8
  br label %arg_scan
end_arg:
  br i1 %capture, label %copy_arg, label %skip_ws
copy_arg:
  %end_p = load i64, ptr %pos, align 8
  %raw_len = sub i64 %end_p, %start_p
  %alloc_sz = add i64 %raw_len, 1
  %buf = call ptr @zen_rt_alloc(i64 %alloc_sz)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %finish, label %copy_init
copy_init:
  %si = alloca i64, align 8
  %di = alloca i64, align 8
  store i64 %start_p, ptr %si, align 8
  store i64 0, ptr %di, align 8
  br label %copy_loop
copy_loop:
  %csi = load i64, ptr %si, align 8
  %more = icmp slt i64 %csi, %end_p
  br i1 %more, label %copy_step, label %copy_done
copy_step:
  %scp = getelementptr inbounds i8, ptr %cmd, i64 %csi
  %cb = load i8, ptr %scp, align 1
  %nsi = add i64 %csi, 1
  store i64 %nsi, ptr %si, align 8
  %cq = icmp eq i8 %cb, 34
  br i1 %cq, label %copy_loop, label %store_b
store_b:
  %cdi = load i64, ptr %di, align 8
  %dcp = getelementptr inbounds i8, ptr %buf, i64 %cdi
  store i8 %cb, ptr %dcp, align 1
  %ndi = add i64 %cdi, 1
  store i64 %ndi, ptr %di, align 8
  br label %copy_loop
copy_done:
  %fdi = load i64, ptr %di, align 8
  %zcp = getelementptr inbounds i8, ptr %buf, i64 %fdi
  store i8 0, ptr %zcp, align 1
  %has_slot = icmp ne ptr %out_ptr_slot, null
  br i1 %has_slot, label %write_slot, label %finish
write_slot:
  store ptr %buf, ptr %out_ptr_slot, align 8
  br label %finish
finish:
  %final_cnt = load i64, ptr %count, align 8
  ret i64 %final_cnt
}}

define i64 @zen_rt_argc() {{
  %c = call i64 @zen_win_scan_cmdline(i64 -1, ptr null)
  ret i64 %c
}}

define ptr @zen_rt_argv(i64 %idx) {{
entry:
  %neg = icmp slt i64 %idx, 0
  br i1 %neg, label %empty, label %scan
scan:
  %slot = alloca ptr, align 8
  store ptr @zen_rt_empty_str, ptr %slot, align 8
  %ign = call i64 @zen_win_scan_cmdline(i64 %idx, ptr %slot)
  %res = load ptr, ptr %slot, align 8
  ret ptr %res
empty:
  ret ptr @zen_rt_empty_str
}}

define ptr @zen_rt_env_get(ptr %key) {{
entry:
  %kn = icmp eq ptr %key, null
  br i1 %kn, label %empty, label %try1
try1:
  %b1 = call ptr @zen_rt_alloc(i64 4096)
  %b1n = icmp eq ptr %b1, null
  br i1 %b1n, label %empty, label %c1
c1:
  %n1 = call i32 @GetEnvironmentVariableA(ptr %key, ptr %b1, i32 4096)
  %z1 = icmp eq i32 %n1, 0
  br i1 %z1, label %f1, label %c_big
c_big:
  %big = icmp uge i32 %n1, 4096
  br i1 %big, label %try2, label %ret1
ret1:
  ret ptr %b1
try2:
  call void @zen_rt_free(ptr %b1)
  %n64 = zext i32 %n1 to i64
  %b2 = call ptr @zen_rt_alloc(i64 %n64)
  %b2n = icmp eq ptr %b2, null
  br i1 %b2n, label %empty, label %c2
c2:
  %n2 = call i32 @GetEnvironmentVariableA(ptr %key, ptr %b2, i32 %n1)
  %z2 = icmp eq i32 %n2, 0
  br i1 %z2, label %f2, label %ret2
ret2:
  ret ptr %b2
f2:
  call void @zen_rt_free(ptr %b2)
  br label %empty
f1:
  call void @zen_rt_free(ptr %b1)
  br label %empty
empty:
  ret ptr @zen_rt_empty_str
}}

define ptr @zen_rt_read_line() {{
entry:
  %h = call ptr @GetStdHandle(i32 -10)
  %hn = icmp eq ptr %h, null
  %hi = icmp eq ptr %h, inttoptr (i64 -1 to ptr)
  %hb = or i1 %hn, %hi
  br i1 %hb, label %empty, label %init
init:
  %cap = alloca i64, align 8
  %len = alloca i64, align 8
  %bp = alloca ptr, align 8
  %ch = alloca i8, align 1
  %nr = alloca i32, align 4
  store i64 128, ptr %cap, align 8
  store i64 0, ptr %len, align 8
  %ib = call ptr @zen_rt_alloc(i64 128)
  %ibn = icmp eq ptr %ib, null
  br i1 %ibn, label %empty, label %set0
set0:
  store ptr %ib, ptr %bp, align 8
  br label %rl
rl:
  store i32 0, ptr %nr, align 4
  %ok = call i32 @ReadFile(ptr %h, ptr %ch, i32 1, ptr %nr, ptr null)
  %n32 = load i32, ptr %nr, align 4
  %fail = icmp eq i32 %ok, 0
  %eof = icmp eq i32 %n32, 0
  %stop = or i1 %fail, %eof
  br i1 %stop, label %fin, label %cnl
cnl:
  %b = load i8, ptr %ch, align 1
  %inl = icmp eq i8 %b, 10
  br i1 %inl, label %fin, label %ccap
ccap:
  %cl = load i64, ptr %len, align 8
  %cc = load i64, ptr %cap, align 8
  %nd = add i64 %cl, 2
  %fl = icmp sgt i64 %nd, %cc
  br i1 %fl, label %grw, label %app
grw:
  %nc = shl i64 %cc, 1
  %nb = call ptr @zen_rt_alloc(i64 %nc)
  %nbn = icmp eq ptr %nb, null
  br i1 %nbn, label %fin, label %docp
docp:
  %ob = load ptr, ptr %bp, align 8
  call void @zen_rt_memcpy(ptr %nb, ptr %ob, i64 %cl)
  call void @zen_rt_free(ptr %ob)
  store ptr %nb, ptr %bp, align 8
  store i64 %nc, ptr %cap, align 8
  br label %app
app:
  %db = load ptr, ptr %bp, align 8
  %dp = getelementptr inbounds i8, ptr %db, i64 %cl
  store i8 %b, ptr %dp, align 1
  %nl = add i64 %cl, 1
  store i64 %nl, ptr %len, align 8
  br label %rl
fin:
  %fln = load i64, ptr %len, align 8
  %fb = load ptr, ptr %bp, align 8
  %hb2 = icmp sgt i64 %fln, 0
  br i1 %hb2, label %ccr, label %trm
ccr:
  %li = sub i64 %fln, 1
  %lp = getelementptr inbounds i8, ptr %fb, i64 %li
  %lb = load i8, ptr %lp, align 1
  %icr = icmp eq i8 %lb, 13
  br i1 %icr, label %scr, label %trm
scr:
  store i64 %li, ptr %len, align 8
  br label %trm
trm:
  %tl = load i64, ptr %len, align 8
  %tp = getelementptr inbounds i8, ptr %fb, i64 %tl
  store i8 0, ptr %tp, align 1
  ret ptr %fb
empty:
  ret ptr @zen_rt_empty_str
}}

define void @zen_rt_eprint_str(ptr %s) {{
entry:
  %h = call ptr @GetStdHandle(i32 -12)
  %len = call i64 @zen_rt_strlen(ptr %s)
  %len32 = trunc i64 %len to i32
  %wr = alloca i32, align 4
  %r1 = call i32 @WriteFile(ptr %h, ptr %s, i32 %len32, ptr %wr, ptr null)
  %r2 = call i32 @WriteFile(ptr %h, ptr @.nl, i32 1, ptr %wr, ptr null)
  ret void
}}

define void @zen_rt_eprint_i64(i64 %n) {{
entry:
  %s = call ptr @zen_rt_int_to_str(i64 %n)
  call void @zen_rt_eprint_str(ptr %s)
  call void @zen_rt_free(ptr %s)
  ret void
}}

{win_io}
"#,
        common = emit_common_vgz_helpers_ir(),
        win_io = emit_windows_io_ir()
    )
}
