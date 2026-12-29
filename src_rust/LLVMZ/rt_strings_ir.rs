use super::rt_strings_extra_ir::emit_common_strings_extra_ir;

pub(super) fn emit_common_strings_ir() -> String {
    let base = r#"define void @zen_rt_memcpy(ptr %dst, ptr %src, i64 %n) nounwind "no-builtins" {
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
"#;
    format!("{}{}", base, emit_common_strings_extra_ir())
}
