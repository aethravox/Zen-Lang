pub(super) fn emit_android_io_ir(is_32bit: bool) -> String {
    let sz_t = if is_32bit { "i32" } else { "i64" };
    let pa = if is_32bit { "4" } else { "8" };
    let mut s = String::with_capacity(14000);
    s.push_str(&format!(
        "declare ptr @fopen(ptr, ptr)\n\
declare {sz_t} @fread(ptr, {sz_t}, {sz_t}, ptr)\n\
declare {sz_t} @fwrite(ptr, {sz_t}, {sz_t}, ptr)\n\
declare i32 @fclose(ptr)\n\
declare i32 @access(ptr, i32)\n\
declare ptr @opendir(ptr)\n\
declare ptr @readdir(ptr)\n\
declare i32 @closedir(ptr)\n\
declare i32 @mkdir(ptr, i32)\n\
declare i32 @unlink(ptr)\n\
declare i32 @rmdir(ptr)\n\
declare i32 @system(ptr)\n\
declare ptr @getenv(ptr)\n\
declare void @exit(i32)\n\
declare i32 @gettimeofday(ptr, ptr)\n\
declare {sz_t} @read(i32, ptr, {sz_t})\n\
declare {sz_t} @write(i32, ptr, {sz_t})\n\n\
@.z_and_rb = private unnamed_addr constant [3 x i8] c\"rb\\00\", align 1\n\
@.z_and_wb = private unnamed_addr constant [3 x i8] c\"wb\\00\", align 1\n\n\
define i64 @zen_rt_argc() {{\n  ret i64 0\n}}\n\
define ptr @zen_rt_argv(i64 %idx) {{\n  ret ptr @zen_rt_empty_str\n}}\n\
define i64 @zen_rt_exit(i64 %code) {{\n  %c32 = trunc i64 %code to i32\n  call void @exit(i32 %c32)\n  ret i64 0\n}}\n\
define i64 @zen_rt_run_cmd(ptr %cmd) {{\n  %cn = icmp eq ptr %cmd, null\n  br i1 %cn, label %f, label %r\nr:\n  %rc = call i32 @system(ptr %cmd)\n  %r64 = sext i32 %rc to i64\n  ret i64 %r64\nf:\n  ret i64 -1\n}}\n\n",
        sz_t = sz_t
    ));

    s.push_str(&format!(
        "define i64 @zen_rt_time_ms() {{\n  %tv = alloca [2 x {sz_t}], align {pa}\n  %r = call i32 @gettimeofday(ptr %tv, ptr null)\n  %ok = icmp eq i32 %r, 0\n  br i1 %ok, label %c, label %f\nc:\n  %s0 = load {sz_t}, ptr %tv, align {pa}\n  %up = getelementptr inbounds {sz_t}, ptr %tv, i64 1\n  %u0 = load {sz_t}, ptr %up, align {pa}\n",
        sz_t = sz_t,
        pa = pa
    ));
    if is_32bit {
        s.push_str("  %sec = sext i32 %s0 to i64\n  %usec = sext i32 %u0 to i64\n");
    } else {
        s.push_str("  %sec = add i64 %s0, 0\n  %usec = add i64 %u0, 0\n");
    }
    s.push_str("  %m1 = mul i64 %sec, 1000\n  %m2 = sdiv i64 %usec, 1000\n  %t = add i64 %m1, %m2\n  ret i64 %t\nf:\n  ret i64 0\n}\n\n");

    s.push_str(
        "define ptr @zen_rt_env_get(ptr %key) {\n  %kn = icmp eq ptr %key, null\n  br i1 %kn, label %em, label %g\ng:\n  %v = call ptr @getenv(ptr %key)\n  %vn = icmp eq ptr %v, null\n  br i1 %vn, label %em, label %cp\ncp:\n  %ln = call i64 @zen_rt_strlen(ptr %v)\n  %sz = add i64 %ln, 1\n  %b = call ptr @zen_rt_alloc(i64 %sz)\n  call void @zen_rt_memcpy(ptr %b, ptr %v, i64 %sz)\n  ret ptr %b\nem:\n  ret ptr @zen_rt_empty_str\n}\n\n",
    );

    s.push_str(&format!(
        "define ptr @zen_rt_read_line() {{\nentry:\n  %cap = alloca i64, align 8\n  %len = alloca i64, align 8\n  %bp = alloca ptr, align {pa}\n  %ch = alloca i8, align 1\n  store i64 128, ptr %cap, align 8\n  store i64 0, ptr %len, align 8\n  %ib = call ptr @zen_rt_alloc(i64 128)\n  store ptr %ib, ptr %bp, align {pa}\n  br label %rl\nrl:\n  %n0 = call {sz_t} @read(i32 0, ptr %ch, {sz_t} 1)\n",
        pa = pa,
        sz_t = sz_t
    ));
    if is_32bit {
        s.push_str("  %n = sext i32 %n0 to i64\n");
    } else {
        s.push_str("  %n = add i64 %n0, 0\n");
    }
    s.push_str(&format!(
        "  %eof = icmp sle i64 %n, 0\n  br i1 %eof, label %fin, label %cnl\ncnl:\n  %b = load i8, ptr %ch, align 1\n  %inl = icmp eq i8 %b, 10\n  br i1 %inl, label %fin, label %cc\ncc:\n  %cl = load i64, ptr %len, align 8\n  %cp = load i64, ptr %cap, align 8\n  %nd = add i64 %cl, 2\n  %fl = icmp sgt i64 %nd, %cp\n  br i1 %fl, label %gw, label %ap\ngw:\n  %nc = shl i64 %cp, 1\n  %nb = call ptr @zen_rt_alloc(i64 %nc)\n  %ob = load ptr, ptr %bp, align {pa}\n  call void @zen_rt_memcpy(ptr %nb, ptr %ob, i64 %cl)\n  call void @zen_rt_free(ptr %ob)\n  store ptr %nb, ptr %bp, align {pa}\n  store i64 %nc, ptr %cap, align 8\n  br label %ap\nap:\n  %db = load ptr, ptr %bp, align {pa}\n  %dp = getelementptr inbounds i8, ptr %db, i64 %cl\n  store i8 %b, ptr %dp, align 1\n  %nl = add i64 %cl, 1\n  store i64 %nl, ptr %len, align 8\n  br label %rl\nfin:\n  %fln = load i64, ptr %len, align 8\n  %fb = load ptr, ptr %bp, align {pa}\n  %hb = icmp sgt i64 %fln, 0\n  br i1 %hb, label %ccr, label %trm\nccr:\n  %li = sub i64 %fln, 1\n  %lp = getelementptr inbounds i8, ptr %fb, i64 %li\n  %lb = load i8, ptr %lp, align 1\n  %icr = icmp eq i8 %lb, 13\n  br i1 %icr, label %scr, label %trm\nscr:\n  store i64 %li, ptr %len, align 8\n  br label %trm\ntrm:\n  %tl = load i64, ptr %len, align 8\n  %tp = getelementptr inbounds i8, ptr %fb, i64 %tl\n  store i8 0, ptr %tp, align 1\n  ret ptr %fb\n}}\n\n",
        pa = pa
    ));

    s.push_str(&format!(
        "define ptr @zen_rt_read_file(ptr %path) {{\nentry:\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %em, label %op\nop:\n  %fp = call ptr @fopen(ptr %path, ptr @.z_and_rb)\n  %bd = icmp eq ptr %fp, null\n  br i1 %bd, label %em, label %ib\nib:\n  %cap = alloca i64, align 8\n  %len = alloca i64, align 8\n  %bp = alloca ptr, align {pa}\n  %b0 = call ptr @zen_rt_alloc(i64 4096)\n  store i64 4096, ptr %cap, align 8\n  store i64 0, ptr %len, align 8\n  store ptr %b0, ptr %bp, align {pa}\n  br label %rk\nrk:\n  %cc = load i64, ptr %cap, align 8\n  %cl = load i64, ptr %len, align 8\n  %u1 = add i64 %cl, 1025\n  %ng = icmp sgt i64 %u1, %cc\n  br i1 %ng, label %gw, label %dr\ngw:\n  %nc = mul i64 %cc, 2\n  %ol = load ptr, ptr %bp, align {pa}\n  %nb = call ptr @zen_rt_alloc(i64 %nc)\n  call void @zen_rt_memcpy(ptr %nb, ptr %ol, i64 %cl)\n  call void @zen_rt_free(ptr %ol)\n  store ptr %nb, ptr %bp, align {pa}\n  store i64 %nc, ptr %cap, align 8\n  br label %dr\ndr:\n  %cc2 = load i64, ptr %cap, align 8\n  %cl2 = load i64, ptr %len, align 8\n  %cb = load ptr, ptr %bp, align {pa}\n  %mr = sub i64 %cc2, 1\n  %av = sub i64 %mr, %cl2\n  %dst = getelementptr inbounds i8, ptr %cb, i64 %cl2\n",
        pa = pa
    ));
    if is_32bit {
        s.push_str("  %av_s = trunc i64 %av to i32\n  %nr0 = call i32 @fread(ptr %dst, i32 1, i32 %av_s, ptr %fp)\n  %nr = zext i32 %nr0 to i64\n");
    } else {
        s.push_str("  %nr = call i64 @fread(ptr %dst, i64 1, i64 %av, ptr %fp)\n");
    }
    s.push_str(&format!(
        "  %ok = icmp sgt i64 %nr, 0\n  br i1 %ok, label %av2, label %fd\nav2:\n  %nl = add i64 %cl2, %nr\n  store i64 %nl, ptr %len, align 8\n  br label %rk\nfd:\n  %cr = call i32 @fclose(ptr %fp)\n  %fl = load i64, ptr %len, align 8\n  %fb = load ptr, ptr %bp, align {pa}\n  %zp = getelementptr inbounds i8, ptr %fb, i64 %fl\n  store i8 0, ptr %zp, align 1\n  ret ptr %fb\nem:\n  ret ptr @zen_rt_empty_str\n}}\n\n",
        pa = pa
    ));

    s.push_str("define i64 @zen_rt_write_file(ptr %path, ptr %content) {\nentry:\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %fl, label %op\nop:\n  %fp = call ptr @fopen(ptr %path, ptr @.z_and_wb)\n  %bd = icmp eq ptr %fp, null\n  br i1 %bd, label %fl, label %cc\ncc:\n  %cn = icmp eq ptr %content, null\n  br i1 %cn, label %ok, label %dw\ndw:\n  %tot = call i64 @zen_rt_strlen(ptr %content)\n");
    if is_32bit {
        s.push_str("  %t32 = trunc i64 %tot to i32\n  %wn0 = call i32 @fwrite(ptr %content, i32 1, i32 %t32, ptr %fp)\n  %wn = zext i32 %wn0 to i64\n");
    } else {
        s.push_str("  %wn = call i64 @fwrite(ptr %content, i64 1, i64 %tot, ptr %fp)\n");
    }
    s.push_str("  %c1 = call i32 @fclose(ptr %fp)\n  %wk = icmp eq i64 %wn, %tot\n  %rs = zext i1 %wk to i64\n  ret i64 %rs\nok:\n  %c2 = call i32 @fclose(ptr %fp)\n  ret i64 1\nfl:\n  ret i64 0\n}\n\n");

    s.push_str(concat!(
        "define i64 @zen_rt_file_exists(ptr %path) {\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %n, label %c\nc:\n  %r = call i32 @access(ptr %path, i32 0)\n  %o = icmp eq i32 %r, 0\n  %z = zext i1 %o to i64\n  ret i64 %z\nn:\n  ret i64 0\n}\n",
        "define i64 @zen_rt_is_dir(ptr %path) {\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %n, label %c\nc:\n  %d = call ptr @opendir(ptr %path)\n  %o = icmp ne ptr %d, null\n  br i1 %o, label %y, label %n\ny:\n  %ig = call i32 @closedir(ptr %d)\n  ret i64 1\nn:\n  ret i64 0\n}\n\n",
        "define ptr @zen_rt_list_dir(ptr %path) {\nentry:\n  %l = call ptr @zen_rt_list_new(i64 16)\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %r, label %o\no:\n  %d = call ptr @opendir(ptr %path)\n  %dn = icmp eq ptr %d, null\n  br i1 %dn, label %r, label %lp\nlp:\n  %ent = call ptr @readdir(ptr %d)\n  %en = icmp eq ptr %ent, null\n  br i1 %en, label %cd, label %ck\nck:\n  %nm = getelementptr inbounds i8, ptr %ent, i64 19\n  %c0 = load i8, ptr %nm, align 1\n  %d0 = icmp eq i8 %c0, 46\n  br i1 %d0, label %d1, label %cp\nd1:\n  %p1 = getelementptr inbounds i8, ptr %nm, i64 1\n  %c1 = load i8, ptr %p1, align 1\n  %ic = icmp eq i8 %c1, 0\n  br i1 %ic, label %lp, label %d2\nd2:\n  %d1b = icmp eq i8 %c1, 46\n  br i1 %d1b, label %d2e, label %cp\nd2e:\n  %p2 = getelementptr inbounds i8, ptr %nm, i64 2\n  %c2 = load i8, ptr %p2, align 1\n  %ip = icmp eq i8 %c2, 0\n  br i1 %ip, label %lp, label %cp\ncp:\n  %nl = call i64 @zen_rt_strlen(ptr %nm)\n  %sz = add i64 %nl, 1\n  %c = call ptr @zen_rt_alloc(i64 %sz)\n  call void @zen_rt_memcpy(ptr %c, ptr %nm, i64 %sz)\n  %pv = ptrtoint ptr %c to i64\n  %ig = call i64 @zen_rt_list_push(ptr %l, i64 %pv)\n  br label %lp\ncd:\n  %cr = call i32 @closedir(ptr %d)\n  br label %r\nr:\n  ret ptr %l\n}\n\n",
        "define i64 @zen_rt_create_dir(ptr %path) {\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %f, label %c\nc:\n  %len = call i64 @zen_rt_strlen(ptr %path)\n  %asz = add i64 %len, 1\n  %buf = call ptr @zen_rt_alloc(i64 %asz)\n  call void @zen_rt_memcpy(ptr %buf, ptr %path, i64 %asz)\n  %idx = alloca i64, align 8\n  %sv = alloca i8, align 1\n  store i64 1, ptr %idx, align 8\n  br label %lp\nlp:\n  %i = load i64, ptr %idx, align 8\n  %mr = icmp sle i64 %i, %len\n  br i1 %mr, label %mc, label %ok\nmc:\n  %ae = icmp eq i64 %i, %len\n  br i1 %ae, label %md, label %mm\nmm:\n  %cp = getelementptr inbounds i8, ptr %buf, i64 %i\n  %ch = load i8, ptr %cp, align 1\n  %sl = icmp eq i8 %ch, 47\n  br i1 %sl, label %md, label %nx\nmd:\n  %mp = getelementptr inbounds i8, ptr %buf, i64 %i\n  %b = load i8, ptr %mp, align 1\n  store i8 %b, ptr %sv, align 1\n  store i8 0, ptr %mp, align 1\n  %r = call i32 @mkdir(ptr %buf, i32 493)\n  %b2 = load i8, ptr %sv, align 1\n  store i8 %b2, ptr %mp, align 1\n  br label %nx\nnx:\n  %ni = add i64 %i, 1\n  store i64 %ni, ptr %idx, align 8\n  br label %lp\nok:\n  call void @zen_rt_free(ptr %buf)\n  ret i64 1\nf:\n  ret i64 0\n}\n\n",
        "define i64 @zen_rt_delete_file(ptr %path) {\n  %pn = icmp eq ptr %path, null\n  br i1 %pn, label %f, label %tu\ntu:\n  %ru = call i32 @unlink(ptr %path)\n  %uo = icmp eq i32 %ru, 0\n  br i1 %uo, label %ok, label %tr\ntr:\n  %rr = call i32 @rmdir(ptr %path)\n  %ro = icmp eq i32 %rr, 0\n  %z = zext i1 %ro to i64\n  ret i64 %z\nok:\n  ret i64 1\nf:\n  ret i64 0\n}\n",
    ));
    s
}
