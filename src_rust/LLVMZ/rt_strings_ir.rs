pub(super) fn emit_common_strings_ir() -> &'static str {
    r#"define void @zen_rt_memcpy(ptr %dst, ptr %src, i64 %n) nounwind "no-builtins" {
entry:
  %bad = icmp sle i64 %n, 0
  %same = icmp eq ptr %dst, %src
  %skip = or i1 %bad, %same
  br i1 %skip, label %done, label %calc
calc:
  %words = lshr i64 %n, 3
  %has_words = icmp sgt i64 %words, 0
  br i1 %has_words, label %word_loop, label %tail_init
word_loop:
  %wi = phi i64 [ 0, %calc ], [ %nwi, %word_loop ]
  %woff = shl i64 %wi, 3
  %ws = getelementptr inbounds i8, ptr %src, i64 %woff
  %wd = getelementptr inbounds i8, ptr %dst, i64 %woff
  %wv = load i64, ptr %ws, align 1
  store i64 %wv, ptr %wd, align 1
  %nwi = add i64 %wi, 1
  %wmore = icmp slt i64 %nwi, %words
  br i1 %wmore, label %word_loop, label %tail_init
tail_init:
  %tstart = shl i64 %words, 3
  %has_tail = icmp slt i64 %tstart, %n
  br i1 %has_tail, label %tail_loop, label %done
tail_loop:
  %ti = phi i64 [ %tstart, %tail_init ], [ %nti, %tail_loop ]
  %ts = getelementptr inbounds i8, ptr %src, i64 %ti
  %td = getelementptr inbounds i8, ptr %dst, i64 %ti
  %tv = load i8, ptr %ts, align 1
  store i8 %tv, ptr %td, align 1
  %nti = add i64 %ti, 1
  %tmore = icmp slt i64 %nti, %n
  br i1 %tmore, label %tail_loop, label %done
done:
  ret void
}

@zen_long_str_ptr = internal global ptr null
@zen_long_str_len = internal global i64 0, align 8
@zen_last_str_ptr = internal global ptr null
@zen_last_str_len = internal global i64 0, align 8

define i64 @zen_rt_strlen(ptr %s) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %ret0, label %chk_long
ret0:
  ret i64 0
chk_long:
  %lp = load ptr, ptr @zen_long_str_ptr
  %hit_long = icmp eq ptr %s, %lp
  br i1 %hit_long, label %ret_long, label %chk_last
ret_long:
  %llen = load i64, ptr @zen_long_str_len, align 8
  ret i64 %llen
chk_last:
  %sp = load ptr, ptr @zen_last_str_ptr
  %hit_last = icmp eq ptr %s, %sp
  br i1 %hit_last, label %ret_last, label %loop_init
ret_last:
  %slen = load i64, ptr @zen_last_str_len, align 8
  ret i64 %slen
loop_init:
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop
loop:
  %i = load i64, ptr %idx, align 8
  %p = getelementptr inbounds i8, ptr %s, i64 %i
  %ch = load i8, ptr %p, align 1
  %done = icmp eq i8 %ch, 0
  br i1 %done, label %finish, label %next
next:
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %loop
finish:
  %len = load i64, ptr %idx, align 8
  store ptr %s, ptr @zen_last_str_ptr
  store i64 %len, ptr @zen_last_str_len, align 8
  %is_long = icmp sge i64 %len, 256
  br i1 %is_long, label %save_long, label %done_len
save_long:
  store ptr %s, ptr @zen_long_str_ptr
  store i64 %len, ptr @zen_long_str_len, align 8
  br label %done_len
done_len:
  ret i64 %len
}

@zen_rt_empty_str = private unnamed_addr constant [1 x i8] c"\00", align 1

define internal i64 @zen_clamp(i64 %v, i64 %lo, i64 %hi) {
  %lt = icmp slt i64 %v, %lo
  %t1 = select i1 %lt, i64 %lo, i64 %v
  %gt = icmp sgt i64 %t1, %hi
  %t2 = select i1 %gt, i64 %hi, i64 %t1
  ret i64 %t2
}

define internal i64 @zen_append_uint(ptr %dst, i64 %start, i64 %val) {
entry:
  %tmp = alloca [24 x i8], align 1
  %cnt = alloca i64, align 8
  %cur = alloca i64, align 8
  store i64 0, ptr %cnt, align 8
  store i64 %val, ptr %cur, align 8
  %is_z = icmp eq i64 %val, 0
  br i1 %is_z, label %zero, label %loop
zero:
  %z_dst = getelementptr inbounds i8, ptr %dst, i64 %start
  store i8 48, ptr %z_dst, align 1
  %res_z = add i64 %start, 1
  ret i64 %res_z
loop:
  %v = load i64, ptr %cur, align 8
  %v0 = icmp eq i64 %v, 0
  br i1 %v0, label %copy_init, label %step
step:
  %rem = urem i64 %v, 10
  %div = udiv i64 %v, 10
  store i64 %div, ptr %cur, align 8
  %asc = add i64 %rem, 48
  %ch = trunc i64 %asc to i8
  %c = load i64, ptr %cnt, align 8
  %tp = getelementptr inbounds i8, ptr %tmp, i64 %c
  store i8 %ch, ptr %tp, align 1
  %nc = add i64 %c, 1
  store i64 %nc, ptr %cnt, align 8
  br label %loop
copy_init:
  %total = load i64, ptr %cnt, align 8
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %total
  br i1 %ok, label %copy_byte, label %copy_done
copy_byte:
  %rev_idx = sub i64 %total, 1
  %src_idx = sub i64 %rev_idx, %ci
  %sp = getelementptr inbounds i8, ptr %tmp, i64 %src_idx
  %b = load i8, ptr %sp, align 1
  %d_idx = add i64 %start, %ci
  %dp = getelementptr inbounds i8, ptr %dst, i64 %d_idx
  store i8 %b, ptr %dp, align 1
  %nci = add i64 %ci, 1
  store i64 %nci, ptr %i, align 8
  br label %copy_loop
copy_done:
  %end_pos = add i64 %start, %total
  ret i64 %end_pos
}

define i64 @zen_rt_streq(ptr %a, ptr %b) {
entry:
  %same = icmp eq ptr %a, %b
  br i1 %same, label %ret1, label %norm
norm:
  %a_null = icmp eq ptr %a, null
  %b_null = icmp eq ptr %b, null
  %sa = select i1 %a_null, ptr @zen_rt_empty_str, ptr %a
  %sb = select i1 %b_null, ptr @zen_rt_empty_str, ptr %b
  %idx = alloca i64, align 8
  store i64 0, ptr %idx, align 8
  br label %loop
loop:
  %i = load i64, ptr %idx, align 8
  %pa = getelementptr inbounds i8, ptr %sa, i64 %i
  %pb = getelementptr inbounds i8, ptr %sb, i64 %i
  %ca = load i8, ptr %pa, align 1
  %cb = load i8, ptr %pb, align 1
  %eq = icmp eq i8 %ca, %cb
  br i1 %eq, label %check_end, label %ret0
check_end:
  %z = icmp eq i8 %ca, 0
  br i1 %z, label %ret1, label %next
next:
  %ni = add i64 %i, 1
  store i64 %ni, ptr %idx, align 8
  br label %loop
ret0:
  ret i64 0
ret1:
  ret i64 1
}

define ptr @zen_rt_strcat(ptr %a, ptr %b) {
entry:
  %a_null = icmp eq ptr %a, null
  %b_null = icmp eq ptr %b, null
  %sa = select i1 %a_null, ptr @zen_rt_empty_str, ptr %a
  %sb = select i1 %b_null, ptr @zen_rt_empty_str, ptr %b
  %la = call i64 @zen_rt_strlen(ptr %sa)
  %lb = call i64 @zen_rt_strlen(ptr %sb)
  %tot = add i64 %la, %lb
  %tot1 = add i64 %tot, 1
  %buf = call ptr @zen_rt_alloc(i64 %tot1)
  %is_null = icmp eq ptr %buf, null
  br i1 %is_null, label %fail, label %copy_a_init
fail:
  ret ptr @zen_rt_empty_str
copy_a_init:
  %has_a = icmp sgt i64 %la, 0
  br i1 %has_a, label %copy_a_do, label %copy_b_init
copy_a_do:
  call void @zen_rt_memcpy(ptr %buf, ptr %sa, i64 %la)
  br label %copy_b_init
copy_b_init:
  %has_b = icmp sgt i64 %lb, 0
  br i1 %has_b, label %copy_b_do, label %finish
copy_b_do:
  %dpb = getelementptr inbounds i8, ptr %buf, i64 %la
  call void @zen_rt_memcpy(ptr %dpb, ptr %sb, i64 %lb)
  br label %finish
finish:
  %zp = getelementptr inbounds i8, ptr %buf, i64 %tot
  store i8 0, ptr %zp, align 1
  store ptr %buf, ptr @zen_last_str_ptr
  store i64 %tot, ptr @zen_last_str_len, align 8
  %is_long = icmp sge i64 %tot, 256
  br i1 %is_long, label %save_long, label %done
save_long:
  store ptr %buf, ptr @zen_long_str_ptr
  store i64 %tot, ptr @zen_long_str_len, align 8
  br label %done
done:
  ret ptr %buf
}

define i64 @zen_rt_char_at(ptr %s, i64 %idx) {
entry:
  %is_null = icmp eq ptr %s, null
  %neg = icmp slt i64 %idx, 0
  %bad0 = or i1 %is_null, %neg
  br i1 %bad0, label %ret0, label %check_len
check_len:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %oob = icmp sge i64 %idx, %len
  br i1 %oob, label %ret0, label %ok
ok:
  %p = getelementptr inbounds i8, ptr %s, i64 %idx
  %ch = load i8, ptr %p, align 1
  %res = zext i8 %ch to i64
  ret i64 %res
ret0:
  ret i64 0
}

define ptr @zen_rt_substr(ptr %s, i64 %start, i64 %end) {
entry:
  %is_null = icmp eq ptr %s, null
  br i1 %is_null, label %empty, label %calc
empty:
  ret ptr @zen_rt_empty_str
calc:
  %len = call i64 @zen_rt_strlen(ptr %s)
  %s0 = call i64 @zen_clamp(i64 %start, i64 0, i64 %len)
  %e0 = call i64 @zen_clamp(i64 %end, i64 %s0, i64 %len)
  %slen = sub i64 %e0, %s0
  %alloc_sz = add i64 %slen, 1
  %buf = call ptr @zen_rt_alloc(i64 %alloc_sz)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %copy_init
copy_init:
  %has_sub = icmp sgt i64 %slen, 0
  br i1 %has_sub, label %copy_do, label %done
copy_do:
  %sub_src = getelementptr inbounds i8, ptr %s, i64 %s0
  call void @zen_rt_memcpy(ptr %buf, ptr %sub_src, i64 %slen)
  br label %done
done:
  %zp = getelementptr inbounds i8, ptr %buf, i64 %slen
  store i8 0, ptr %zp, align 1
  store ptr %buf, ptr @zen_last_str_ptr
  store i64 %slen, ptr @zen_last_str_len, align 8
  %is_long = icmp sge i64 %slen, 256
  br i1 %is_long, label %save_long, label %ret_buf
save_long:
  store ptr %buf, ptr @zen_long_str_ptr
  store i64 %slen, ptr @zen_long_str_len, align 8
  br label %ret_buf
ret_buf:
  ret ptr %buf
}

define ptr @zen_rt_from_char_code(i64 %code) {
entry:
  %buf = call ptr @zen_rt_alloc(i64 2)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %ok
empty:
  ret ptr @zen_rt_empty_str
ok:
  %b = trunc i64 %code to i8
  store i8 %b, ptr %buf, align 1
  %p1 = getelementptr inbounds i8, ptr %buf, i64 1
  store i8 0, ptr %p1, align 1
  ret ptr %buf
}

define ptr @zen_rt_int_to_str(i64 %n) {
entry:
  %buf = call ptr @zen_rt_alloc(i64 32)
  %bnull = icmp eq ptr %buf, null
  br i1 %bnull, label %empty, label %check_neg
empty:
  ret ptr @zen_rt_empty_str
check_neg:
  %is_neg = icmp slt i64 %n, 0
  br i1 %is_neg, label %neg_branch, label %pos_branch
neg_branch:
  store i8 45, ptr %buf, align 1
  %abs_n = sub i64 0, %n
  %end_neg = call i64 @zen_append_uint(ptr %buf, i64 1, i64 %abs_n)
  %zp1 = getelementptr inbounds i8, ptr %buf, i64 %end_neg
  store i8 0, ptr %zp1, align 1
  ret ptr %buf
pos_branch:
  %end_pos = call i64 @zen_append_uint(ptr %buf, i64 0, i64 %n)
  %zp2 = getelementptr inbounds i8, ptr %buf, i64 %end_pos
  store i8 0, ptr %zp2, align 1
  ret ptr %buf
}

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
