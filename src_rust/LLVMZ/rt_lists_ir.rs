pub(super) fn emit_common_lists_ir() -> &'static str {
    r#"define ptr @zen_rt_list_new(i64 %init_cap) {
entry:
  %hdr = call ptr @zen_rt_alloc(i64 24)
  %hnull = icmp eq ptr %hdr, null
  br i1 %hnull, label %fail, label %init
fail:
  ret ptr null
init:
  %small = icmp slt i64 %init_cap, 8
  %cap = select i1 %small, i64 8, i64 %init_cap
  %bytes = mul i64 %cap, 8
  %data = call ptr @zen_rt_alloc(i64 %bytes)
  store i64 0, ptr %hdr, align 8
  %p1 = getelementptr inbounds i64, ptr %hdr, i64 1
  store i64 %cap, ptr %p1, align 8
  %p2 = getelementptr inbounds i64, ptr %hdr, i64 2
  store ptr %data, ptr %p2, align 8
  ret ptr %hdr
}

define i64 @zen_rt_list_len(ptr %list) {
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %ok
ret0:
  ret i64 0
ok:
  %len = load i64, ptr %list, align 8
  ret i64 %len
}

define i64 @zen_rt_list_get(ptr %list, i64 %idx) {
entry:
  %is_null = icmp eq ptr %list, null
  %neg = icmp slt i64 %idx, 0
  %bad = or i1 %is_null, %neg
  br i1 %bad, label %ret0, label %check_len
check_len:
  %len = load i64, ptr %list, align 8
  %oob = icmp sge i64 %idx, %len
  br i1 %oob, label %ret0, label %ok
ok:
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %load_elem
load_elem:
  %ep = getelementptr inbounds i64, ptr %data, i64 %idx
  %val = load i64, ptr %ep, align 8
  ret i64 %val
ret0:
  ret i64 0
}

define i64 @zen_rt_list_set(ptr %list, i64 %idx, i64 %val) {
entry:
  %is_null = icmp eq ptr %list, null
  %neg = icmp slt i64 %idx, 0
  %bad = or i1 %is_null, %neg
  br i1 %bad, label %ret0, label %check_len
check_len:
  %len = load i64, ptr %list, align 8
  %oob = icmp sge i64 %idx, %len
  br i1 %oob, label %ret0, label %ok
ok:
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %store_elem
store_elem:
  %ep = getelementptr inbounds i64, ptr %data, i64 %idx
  store i64 %val, ptr %ep, align 8
  ret i64 1
ret0:
  ret i64 0
}

define i64 @zen_rt_list_push(ptr %list, i64 %val) {
entry:
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %load_hdr
ret0:
  ret i64 0
load_hdr:
  %len = load i64, ptr %list, align 8
  %p1 = getelementptr inbounds i64, ptr %list, i64 1
  %cap = load i64, ptr %p1, align 8
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %need_grow = icmp sge i64 %len, %cap
  br i1 %need_grow, label %grow, label %append
grow:
  %c2 = mul i64 %cap, 2
  %small = icmp slt i64 %c2, 8
  %ncap = select i1 %small, i64 8, i64 %c2
  %nbytes = mul i64 %ncap, 8
  %ndata = call ptr @zen_rt_alloc(i64 %nbytes)
  %nnull = icmp eq ptr %ndata, null
  br i1 %nnull, label %ret0, label %copy_init
copy_init:
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %copy_step, label %copy_done
copy_step:
  %sp = getelementptr inbounds i64, ptr %data, i64 %ci
  %elem = load i64, ptr %sp, align 8
  %dp = getelementptr inbounds i64, ptr %ndata, i64 %ci
  store i64 %elem, ptr %dp, align 8
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %copy_loop
copy_done:
  call void @zen_rt_free(ptr %data)
  store i64 %ncap, ptr %p1, align 8
  store ptr %ndata, ptr %p2, align 8
  br label %append
append:
  %cur_data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %cur_data, null
  br i1 %dnull, label %ret0, label %do_store
do_store:
  %slot = getelementptr inbounds i64, ptr %cur_data, i64 %len
  store i64 %val, ptr %slot, align 8
  %nlen = add i64 %len, 1
  store i64 %nlen, ptr %list, align 8
  ret i64 %nlen
}

define i64 @zen_rt_list_pop(ptr %list) {
entry:
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %check_len
ret0:
  ret i64 0
check_len:
  %len = load i64, ptr %list, align 8
  %empty = icmp sle i64 %len, 0
  br i1 %empty, label %ret0, label %pop_elem
pop_elem:
  %nlen = sub i64 %len, 1
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %load_last
load_last:
  %ep = getelementptr inbounds i64, ptr %data, i64 %nlen
  %val = load i64, ptr %ep, align 8
  store i64 %nlen, ptr %list, align 8
  ret i64 %val
}

define i64 @zen_rt_list_contains(ptr %list, i64 %val, i64 %is_str) {
entry:
  %is_null = icmp eq ptr %list, null
  br i1 %is_null, label %ret0, label %check_len
ret0:
  ret i64 0
check_len:
  %len = load i64, ptr %list, align 8
  %empty = icmp sle i64 %len, 0
  br i1 %empty, label %ret0, label %init
init:
  %p2 = getelementptr inbounds i64, ptr %list, i64 2
  %data = load ptr, ptr %p2, align 8
  %dnull = icmp eq ptr %data, null
  br i1 %dnull, label %ret0, label %loop_init
loop_init:
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %loop_cond
loop_cond:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %loop_body, label %ret0
loop_body:
  %ep = getelementptr inbounds i64, ptr %data, i64 %ci
  %elem = load i64, ptr %ep, align 8
  %str_mode = icmp ne i64 %is_str, 0
  br i1 %str_mode, label %cmp_str, label %cmp_int
cmp_str:
  %pa = inttoptr i64 %elem to ptr
  %pb = inttoptr i64 %val to ptr
  %eqs = call i64 @zen_rt_streq(ptr %pa, ptr %pb)
  %hits = icmp ne i64 %eqs, 0
  br i1 %hits, label %ret1, label %loop_next
cmp_int:
  %hiti = icmp eq i64 %elem, %val
  br i1 %hiti, label %ret1, label %loop_next
loop_next:
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %loop_cond
ret1:
  ret i64 1
}
"#
}
