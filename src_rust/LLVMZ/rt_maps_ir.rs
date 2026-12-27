pub(super) fn emit_common_maps_ir() -> &'static str {
    r#"define ptr @zen_rt_map_new(i64 %init_cap, i64 %key_is_str) {
entry:
  %hdr = call ptr @zen_rt_alloc(i64 40)
  %hnull = icmp eq ptr %hdr, null
  br i1 %hnull, label %oom, label %init
oom:
  call void @zen_rt_panic_oom()
  ret ptr null
init:
  %small = icmp slt i64 %init_cap, 8
  %cap = select i1 %small, i64 8, i64 %init_cap
  %too_big = icmp sgt i64 %cap, 134217728
  br i1 %too_big, label %ovf, label %alloc_bufs
ovf:
  call void @zen_rt_free(ptr %hdr)
  call void @zen_rt_panic_overflow()
  ret ptr null
alloc_bufs:
  %bytes = mul i64 %cap, 8
  %keys = call ptr @zen_rt_alloc(i64 %bytes)
  %vals = call ptr @zen_rt_alloc(i64 %bytes)
  %knull = icmp eq ptr %keys, null
  %vnull = icmp eq ptr %vals, null
  %bad_alloc = or i1 %knull, %vnull
  br i1 %bad_alloc, label %buf_oom, label %store_hdr
buf_oom:
  call void @zen_rt_free(ptr %keys)
  call void @zen_rt_free(ptr %vals)
  call void @zen_rt_free(ptr %hdr)
  call void @zen_rt_panic_oom()
  ret ptr null
store_hdr:
  store i64 0, ptr %hdr, align 8
  %p1 = getelementptr inbounds i64, ptr %hdr, i64 1
  store i64 %cap, ptr %p1, align 8
  %p2 = getelementptr inbounds i64, ptr %hdr, i64 2
  store ptr %keys, ptr %p2, align 8
  %p3 = getelementptr inbounds i64, ptr %hdr, i64 3
  store ptr %vals, ptr %p3, align 8
  %p4 = getelementptr inbounds i64, ptr %hdr, i64 4
  store i64 %key_is_str, ptr %p4, align 8
  ret ptr %hdr
}

define i64 @zen_rt_map_len(ptr %map) {
entry:
  %is_null = icmp eq ptr %map, null
  br i1 %is_null, label %ret0, label %ok
ret0:
  ret i64 0
ok:
  %len = load i64, ptr %map, align 8
  ret i64 %len
}

define i64 @zen_rt_map_find_idx(ptr %map, i64 %key) {
entry:
  %is_null = icmp eq ptr %map, null
  br i1 %is_null, label %not_found, label %check_len
not_found:
  ret i64 -1
check_len:
  %len = load i64, ptr %map, align 8
  %empty = icmp sle i64 %len, 0
  br i1 %empty, label %not_found, label %load_ptrs
load_ptrs:
  %p2 = getelementptr inbounds i64, ptr %map, i64 2
  %keys = load ptr, ptr %p2, align 8
  %knull = icmp eq ptr %keys, null
  br i1 %knull, label %not_found, label %loop_init
loop_init:
  %p4 = getelementptr inbounds i64, ptr %map, i64 4
  %key_is_str = load i64, ptr %p4, align 8
  %str_mode = icmp ne i64 %key_is_str, 0
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %loop_cond
loop_cond:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %loop_body, label %not_found
loop_body:
  %kp = getelementptr inbounds i64, ptr %keys, i64 %ci
  %k_cur = load i64, ptr %kp, align 8
  br i1 %str_mode, label %cmp_str, label %cmp_int
cmp_str:
  %pa = inttoptr i64 %k_cur to ptr
  %pb = inttoptr i64 %key to ptr
  %eqs = call i64 @zen_rt_streq(ptr %pa, ptr %pb)
  %hits = icmp ne i64 %eqs, 0
  br i1 %hits, label %found, label %loop_next
cmp_int:
  %hiti = icmp eq i64 %k_cur, %key
  br i1 %hiti, label %found, label %loop_next
loop_next:
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %loop_cond
found:
  ret i64 %ci
}

define i64 @zen_rt_map_has(ptr %map, i64 %key) {
entry:
  %idx = call i64 @zen_rt_map_find_idx(ptr %map, i64 %key)
  %ok = icmp sge i64 %idx, 0
  %res = zext i1 %ok to i64
  ret i64 %res
}

define i64 @zen_rt_map_get(ptr %map, i64 %key) {
entry:
  %idx = call i64 @zen_rt_map_find_idx(ptr %map, i64 %key)
  %bad = icmp slt i64 %idx, 0
  br i1 %bad, label %ret0, label %ok
ret0:
  ret i64 0
ok:
  %p3 = getelementptr inbounds i64, ptr %map, i64 3
  %vals = load ptr, ptr %p3, align 8
  %vnull = icmp eq ptr %vals, null
  br i1 %vnull, label %ret0, label %load_v
load_v:
  %vp = getelementptr inbounds i64, ptr %vals, i64 %idx
  %val = load i64, ptr %vp, align 8
  ret i64 %val
}

define i64 @zen_rt_map_get_or(ptr %map, i64 %key, i64 %def_val) {
entry:
  %idx = call i64 @zen_rt_map_find_idx(ptr %map, i64 %key)
  %bad = icmp slt i64 %idx, 0
  br i1 %bad, label %ret_def, label %ok
ret_def:
  ret i64 %def_val
ok:
  %p3 = getelementptr inbounds i64, ptr %map, i64 3
  %vals = load ptr, ptr %p3, align 8
  %vnull = icmp eq ptr %vals, null
  br i1 %vnull, label %ret_def, label %load_v
load_v:
  %vp = getelementptr inbounds i64, ptr %vals, i64 %idx
  %val = load i64, ptr %vp, align 8
  ret i64 %val
}

define i64 @zen_rt_map_set(ptr %map, i64 %key, i64 %val) {
entry:
  %is_null = icmp eq ptr %map, null
  br i1 %is_null, label %ret0, label %find
ret0:
  ret i64 0
find:
  %idx = call i64 @zen_rt_map_find_idx(ptr %map, i64 %key)
  %found = icmp sge i64 %idx, 0
  br i1 %found, label %update, label %insert_check
update:
  %p3u = getelementptr inbounds i64, ptr %map, i64 3
  %valsu = load ptr, ptr %p3u, align 8
  %vpu = getelementptr inbounds i64, ptr %valsu, i64 %idx
  store i64 %val, ptr %vpu, align 8
  %lenu = load i64, ptr %map, align 8
  ret i64 %lenu
insert_check:
  %len = load i64, ptr %map, align 8
  %p1 = getelementptr inbounds i64, ptr %map, i64 1
  %cap = load i64, ptr %p1, align 8
  %p2 = getelementptr inbounds i64, ptr %map, i64 2
  %keys = load ptr, ptr %p2, align 8
  %p3 = getelementptr inbounds i64, ptr %map, i64 3
  %vals = load ptr, ptr %p3, align 8
  %need_grow = icmp sge i64 %len, %cap
  br i1 %need_grow, label %grow, label %append
grow:
  %too_big_cur = icmp sgt i64 %cap, 67108864
  br i1 %too_big_cur, label %ovf, label %grow_alloc
ovf:
  call void @zen_rt_panic_overflow()
  ret i64 0
grow_alloc:
  %c2 = mul i64 %cap, 2
  %small = icmp slt i64 %c2, 8
  %ncap = select i1 %small, i64 8, i64 %c2
  %nbytes = mul i64 %ncap, 8
  %nkeys = call ptr @zen_rt_alloc(i64 %nbytes)
  %nvals = call ptr @zen_rt_alloc(i64 %nbytes)
  %knull = icmp eq ptr %nkeys, null
  %vnull = icmp eq ptr %nvals, null
  %bad_alloc = or i1 %knull, %vnull
  br i1 %bad_alloc, label %grow_oom, label %copy_init
grow_oom:
  call void @zen_rt_free(ptr %nkeys)
  call void @zen_rt_free(ptr %nvals)
  call void @zen_rt_panic_oom()
  ret i64 0
copy_init:
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %copy_loop
copy_loop:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %copy_step, label %copy_done
copy_step:
  %skp = getelementptr inbounds i64, ptr %keys, i64 %ci
  %sk = load i64, ptr %skp, align 8
  %dkp = getelementptr inbounds i64, ptr %nkeys, i64 %ci
  store i64 %sk, ptr %dkp, align 8
  %svp = getelementptr inbounds i64, ptr %vals, i64 %ci
  %sv = load i64, ptr %svp, align 8
  %dvp = getelementptr inbounds i64, ptr %nvals, i64 %ci
  store i64 %sv, ptr %dvp, align 8
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %copy_loop
copy_done:
  call void @zen_rt_free(ptr %keys)
  call void @zen_rt_free(ptr %vals)
  store i64 %ncap, ptr %p1, align 8
  store ptr %nkeys, ptr %p2, align 8
  store ptr %nvals, ptr %p3, align 8
  br label %append
append:
  %cur_keys = load ptr, ptr %p2, align 8
  %cur_vals = load ptr, ptr %p3, align 8
  %kslot = getelementptr inbounds i64, ptr %cur_keys, i64 %len
  store i64 %key, ptr %kslot, align 8
  %vslot = getelementptr inbounds i64, ptr %cur_vals, i64 %len
  store i64 %val, ptr %vslot, align 8
  %nlen = add i64 %len, 1
  store i64 %nlen, ptr %map, align 8
  ret i64 %nlen
}

define i64 @zen_rt_map_remove(ptr %map, i64 %key) {
entry:
  %idx = call i64 @zen_rt_map_find_idx(ptr %map, i64 %key)
  %bad = icmp slt i64 %idx, 0
  br i1 %bad, label %ret0, label %shift_init
ret0:
  ret i64 0
shift_init:
  %len = load i64, ptr %map, align 8
  %last = sub i64 %len, 1
  %p2 = getelementptr inbounds i64, ptr %map, i64 2
  %keys = load ptr, ptr %p2, align 8
  %p3 = getelementptr inbounds i64, ptr %map, i64 3
  %vals = load ptr, ptr %p3, align 8
  %j = alloca i64, align 8
  store i64 %idx, ptr %j, align 8
  br label %shift_loop
shift_loop:
  %cj = load i64, ptr %j, align 8
  %ok = icmp slt i64 %cj, %last
  br i1 %ok, label %shift_step, label %shift_done
shift_step:
  %nj = add i64 %cj, 1
  %skp = getelementptr inbounds i64, ptr %keys, i64 %nj
  %sk = load i64, ptr %skp, align 8
  %dkp = getelementptr inbounds i64, ptr %keys, i64 %cj
  store i64 %sk, ptr %dkp, align 8
  %svp = getelementptr inbounds i64, ptr %vals, i64 %nj
  %sv = load i64, ptr %svp, align 8
  %dvp = getelementptr inbounds i64, ptr %vals, i64 %cj
  store i64 %sv, ptr %dvp, align 8
  store i64 %nj, ptr %j, align 8
  br label %shift_loop
shift_done:
  store i64 %last, ptr %map, align 8
  ret i64 1
}

define ptr @zen_rt_map_keys(ptr %map) {
entry:
  %is_null = icmp eq ptr %map, null
  br i1 %is_null, label %empty_ret, label %build
empty_ret:
  %el = call ptr @zen_rt_list_new(i64 8)
  ret ptr %el
build:
  %len = load i64, ptr %map, align 8
  %out = call ptr @zen_rt_list_new(i64 %len)
  %p2 = getelementptr inbounds i64, ptr %map, i64 2
  %keys = load ptr, ptr %p2, align 8
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %loop_cond
loop_cond:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %loop_step, label %done
loop_step:
  %kp = getelementptr inbounds i64, ptr %keys, i64 %ci
  %kv = load i64, ptr %kp, align 8
  %ign = call i64 @zen_rt_list_push(ptr %out, i64 %kv)
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %loop_cond
done:
  ret ptr %out
}

define ptr @zen_rt_map_values(ptr %map) {
entry:
  %is_null = icmp eq ptr %map, null
  br i1 %is_null, label %empty_ret, label %build
empty_ret:
  %el = call ptr @zen_rt_list_new(i64 8)
  ret ptr %el
build:
  %len = load i64, ptr %map, align 8
  %out = call ptr @zen_rt_list_new(i64 %len)
  %p3 = getelementptr inbounds i64, ptr %map, i64 3
  %vals = load ptr, ptr %p3, align 8
  %i = alloca i64, align 8
  store i64 0, ptr %i, align 8
  br label %loop_cond
loop_cond:
  %ci = load i64, ptr %i, align 8
  %ok = icmp slt i64 %ci, %len
  br i1 %ok, label %loop_step, label %done
loop_step:
  %vp = getelementptr inbounds i64, ptr %vals, i64 %ci
  %vv = load i64, ptr %vp, align 8
  %ign = call i64 @zen_rt_list_push(ptr %out, i64 %vv)
  %ni = add i64 %ci, 1
  store i64 %ni, ptr %i, align 8
  br label %loop_cond
done:
  ret ptr %out
}
"#
}
