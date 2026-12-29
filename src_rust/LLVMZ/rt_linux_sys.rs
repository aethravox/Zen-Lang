pub(super) fn emit_linux_x64_sys_ir() -> &'static str {
    r#"
define i64 @zen_rt_run_cmd(ptr %cmd) {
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
}

define ptr @zen_rt_env_get(ptr %key) {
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
}

define ptr @zen_rt_read_line() {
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
}

define void @zen_rt_eprint_str(ptr %s) {
entry:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %w1 = call i64 @zen_rt_sys_write(i64 2, ptr %s, i64 %len)
  %w2 = call i64 @zen_rt_sys_write(i64 2, ptr @.nl, i64 1)
  ret void
}

define void @zen_rt_eprint_i64(i64 %n) {
entry:
  %s = call ptr @zen_rt_int_to_str(i64 %n)
  call void @zen_rt_eprint_str(ptr %s)
  call void @zen_rt_free(ptr %s)
  ret void
}

define void @_start() #0 {
  call void asm sideeffect "movq (%rsp), %rdi\0Aleaq 8(%rsp), %rsi\0Aandq $$-16, %rsp\0Acall zen_rt_init_args\0Acall main\0Amovq %rax, %rdi\0Amovq $$60, %rax\0Asyscall", ""()
  unreachable
}

attributes #0 = { naked }
"#
}
