use super::rt_macos_sys::emit_macos_io_ir;
use super::vgz_ir::emit_common_vgz_helpers_ir;

pub(super) fn emit_macos_nostd_rt_ir(triple: &str) -> String {
    let mut ir = String::with_capacity(24000);
    ir.push_str(&format!(
        "; Zen Lang macOS Runtime (libSystem + VGZ Framebuffer)\ntarget triple = \"{}\"\n\n",
        triple
    ));
    ir.push_str(concat!(
        "declare ptr @malloc(i64)\n",
        "declare void @free(ptr)\n",
        "declare void @exit(i32)\n",
        "declare i64 @read(i32, ptr, i64)\n",
        "declare i64 @write(i32, ptr, i64)\n",
        "declare ptr @fopen(ptr, ptr)\n",
        "declare i64 @fread(ptr, i64, i64, ptr)\n",
        "declare i64 @fwrite(ptr, i64, i64, ptr)\n",
        "declare i32 @fclose(ptr)\n",
        "declare i32 @access(ptr, i32)\n",
        "declare ptr @opendir(ptr)\n",
        "declare ptr @readdir(ptr)\n",
        "declare i32 @closedir(ptr)\n",
        "declare i32 @mkdir(ptr, i16)\n",
        "declare i32 @unlink(ptr)\n",
        "declare i32 @rmdir(ptr)\n",
        "declare i32 @system(ptr)\n",
        "declare ptr @getenv(ptr)\n",
        "declare i32 @gettimeofday(ptr, ptr)\n",
        "declare ptr @_NSGetArgc()\n",
        "declare ptr @_NSGetArgv()\n\n",
        "@.nl = private unnamed_addr constant [2 x i8] c\"\\0A\\00\", align 1\n",
        "@.z_rb = private unnamed_addr constant [3 x i8] c\"rb\\00\", align 1\n",
        "@.z_wb = private unnamed_addr constant [3 x i8] c\"wb\\00\", align 1\n",
        "@.vgz_ppm_path = private unnamed_addr constant [14 x i8] c\"vgz_frame.ppm\\00\", align 1\n",
        "@vgz_fb_ptr = internal global ptr null, align 8\n",
        "@vgz_fb_w = internal global i64 0, align 8\n",
        "@vgz_fb_h = internal global i64 0, align 8\n\n",
        "define ptr @zen_rt_alloc(i64 %size) {\n",
        "  %ts = icmp slt i64 %size, 1\n  %ss = select i1 %ts, i64 1, i64 %size\n",
        "  %p = call ptr @malloc(i64 %ss)\n  ret ptr %p\n}\n\n",
        "define void @zen_rt_free(ptr %p) {\n  %n = icmp eq ptr %p, null\n  br i1 %n, label %done, label %chk1\nchk1:\n",
        "  %clp = load ptr, ptr @zen_long_str_ptr\n  %ml = icmp eq ptr %p, %clp\n  br i1 %ml, label %cl1, label %chk2\ncl1:\n  store ptr null, ptr @zen_long_str_ptr\n  br label %chk2\nchk2:\n",
        "  %csp = load ptr, ptr @zen_last_str_ptr\n  %mla = icmp eq ptr %p, %csp\n  br i1 %mla, label %cl2, label %dof\ncl2:\n  store ptr null, ptr @zen_last_str_ptr\n  br label %dof\ndof:\n  call void @free(ptr %p)\n  br label %done\ndone:\n  ret void\n}\n\n",
        "define i64 @zen_rt_exit(i64 %code) {\n  %c32 = trunc i64 %code to i32\n  call void @exit(i32 %c32)\n  ret i64 0\n}\n\n",
        "define i64 @zen_rt_time_ms() {\n  %tv = alloca [2 x i64], align 8\n  %r = call i32 @gettimeofday(ptr %tv, ptr null)\n",
        "  %ok = icmp eq i32 %r, 0\n  br i1 %ok, label %calc, label %fail\ncalc:\n",
        "  %sec = load i64, ptr %tv, align 8\n  %up = getelementptr inbounds i64, ptr %tv, i64 1\n  %usec = load i64, ptr %up, align 8\n",
        "  %m1 = mul i64 %sec, 1000\n  %m2 = sdiv i64 %usec, 1000\n  %tot = add i64 %m1, %m2\n  ret i64 %tot\nfail:\n  ret i64 0\n}\n\n",
        "define void @zen_rt_print_str(ptr %s) {\n  %len = call i64 @zen_rt_strlen(ptr %s)\n  %w1 = call i64 @write(i32 1, ptr %s, i64 %len)\n  %w2 = call i64 @write(i32 1, ptr @.nl, i64 1)\n  ret void\n}\n",
        "define void @zen_rt_print_i64(i64 %n) {\n  %s = call ptr @zen_rt_int_to_str(i64 %n)\n  call void @zen_rt_print_str(ptr %s)\n  call void @zen_rt_free(ptr %s)\n  ret void\n}\n",
        "define void @zen_rt_eprint_str(ptr %s) {\n  %len = call i64 @zen_rt_strlen(ptr %s)\n  %w1 = call i64 @write(i32 2, ptr %s, i64 %len)\n  %w2 = call i64 @write(i32 2, ptr @.nl, i64 1)\n  ret void\n}\n",
        "define void @zen_rt_eprint_i64(i64 %n) {\n  %s = call ptr @zen_rt_int_to_str(i64 %n)\n  call void @zen_rt_eprint_str(ptr %s)\n  call void @zen_rt_free(ptr %s)\n  ret void\n}\n\n",
        "define i64 @zen_rt_argc() {\n  %p = call ptr @_NSGetArgc()\n  %n = icmp eq ptr %p, null\n  br i1 %n, label %z, label %ok\nok:\n  %v32 = load i32, ptr %p, align 4\n  %v = sext i32 %v32 to i64\n  ret i64 %v\nz:\n  ret i64 0\n}\n",
        "define ptr @zen_rt_argv(i64 %idx) {\n  %c = call i64 @zen_rt_argc()\n  %neg = icmp slt i64 %idx, 0\n  %oob = icmp sge i64 %idx, %c\n  %bad = or i1 %neg, %oob\n  br i1 %bad, label %empty, label %ld\nld:\n  %ap = call ptr @_NSGetArgv()\n  %an = icmp eq ptr %ap, null\n  br i1 %an, label %empty, label %ld2\nld2:\n  %arr = load ptr, ptr %ap, align 8\n  %arn = icmp eq ptr %arr, null\n  br i1 %arn, label %empty, label %ld3\nld3:\n  %pp = getelementptr inbounds ptr, ptr %arr, i64 %idx\n  %s = load ptr, ptr %pp, align 8\n  %sn = icmp eq ptr %s, null\n  br i1 %sn, label %empty, label %ok\nok:\n  ret ptr %s\nempty:\n  ret ptr @zen_rt_empty_str\n}\n\n",
        "define ptr @zen_rt_env_get(ptr %key) {\n  %kn = icmp eq ptr %key, null\n  br i1 %kn, label %empty, label %call_g\ncall_g:\n  %v = call ptr @getenv(ptr %key)\n  %vn = icmp eq ptr %v, null\n  br i1 %vn, label %empty, label %cp\ncp:\n  %ln = call i64 @zen_rt_strlen(ptr %v)\n  %sz = add i64 %ln, 1\n  %buf = call ptr @zen_rt_alloc(i64 %sz)\n  call void @zen_rt_memcpy(ptr %buf, ptr %v, i64 %sz)\n  ret ptr %buf\nempty:\n  ret ptr @zen_rt_empty_str\n}\n",
        "define i64 @zen_rt_run_cmd(ptr %cmd) {\n  %cn = icmp eq ptr %cmd, null\n  br i1 %cn, label %fail, label %do_s\ndo_s:\n  %r = call i32 @system(ptr %cmd)\n  %r64 = sext i32 %r to i64\n  ret i64 %r64\nfail:\n  ret i64 -1\n}\n\n",
        "define ptr @vgz_obtener_buffer() {\n  %p = load ptr, ptr @vgz_fb_ptr, align 8\n  ret ptr %p\n}\n",
        "define i64 @vgz_renderizar_ventana() {\nentry:\n  %fb = load ptr, ptr @vgz_fb_ptr, align 8\n  %is_null = icmp eq ptr %fb, null\n  br i1 %is_null, label %done, label %wppm\nwppm:\n",
        "  %fw = load i64, ptr @vgz_fb_w, align 8\n  %fh = load i64, ptr @vgz_fb_h, align 8\n  %hdr = alloca [64 x i8], align 1\n",
        "  store i8 80, ptr %hdr, align 1\n  %h1 = getelementptr inbounds i8, ptr %hdr, i64 1\n  store i8 54, ptr %h1, align 1\n  %h2 = getelementptr inbounds i8, ptr %hdr, i64 2\n  store i8 10, ptr %h2, align 1\n",
        "  %pos1 = call i64 @zen_append_uint(ptr %hdr, i64 3, i64 %fw)\n  %sp = getelementptr inbounds i8, ptr %hdr, i64 %pos1\n  store i8 32, ptr %sp, align 1\n",
        "  %pos2i = add i64 %pos1, 1\n  %pos2 = call i64 @zen_append_uint(ptr %hdr, i64 %pos2i, i64 %fh)\n  %nl1 = getelementptr inbounds i8, ptr %hdr, i64 %pos2\n  store i8 10, ptr %nl1, align 1\n",
        "  %p0 = add i64 %pos2, 1\n  %s0 = getelementptr inbounds i8, ptr %hdr, i64 %p0\n  store i8 50, ptr %s0, align 1\n",
        "  %p1 = add i64 %pos2, 2\n  %s1 = getelementptr inbounds i8, ptr %hdr, i64 %p1\n  store i8 53, ptr %s1, align 1\n",
        "  %p2 = add i64 %pos2, 3\n  %s2 = getelementptr inbounds i8, ptr %hdr, i64 %p2\n  store i8 53, ptr %s2, align 1\n",
        "  %p3 = add i64 %pos2, 4\n  %nl2 = getelementptr inbounds i8, ptr %hdr, i64 %p3\n  store i8 10, ptr %nl2, align 1\n  %hlen = add i64 %pos2, 5\n",
        "  %fp = call ptr @fopen(ptr @.vgz_ppm_path, ptr @.z_wb)\n  %bad = icmp eq ptr %fp, null\n  br i1 %bad, label %done, label %dow\ndow:\n",
        "  %w1 = call i64 @fwrite(ptr %hdr, i64 1, i64 %hlen, ptr %fp)\n  %px = mul i64 %fw, %fh\n  %fbb = mul i64 %px, 3\n  %w2 = call i64 @fwrite(ptr %fb, i64 1, i64 %fbb, ptr %fp)\n  %c = call i32 @fclose(ptr %fp)\n  br label %done\ndone:\n  ret i64 1\n}\n\n",
    ));
    ir.push_str(&emit_common_vgz_helpers_ir());
    ir.push('\n');
    ir.push_str(emit_macos_io_ir());
    ir
}
