pub(super) fn emit_common_strings_extra_ir() -> &'static str {
    r#"
define i64 @zen_rt_parse_int(ptr %s) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %ret0, label %init
ret0:
  ret i64 0
init:
  %idx = alloca i64, align 8
  %neg = alloca i64, align 8
  %acc = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  store i64 0, ptr %neg, align 8
  store i64 0, ptr %acc, align 8
  br label %skip_ws
skip_ws:
  %i0 = load i64, ptr %idx, align 8
  %p0 = getelementptr inbounds i8, ptr %s, i64 %i0
  %c0 = load i8, ptr %p0, align 1
  %is_sp = icmp eq i8 %c0, 32
  %is_tab = icmp eq i8 %c0, 9
  %is_nl = icmp eq i8 %c0, 10
  %is_cr = icmp eq i8 %c0, 13
  %w1 = or i1 %is_sp, %is_tab
  %w2 = or i1 %is_nl, %is_cr
  %is_ws = or i1 %w1, %w2
  br i1 %is_ws, label %ws_next, label %check_sign
ws_next:
  %ni0 = add i64 %i0, 1
  store i64 %ni0, ptr %idx, align 8
  br label %skip_ws
check_sign:
  %i1 = load i64, ptr %idx, align 8
  %p1 = getelementptr inbounds i8, ptr %s, i64 %i1
  %c1 = load i8, ptr %p1, align 1
  %is_minus = icmp eq i8 %c1, 45
  br i1 %is_minus, label %set_neg, label %check_plus
set_neg:
  store i64 1, ptr %neg, align 8
  %ni1 = add i64 %i1, 1
  store i64 %ni1, ptr %idx, align 8
  br label %digits
check_plus:
  %is_plus = icmp eq i8 %c1, 43
  br i1 %is_plus, label %skip_plus, label %digits
skip_plus:
  %ni2 = add i64 %i1, 1
  store i64 %ni2, ptr %idx, align 8
  br label %digits
digits:
  %i2 = load i64, ptr %idx, align 8
  %p2 = getelementptr inbounds i8, ptr %s, i64 %i2
  %c2 = load i8, ptr %p2, align 1
  %ge0 = icmp sge i8 %c2, 48
  %le9 = icmp sle i8 %c2, 57
  %is_dig = and i1 %ge0, %le9
  br i1 %is_dig, label %digit_step, label %done
digit_step:
  %d8 = sub i8 %c2, 48
  %d = zext i8 %d8 to i64
  %cur = load i64, ptr %acc, align 8
  %mul10 = mul i64 %cur, 10
  %next_acc = add i64 %mul10, %d
  store i64 %next_acc, ptr %acc, align 8
  %ni3 = add i64 %i2, 1
  store i64 %ni3, ptr %idx, align 8
  br label %digits
done:
  %res = load i64, ptr %acc, align 8
  %was_neg = load i64, ptr %neg, align 8
  %is_n = icmp ne i64 %was_neg, 0
  %neg_res = sub i64 0, %res
  %final = select i1 %is_n, i64 %neg_res, i64 %res
  ret i64 %final
}

define i64 @zen_rt_str_find(ptr %hay, ptr %needle, i64 %start) {
entry:
  %hnull = icmp eq ptr %hay, null
  %nnull = icmp eq ptr %needle, null
  %bad = or i1 %hnull, %nnull
  br i1 %bad, label %not_found, label %lens
lens:
  %hlen = call i64 @zen_rt_strlen(ptr %hay)
  %nlen = call i64 @zen_rt_strlen(ptr %needle)
  %s_neg = icmp slt i64 %start, 0
  %s0 = select i1 %s_neg, i64 0, i64 %start
  %n_empty = icmp eq i64 %nlen, 0
  br i1 %n_empty, label %empty_needle, label %check_bounds
empty_needle:
  %in_range = icmp sle i64 %s0, %hlen
  br i1 %in_range, label %ret_s0, label %not_found
ret_s0:
  ret i64 %s0
check_bounds:
  %s_gt = icmp sgt i64 %s0, %hlen
  br i1 %s_gt, label %not_found, label %check_rem
check_rem:
  %rem = sub i64 %hlen, %s0
  %too_long = icmp sgt i64 %nlen, %rem
  br i1 %too_long, label %not_found, label %search_init
search_init:
  %limit = sub i64 %hlen, %nlen
  %i = alloca i64, align 8
  %j = alloca i64, align 8
  store i64 %s0, ptr %i, align 8
  br label %outer_loop
outer_loop:
  %ci = load i64, ptr %i, align 8
  %i_ok = icmp sle i64 %ci, %limit
  br i1 %i_ok, label %inner_init, label %not_found
inner_init:
  store i64 0, ptr %j, align 8
  br label %inner_loop
inner_loop:
  %cj = load i64, ptr %j, align 8
  %j_done = icmp sge i64 %cj, %nlen
  br i1 %j_done, label %found, label %cmp_byte
cmp_byte:
  %hoff = add i64 %ci, %cj
  %hp = getelementptr inbounds i8, ptr %hay, i64 %hoff
  %np = getelementptr inbounds i8, ptr %needle, i64 %cj
  %hb = load i8, ptr %hp, align 1
  %nb = load i8, ptr %np, align 1
  %same = icmp eq i8 %hb, %nb
  br i1 %same, label %inner_next, label %outer_next
inner_next:
  %nj = add i64 %cj, 1
  store i64 %nj, ptr %j, align 8
  br label %inner_loop
outer_next:
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %outer_loop
found:
  ret i64 %ci
not_found:
  ret i64 -1
}

define ptr @zen_rt_str_join(ptr %list) {
entry:
  %i = alloca i64, align 8
  %tot = alloca i64, align 8
  %pos = alloca i64, align 8
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %empty, label %check_len
empty:
  ret ptr @zen_rt_empty_str
check_len:
  %len = load i64, ptr %list, align 8
  %is_empty = icmp sle i64 %len, 0
  br i1 %is_empty, label %empty, label %load_data
load_data:
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %empty, label %sum_init
sum_init:
  store i64 0, ptr %i, align 8
  store i64 0, ptr %tot, align 8
  br label %sum_loop
sum_loop:
  %si = load i64, ptr %i, align 8
  %sok = icmp slt i64 %si, %len
  br i1 %sok, label %sum_step, label %alloc_buf
sum_step:
  %sep = getelementptr inbounds i64, ptr %data, i64 %si
  %sraw = load i64, ptr %sep, align 8
  %sptr = inttoptr i64 %sraw to ptr
  %sn = icmp eq ptr %sptr, null
  br i1 %sn, label %sum_next, label %sum_chk0
sum_chk0:
  %sch0 = load i8, ptr %sptr, align 1
  %sz0 = icmp eq i8 %sch0, 0
  br i1 %sz0, label %sum_next, label %sum_add
sum_add:
  %slen = call i64 @zen_rt_strlen(ptr %sptr)
  %curt = load i64, ptr %tot, align 8
  %ntot = add i64 %curt, %slen
  store i64 %ntot, ptr %tot, align 8
  br label %sum_next
sum_next:
  %nsi = add i64 %si, 1
  store i64 %nsi, ptr %i, align 8
  br label %sum_loop
alloc_buf:
  %total = load i64, ptr %tot, align 8
  %alloc_sz = add i64 %total, 1
  %buf = call ptr @zen_rt_alloc(i64 %alloc_sz)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %copy_init
copy_init:
  store i64 0, ptr %i, align 8
  store i64 0, ptr %pos, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %cok = icmp slt i64 %ci, %len
  br i1 %cok, label %copy_step, label %finish
copy_step:
  %cep = getelementptr inbounds i64, ptr %data, i64 %ci
  %craw = load i64, ptr %cep, align 8
  %cptr = inttoptr i64 %craw to ptr
  %cn = icmp eq ptr %cptr, null
  br i1 %cn, label %copy_next, label %copy_chk0
copy_chk0:
  %cch0 = load i8, ptr %cptr, align 1
  %cz0 = icmp eq i8 %cch0, 0
  br i1 %cz0, label %copy_next, label %copy_add
copy_add:
  %clen = call i64 @zen_rt_strlen(ptr %cptr)
  %cpos = load i64, ptr %pos, align 8
  %dst = getelementptr inbounds i8, ptr %buf, i64 %cpos
  call void @zen_rt_memcpy(ptr %dst, ptr %cptr, i64 %clen)
  %npos = add i64 %cpos, %clen
  store i64 %npos, ptr %pos, align 8
  br label %copy_next
copy_next:
  %nci = add i64 %ci, 1
  store i64 %nci, ptr %i, align 8
  br label %copy_loop
finish:
  %zp = getelementptr inbounds i8, ptr %buf, i64 %total
  store i8 0, ptr %zp, align 1
  store ptr %buf, ptr @zen_last_str_ptr
  store i64 %total, ptr @zen_last_str_len, align 8
  %is_long = icmp sge i64 %total, 256
  br i1 %is_long, label %save_long, label %done
save_long:
  store ptr %buf, ptr @zen_long_str_ptr
  store i64 %total, ptr @zen_long_str_len, align 8
  br label %done
done:
  ret ptr %buf
}
"#
}
