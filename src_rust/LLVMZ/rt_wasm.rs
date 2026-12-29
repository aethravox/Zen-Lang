use super::vgz_ir::emit_common_vgz_helpers_ir;

pub(super) fn emit_wasm_nostd_rt_ir(triple: &str) -> String {
    let mut s = String::with_capacity(18000);
    s.push_str(&format!(
        "; Zen Lang WASI Runtime (wasm32-unknown-unknown + VGZ Framebuffer)\ntarget triple = \"{}\"\n\n",
        triple
    ));
    s.push_str(concat!(
        "declare i32 @wasi_fd_write(i32, ptr, i32, ptr) #1\n",
        "declare i32 @wasi_fd_read(i32, ptr, i32, ptr) #2\n",
        "declare i32 @wasi_clock_time_get(i32, i64, ptr) #3\n",
        "declare void @wasi_proc_exit(i32) #4\n",
        "declare i32 @wasi_args_sizes_get(ptr, ptr) #5\n",
        "declare i32 @wasi_args_get(ptr, ptr) #6\n",
        "declare i32 @wasi_sched_yield() #7\n\n",
        "attributes #1 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"fd_write\" }\n",
        "attributes #2 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"fd_read\" }\n",
        "attributes #3 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"clock_time_get\" }\n",
        "attributes #4 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"proc_exit\" }\n",
        "attributes #5 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"args_sizes_get\" }\n",
        "attributes #6 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"args_get\" }\n",
        "attributes #7 = { \"wasm-import-module\"=\"wasi_snapshot_preview1\" \"wasm-import-name\"=\"sched_yield\" }\n\n",
        "%struct.WasiIov = type { ptr, i32 }\n",
        "@.zen_w_nl = private unnamed_addr constant [1 x i8] c\"\\0A\", align 1\n",
        "@zen_heap = internal global [2097152 x i8] zeroinitializer, align 16\n",
        "@zen_heap_off = internal global i64 0, align 8\n",
        "@zen_free_lists = internal global [13 x ptr] zeroinitializer, align 4\n",
        "@vgz_fb_ptr = internal global ptr null, align 4\n",
        "@vgz_fb_w = internal global i64 0, align 8\n",
        "@vgz_fb_h = internal global i64 0, align 8\n",
        "@zen_last_print = internal global i64 0, align 8\n\n",
        "define ptr @zen_rt_alloc(i64 %size) {\nentry:\n  %ts = icmp slt i64 %size, 1\n  %ss = select i1 %ts, i64 1, i64 %size\n  %lg = icmp sgt i64 %ss, 65536\n  br i1 %lg, label %blg, label %cl\ncl:\n  %cls = phi i64 [ 0, %entry ], [ %cln, %cs ]\n  %blk = phi i64 [ 16, %entry ], [ %bln, %cs ]\n  %fit = icmp sge i64 %blk, %ss\n  br i1 %fit, label %fl, label %cs\ncs:\n  %cln = add i64 %cls, 1\n  %bln = shl i64 %blk, 1\n  br label %cl\nfl:\n  %tag = sub i64 -1, %cls\n  %fls = getelementptr inbounds [13 x ptr], ptr @zen_free_lists, i64 0, i64 %cls\n  %hd = load ptr, ptr %fls, align 4\n  %hf = icmp ne ptr %hd, null\n  br i1 %hf, label %fp, label %bs\nfp:\n  %np = getelementptr inbounds i8, ptr %hd, i64 8\n  %fn = load ptr, ptr %np, align 4\n  store ptr %fn, ptr %fls, align 4\n  store i64 %tag, ptr %hd, align 8\n  %fu = getelementptr inbounds i8, ptr %hd, i64 16\n  ret ptr %fu\nbs:\n  %cur = load i64, ptr @zen_heap_off, align 8\n  %nd = add i64 %blk, 16\n  %nx = add i64 %cur, %nd\n  %ob = icmp sgt i64 %nx, 2097152\n  br i1 %ob, label %fail, label %so\nso:\n  store i64 %nx, ptr @zen_heap_off, align 8\n  %bas = getelementptr inbounds i8, ptr @zen_heap, i64 %cur\n  store i64 %tag, ptr %bas, align 8\n  %usr = getelementptr inbounds i8, ptr %bas, i64 16\n  ret ptr %usr\nblg:\n  %lc = load i64, ptr @zen_heap_off, align 8\n  %sa = add i64 %ss, 15\n  %mk = and i64 %sa, -16\n  %ln = add i64 %mk, 16\n  %lx = add i64 %lc, %ln\n  %lo = icmp sgt i64 %lx, 2097152\n  br i1 %lo, label %fail, label %lko\nlko:\n  store i64 %lx, ptr @zen_heap_off, align 8\n  %lb = getelementptr inbounds i8, ptr @zen_heap, i64 %lc\n  store i64 -200, ptr %lb, align 8\n  %lu = getelementptr inbounds i8, ptr %lb, i64 16\n  ret ptr %lu\nfail:\n  ret ptr null\n}\n\n",
        "define void @zen_rt_free(ptr %p) {\n  %n = icmp eq ptr %p, null\n  br i1 %n, label %done, label %c1\nc1:\n  %clp = load ptr, ptr @zen_long_str_ptr\n  %ml = icmp eq ptr %p, %clp\n  br i1 %ml, label %s1, label %c2\ns1:\n  store ptr null, ptr @zen_long_str_ptr\n  br label %c2\nc2:\n  %csp = load ptr, ptr @zen_last_str_ptr\n  %mla = icmp eq ptr %p, %csp\n  br i1 %mla, label %s2, label %ch\ns2:\n  store ptr null, ptr @zen_last_str_ptr\n  br label %ch\nch:\n  %bas = getelementptr inbounds i8, ptr %p, i64 -16\n  %tag = load i64, ptr %bas, align 8\n  %g13 = icmp sge i64 %tag, -13\n  %l1 = icmp sle i64 %tag, -1\n  %vc = and i1 %g13, %l1\n  br i1 %vc, label %flp, label %done\nflp:\n  %cls = sub i64 -1, %tag\n  %fls = getelementptr inbounds [13 x ptr], ptr @zen_free_lists, i64 0, i64 %cls\n  %oh = load ptr, ptr %fls, align 4\n  store i64 -100, ptr %bas, align 8\n  %np = getelementptr inbounds i8, ptr %bas, i64 8\n  store ptr %oh, ptr %np, align 4\n  store ptr %bas, ptr %fls, align 4\n  br label %done\ndone:\n  ret void\n}\n\n",
    ));
    s.push_str(&emit_common_vgz_helpers_ir());
    s.push_str(concat!(
        "\ndefine internal void @zen_wasi_write_line(i32 %fd, ptr %s, i64 %len) {\n",
        "  %iov = alloca [2 x %struct.WasiIov], align 4\n  %nw = alloca i32, align 4\n",
        "  %p0 = getelementptr inbounds %struct.WasiIov, ptr %iov, i32 0, i32 0\n  %l0 = getelementptr inbounds %struct.WasiIov, ptr %iov, i32 0, i32 1\n",
        "  store ptr %s, ptr %p0, align 4\n  %len32 = trunc i64 %len to i32\n  store i32 %len32, ptr %l0, align 4\n",
        "  %i1 = getelementptr inbounds %struct.WasiIov, ptr %iov, i32 1\n  %p1 = getelementptr inbounds %struct.WasiIov, ptr %i1, i32 0, i32 0\n  %l1 = getelementptr inbounds %struct.WasiIov, ptr %i1, i32 0, i32 1\n",
        "  store ptr @.zen_w_nl, ptr %p1, align 4\n  store i32 1, ptr %l1, align 4\n",
        "  %r = call i32 @wasi_fd_write(i32 %fd, ptr %iov, i32 2, ptr %nw)\n  ret void\n}\n\n",
        "define void @zen_rt_print_str(ptr %s) {\n  %ln = call i64 @zen_rt_strlen(ptr %s)\n  store i64 %ln, ptr @zen_last_print, align 8\n  call void @zen_wasi_write_line(i32 1, ptr %s, i64 %ln)\n  ret void\n}\n",
        "define void @zen_rt_print_i64(i64 %n) {\n  store i64 %n, ptr @zen_last_print, align 8\n  %s = call ptr @zen_rt_int_to_str(i64 %n)\n  %ln = call i64 @zen_rt_strlen(ptr %s)\n  call void @zen_wasi_write_line(i32 1, ptr %s, i64 %ln)\n  call void @zen_rt_free(ptr %s)\n  ret void\n}\n",
        "define void @zen_rt_eprint_str(ptr %s) {\n  %ln = call i64 @zen_rt_strlen(ptr %s)\n  call void @zen_wasi_write_line(i32 2, ptr %s, i64 %ln)\n  ret void\n}\n",
        "define void @zen_rt_eprint_i64(i64 %n) {\n  %s = call ptr @zen_rt_int_to_str(i64 %n)\n  %ln = call i64 @zen_rt_strlen(ptr %s)\n  call void @zen_wasi_write_line(i32 2, ptr %s, i64 %ln)\n  call void @zen_rt_free(ptr %s)\n  ret void\n}\n\n",
        "define i64 @zen_rt_exit(i64 %code) {\n  %c32 = trunc i64 %code to i32\n  call void @wasi_proc_exit(i32 %c32)\n  ret i64 %code\n}\n",
        "define i64 @zen_rt_time_ms() {\n  %t = alloca i64, align 8\n  store i64 0, ptr %t, align 8\n  %r = call i32 @wasi_clock_time_get(i32 0, i64 1000, ptr %t)\n  %ns = load i64, ptr %t, align 8\n  %ms = udiv i64 %ns, 1000000\n  ret i64 %ms\n}\n\n",
        "define i64 @zen_rt_argc() {\n  %c = alloca i32, align 4\n  %sz = alloca i32, align 4\n  store i32 0, ptr %c, align 4\n  %r = call i32 @wasi_args_sizes_get(ptr %c, ptr %sz)\n  %cv = load i32, ptr %c, align 4\n  %c64 = zext i32 %cv to i64\n  ret i64 %c64\n}\n",
        "define ptr @zen_rt_argv(i64 %idx) {\nentry:\n  %c = alloca i32, align 4\n  %sz = alloca i32, align 4\n  %r0 = call i32 @wasi_args_sizes_get(ptr %c, ptr %sz)\n  %cv = load i32, ptr %c, align 4\n  %c64 = zext i32 %cv to i64\n  %neg = icmp slt i64 %idx, 0\n  %oob = icmp sge i64 %idx, %c64\n  %bad = or i1 %neg, %oob\n  br i1 %bad, label %em, label %alloc\nalloc:\n  %asz = mul i64 %c64, 4\n  %av = call ptr @zen_rt_alloc(i64 %asz)\n  %szv = load i32, ptr %sz, align 4\n  %bsz = zext i32 %szv to i64\n  %bv = call ptr @zen_rt_alloc(i64 %bsz)\n  %r1 = call i32 @wasi_args_get(ptr %av, ptr %bv)\n  %pp = getelementptr inbounds ptr, ptr %av, i64 %idx\n  %sp = load ptr, ptr %pp, align 4\n  %ln = call i64 @zen_rt_strlen(ptr %sp)\n  %csz = add i64 %ln, 1\n  %out = call ptr @zen_rt_alloc(i64 %csz)\n  call void @zen_rt_memcpy(ptr %out, ptr %sp, i64 %csz)\n  call void @zen_rt_free(ptr %bv)\n  call void @zen_rt_free(ptr %av)\n  ret ptr %out\nem:\n  ret ptr @zen_rt_empty_str\n}\n\n",
        "define ptr @zen_rt_read_line() {\nentry:\n  %cap = alloca i64, align 8\n  %len = alloca i64, align 8\n  %bp = alloca ptr, align 4\n  %ch = alloca i8, align 1\n  %iov = alloca %struct.WasiIov, align 4\n  %nr = alloca i32, align 4\n  store i64 128, ptr %cap, align 8\n  store i64 0, ptr %len, align 8\n  %ib = call ptr @zen_rt_alloc(i64 128)\n  store ptr %ib, ptr %bp, align 4\n  br label %rl\nrl:\n  %ip = getelementptr inbounds %struct.WasiIov, ptr %iov, i32 0, i32 0\n  %il = getelementptr inbounds %struct.WasiIov, ptr %iov, i32 0, i32 1\n  store ptr %ch, ptr %ip, align 4\n  store i32 1, ptr %il, align 4\n  store i32 0, ptr %nr, align 4\n  %r = call i32 @wasi_fd_read(i32 0, ptr %iov, i32 1, ptr %nr)\n  %n32 = load i32, ptr %nr, align 4\n  %eof = icmp eq i32 %n32, 0\n  br i1 %eof, label %fin, label %cnl\ncnl:\n  %b = load i8, ptr %ch, align 1\n  %inl = icmp eq i8 %b, 10\n  br i1 %inl, label %fin, label %cc\ncc:\n  %cl = load i64, ptr %len, align 8\n  %cp = load i64, ptr %cap, align 8\n  %nd = add i64 %cl, 2\n  %fl = icmp sgt i64 %nd, %cp\n  br i1 %fl, label %gw, label %ap\ngw:\n  %nc = shl i64 %cp, 1\n  %nb = call ptr @zen_rt_alloc(i64 %nc)\n  %ob = load ptr, ptr %bp, align 4\n  call void @zen_rt_memcpy(ptr %nb, ptr %ob, i64 %cl)\n  call void @zen_rt_free(ptr %ob)\n  store ptr %nb, ptr %bp, align 4\n  store i64 %nc, ptr %cap, align 8\n  br label %ap\nap:\n  %db = load ptr, ptr %bp, align 4\n  %dp = getelementptr inbounds i8, ptr %db, i64 %cl\n  store i8 %b, ptr %dp, align 1\n  %nl = add i64 %cl, 1\n  store i64 %nl, ptr %len, align 8\n  br label %rl\nfin:\n  %fln = load i64, ptr %len, align 8\n  %fb = load ptr, ptr %bp, align 4\n  %tp = getelementptr inbounds i8, ptr %fb, i64 %fln\n  store i8 0, ptr %tp, align 1\n  ret ptr %fb\n}\n\n",
        "define ptr @vgz_obtener_buffer() {\n  %p = load ptr, ptr @vgz_fb_ptr, align 4\n  ret ptr %p\n}\n",
        "define i64 @vgz_renderizar_ventana() {\n  %w = load i64, ptr @vgz_fb_w, align 8\n  %h = load i64, ptr @vgz_fb_h, align 8\n  %px = mul i64 %w, %h\n  ret i64 %px\n}\n",
        "define ptr @zen_rt_read_file(ptr %path) {\n  ret ptr @zen_rt_empty_str\n}\n",
        "define i64 @zen_rt_write_file(ptr %path, ptr %content) {\n  ret i64 0\n}\n",
        "define i64 @zen_rt_file_exists(ptr %path) {\n  ret i64 0\n}\n",
        "define i64 @zen_rt_is_dir(ptr %path) {\n  ret i64 0\n}\n",
        "define ptr @zen_rt_list_dir(ptr %path) {\n  %l = call ptr @zen_rt_list_new(i64 0)\n  ret ptr %l\n}\n",
        "define i64 @zen_rt_create_dir(ptr %path) {\n  ret i64 0\n}\n",
        "define i64 @zen_rt_delete_file(ptr %path) {\n  ret i64 0\n}\n",
        "define i64 @zen_rt_run_cmd(ptr %cmd) {\n  ret i64 -1\n}\n",
        "define ptr @zen_rt_env_get(ptr %key) {\n  ret ptr @zen_rt_empty_str\n}\n",
    ));
    s
}
