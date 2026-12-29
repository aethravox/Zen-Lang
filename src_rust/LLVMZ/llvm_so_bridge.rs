use super::platform::TargetPlatform;

pub(super) fn emit_llvm_so_bridge_ir(target: TargetPlatform) -> String {
    let (triple, sys_usr_arch, sys_lib_arch) = if target == TargetPlatform::LinuxArm64 {
        (
            "aarch64-unknown-linux-gnu",
            "/usr/lib/aarch64-linux-gnu/",
            "/lib/aarch64-linux-gnu/",
        )
    } else {
        (
            "x86_64-unknown-linux-gnu",
            "/usr/lib/x86_64-linux-gnu/",
            "/lib/x86_64-linux-gnu/",
        )
    };
    let arch_cstr_usr = format!("[{} x i8] c\"{}\\00\"", sys_usr_arch.len() + 1, sys_usr_arch);
    let arch_cstr_lib = format!("[{} x i8] c\"{}\\00\"", sys_lib_arch.len() + 1, sys_lib_arch);

    let mut ir = format!(
        "; Zen Lang in-process libLLVM.so C API Bridge ({triple})\ntarget triple = \"{triple}\"\n\n"
    );
    ir.push_str(concat!(
        "declare ptr @dlopen(ptr, i32)\n",
        "declare ptr @dlsym(ptr, ptr)\n",
        "declare i64 @zen_rt_strlen(ptr)\n",
        "declare ptr @zen_rt_strcat(ptr, ptr)\n",
        "declare ptr @zen_rt_substr(ptr, i64, i64)\n",
        "declare i64 @zen_rt_char_at(ptr, i64)\n",
        "declare ptr @zen_rt_int_to_str(i64)\n",
        "declare ptr @zen_rt_argv(i64)\n",
        "declare ptr @zen_rt_env_get(ptr)\n",
        "declare void @zen_rt_free(ptr)\n",
        "declare void @zen_rt_eprint_str(ptr)\n\n",
        "@zen_llvm_ready = internal global i64 0, align 8\n",
        "@zen_llvm_ok = internal global i64 0, align 8\n",
        "@zen_llvm_handle = internal global ptr null, align 8\n",
        "@zen_llvm_fn_ctx_create = internal global ptr null, align 8\n",
        "@zen_llvm_fn_ctx_dispose = internal global ptr null, align 8\n",
        "@zen_llvm_fn_mem_buf = internal global ptr null, align 8\n",
        "@zen_llvm_fn_parse_ir = internal global ptr null, align 8\n",
        "@zen_llvm_fn_disp_mod = internal global ptr null, align 8\n",
        "@zen_llvm_fn_get_tgt = internal global ptr null, align 8\n",
        "@zen_llvm_fn_mk_tm = internal global ptr null, align 8\n",
        "@zen_llvm_fn_disp_tm = internal global ptr null, align 8\n",
        "@zen_llvm_fn_emit = internal global ptr null, align 8\n",
        "@zen_llvm_fn_disp_msg = internal global ptr null, align 8\n",
        "@zen_llvm_fn_get_ver = internal global ptr null, align 8\n\n",
        "@.zen_llvm_empty = private unnamed_addr constant [1 x i8] c\"\\00\", align 1\n",
        "@.zen_llvm_bufname = private unnamed_addr constant [14 x i8] c\"zen_module.ll\\00\", align 1\n",
        "@.zen_llvm_env_lib = private unnamed_addr constant [13 x i8] c\"ZEN_LLVM_LIB\\00\", align 1\n",
        "@.zen_llvm_env_home = private unnamed_addr constant [5 x i8] c\"HOME\\00\", align 1\n",
        "@.zen_llvm_pfx_zenlib = private unnamed_addr constant [16 x i8] c\"/.zen/llvm/lib/\\00\", align 1\n",
        "@.zen_llvm_dir_lib = private unnamed_addr constant [5 x i8] c\"lib/\\00\", align 1\n",
        "@.zen_llvm_dir_llvm = private unnamed_addr constant [10 x i8] c\"llvm/lib/\\00\", align 1\n",
        "@.zen_llvm_dir_usr_loc = private unnamed_addr constant [16 x i8] c\"/usr/local/lib/\\00\", align 1\n",
        "@.zen_llvm_dir_usr = private unnamed_addr constant [10 x i8] c\"/usr/lib/\\00\", align 1\n",
    ));
    ir.push_str(&format!(
        "@.zen_llvm_dir_usr_arch = private unnamed_addr constant {}, align 1\n",
        arch_cstr_usr
    ));
    ir.push_str(&format!(
        "@.zen_llvm_dir_lib_arch = private unnamed_addr constant {}, align 1\n\n",
        arch_cstr_lib
    ));
    ir.push_str(concat!(
        "@.zen_llvm_n0 = private unnamed_addr constant [14 x i8] c\"libLLVM-23.so\\00\", align 1\n",
        "@.zen_llvm_n1 = private unnamed_addr constant [16 x i8] c\"libLLVM.so.23.1\\00\", align 1\n",
        "@.zen_llvm_n2 = private unnamed_addr constant [14 x i8] c\"libLLVM.so.23\\00\", align 1\n",
        "@.zen_llvm_n3 = private unnamed_addr constant [14 x i8] c\"libLLVM-22.so\\00\", align 1\n",
        "@.zen_llvm_n4 = private unnamed_addr constant [14 x i8] c\"libLLVM-21.so\\00\", align 1\n",
        "@.zen_llvm_n5 = private unnamed_addr constant [14 x i8] c\"libLLVM-20.so\\00\", align 1\n",
        "@.zen_llvm_n6 = private unnamed_addr constant [14 x i8] c\"libLLVM-19.so\\00\", align 1\n",
        "@.zen_llvm_n7 = private unnamed_addr constant [14 x i8] c\"libLLVM-18.so\\00\", align 1\n",
        "@.zen_llvm_n8 = private unnamed_addr constant [14 x i8] c\"libLLVM-17.so\\00\", align 1\n",
        "@.zen_llvm_n9 = private unnamed_addr constant [14 x i8] c\"libLLVM-16.so\\00\", align 1\n",
        "@.zen_llvm_n10 = private unnamed_addr constant [14 x i8] c\"libLLVM-15.so\\00\", align 1\n",
        "@.zen_llvm_n11 = private unnamed_addr constant [16 x i8] c\"libLLVM-15.so.1\\00\", align 1\n",
        "@.zen_llvm_n12 = private unnamed_addr constant [11 x i8] c\"libLLVM.so\\00\", align 1\n",
        "@zen_llvm_names = private unnamed_addr constant [13 x ptr] [ptr @.zen_llvm_n0, ptr @.zen_llvm_n1, ptr @.zen_llvm_n2, ptr @.zen_llvm_n3, ptr @.zen_llvm_n4, ptr @.zen_llvm_n5, ptr @.zen_llvm_n6, ptr @.zen_llvm_n7, ptr @.zen_llvm_n8, ptr @.zen_llvm_n9, ptr @.zen_llvm_n10, ptr @.zen_llvm_n11, ptr @.zen_llvm_n12], align 8\n\n",
        "@.s_ctx_c = private unnamed_addr constant [18 x i8] c\"LLVMContextCreate\\00\", align 1\n",
        "@.s_ctx_d = private unnamed_addr constant [19 x i8] c\"LLVMContextDispose\\00\", align 1\n",
        "@.s_membuf = private unnamed_addr constant [42 x i8] c\"LLVMCreateMemoryBufferWithMemoryRangeCopy\\00\", align 1\n",
        "@.s_parse = private unnamed_addr constant [21 x i8] c\"LLVMParseIRInContext\\00\", align 1\n",
        "@.s_dmod = private unnamed_addr constant [18 x i8] c\"LLVMDisposeModule\\00\", align 1\n",
        "@.s_gtgt = private unnamed_addr constant [24 x i8] c\"LLVMGetTargetFromTriple\\00\", align 1\n",
        "@.s_mktm = private unnamed_addr constant [24 x i8] c\"LLVMCreateTargetMachine\\00\", align 1\n",
        "@.s_dtm = private unnamed_addr constant [25 x i8] c\"LLVMDisposeTargetMachine\\00\", align 1\n",
        "@.s_emit = private unnamed_addr constant [28 x i8] c\"LLVMTargetMachineEmitToFile\\00\", align 1\n",
        "@.s_dmsg = private unnamed_addr constant [19 x i8] c\"LLVMDisposeMessage\\00\", align 1\n",
        "@.s_gver = private unnamed_addr constant [15 x i8] c\"LLVMGetVersion\\00\", align 1\n\n",
        "@.ix0 = private unnamed_addr constant [28 x i8] c\"LLVMInitializeX86TargetInfo\\00\", align 1\n",
        "@.ix1 = private unnamed_addr constant [24 x i8] c\"LLVMInitializeX86Target\\00\", align 1\n",
        "@.ix2 = private unnamed_addr constant [26 x i8] c\"LLVMInitializeX86TargetMC\\00\", align 1\n",
        "@.ix3 = private unnamed_addr constant [28 x i8] c\"LLVMInitializeX86AsmPrinter\\00\", align 1\n",
        "@.ix4 = private unnamed_addr constant [27 x i8] c\"LLVMInitializeX86AsmParser\\00\", align 1\n",
        "@.ia0 = private unnamed_addr constant [32 x i8] c\"LLVMInitializeAArch64TargetInfo\\00\", align 1\n",
        "@.ia1 = private unnamed_addr constant [28 x i8] c\"LLVMInitializeAArch64Target\\00\", align 1\n",
        "@.ia2 = private unnamed_addr constant [30 x i8] c\"LLVMInitializeAArch64TargetMC\\00\", align 1\n",
        "@.ia3 = private unnamed_addr constant [32 x i8] c\"LLVMInitializeAArch64AsmPrinter\\00\", align 1\n",
        "@.ia4 = private unnamed_addr constant [31 x i8] c\"LLVMInitializeAArch64AsmParser\\00\", align 1\n",
        "@.ir0 = private unnamed_addr constant [28 x i8] c\"LLVMInitializeARMTargetInfo\\00\", align 1\n",
        "@.ir1 = private unnamed_addr constant [24 x i8] c\"LLVMInitializeARMTarget\\00\", align 1\n",
        "@.ir2 = private unnamed_addr constant [26 x i8] c\"LLVMInitializeARMTargetMC\\00\", align 1\n",
        "@.ir3 = private unnamed_addr constant [28 x i8] c\"LLVMInitializeARMAsmPrinter\\00\", align 1\n",
        "@.ir4 = private unnamed_addr constant [27 x i8] c\"LLVMInitializeARMAsmParser\\00\", align 1\n",
        "@.iw0 = private unnamed_addr constant [36 x i8] c\"LLVMInitializeWebAssemblyTargetInfo\\00\", align 1\n",
        "@.iw1 = private unnamed_addr constant [32 x i8] c\"LLVMInitializeWebAssemblyTarget\\00\", align 1\n",
        "@.iw2 = private unnamed_addr constant [34 x i8] c\"LLVMInitializeWebAssemblyTargetMC\\00\", align 1\n",
        "@.iw3 = private unnamed_addr constant [36 x i8] c\"LLVMInitializeWebAssemblyAsmPrinter\\00\", align 1\n",
        "@.iw4 = private unnamed_addr constant [35 x i8] c\"LLVMInitializeWebAssemblyAsmParser\\00\", align 1\n\n",
        "@.zen_llvm_ver_pfx = private unnamed_addr constant [6 x i8] c\"LLVM \\00\", align 1\n",
        "@.zen_llvm_ver_dot = private unnamed_addr constant [2 x i8] c\".\\00\", align 1\n",
        "@.zen_llvm_ver_sfx = private unnamed_addr constant [14 x i8] c\" (libLLVM.so)\\00\", align 1\n",
        "@.zen_llvm_ver_fb = private unnamed_addr constant [24 x i8] c\"LLVM C API (libLLVM.so)\\00\", align 1\n",
        "@.zen_llvm_e_open = private unnamed_addr constant [35 x i8] c\"libLLVM: no se encontro libLLVM.so\\00\", align 1\n",
        "@.zen_llvm_e_sym = private unnamed_addr constant [34 x i8] c\"libLLVM: simbolos C API faltantes\\00\", align 1\n",
        "@.zen_llvm_e_ir = private unnamed_addr constant [30 x i8] c\"libLLVM error compilando IR: \\00\", align 1\n",
        "@.zen_llvm_e_ctx = private unnamed_addr constant [38 x i8] c\"libLLVM: no se pudo crear LLVMContext\\00\", align 1\n",
        "@.zen_llvm_e_mb = private unnamed_addr constant [39 x i8] c\"libLLVM: no se pudo crear MemoryBuffer\\00\", align 1\n",
        "@.zen_llvm_e_tm = private unnamed_addr constant [40 x i8] c\"libLLVM: no se pudo crear TargetMachine\\00\", align 1\n\n",
        "define internal void @zen_llvm_call0(ptr %h, ptr %sname) {\nentry:\n  %f = call ptr @dlsym(ptr %h, ptr %sname)\n  %ok = icmp ne ptr %f, null\n  br i1 %ok, label %do_call, label %done\ndo_call:\n  call void %f()\n  br label %done\ndone:\n  ret void\n}\n\n",
        "define internal void @zen_llvm_init_arch(ptr %h, ptr %s0, ptr %s1, ptr %s2, ptr %s3, ptr %s4) {\n  call void @zen_llvm_call0(ptr %h, ptr %s0)\n  call void @zen_llvm_call0(ptr %h, ptr %s1)\n  call void @zen_llvm_call0(ptr %h, ptr %s2)\n  call void @zen_llvm_call0(ptr %h, ptr %s3)\n  call void @zen_llvm_call0(ptr %h, ptr %s4)\n  ret void\n}\n\n",
        "define internal ptr @zen_llvm_dir_of(ptr %path) {\nentry:\n  %len = call i64 @zen_rt_strlen(ptr %path)\n  %i = alloca i64, align 8\n  %last = alloca i64, align 8\n  store i64 0, ptr %i, align 8\n  store i64 -1, ptr %last, align 8\n  br label %loop\nloop:\n  %ci = load i64, ptr %i, align 8\n  %ok = icmp slt i64 %ci, %len\n  br i1 %ok, label %step, label %done\nstep:\n  %ch = call i64 @zen_rt_char_at(ptr %path, i64 %ci)\n  %is_sl = icmp eq i64 %ch, 47\n  br i1 %is_sl, label %hit, label %next\nhit:\n  store i64 %ci, ptr %last, align 8\n  br label %next\nnext:\n  %ni = add i64 %ci, 1\n  store i64 %ni, ptr %i, align 8\n  br label %loop\ndone:\n  %ls = load i64, ptr %last, align 8\n  %has = icmp sge i64 %ls, 0\n  br i1 %has, label %cut, label %none\ncut:\n  %end = add i64 %ls, 1\n  %res = call ptr @zen_rt_substr(ptr %path, i64 0, i64 %end)\n  ret ptr %res\nnone:\n  ret ptr @.zen_llvm_empty\n}\n\n",
        "define internal ptr @zen_llvm_try_open_one(ptr %spec) {\nentry:\n  %h = call ptr @dlopen(ptr %spec, i32 1)\n  %ok = icmp ne ptr %h, null\n  br i1 %ok, label %chk_sym, label %fail\nchk_sym:\n  %probe = call ptr @dlsym(ptr %h, ptr @.s_ctx_c)\n  %has = icmp ne ptr %probe, null\n  br i1 %has, label %good, label %fail\ngood:\n  ret ptr %h\nfail:\n  ret ptr null\n}\n\n",
        "define internal ptr @zen_llvm_try_dir(ptr %dir) {\nentry:\n  %i = alloca i64, align 8\n  store i64 0, ptr %i, align 8\n  %has_dir = icmp ne ptr %dir, null\n  %dlen = call i64 @zen_rt_strlen(ptr %dir)\n  %dpos = icmp sgt i64 %dlen, 0\n  %use_pfx = and i1 %has_dir, %dpos\n  br label %loop\nloop:\n  %ci = load i64, ptr %i, align 8\n  %ok = icmp slt i64 %ci, 13\n  br i1 %ok, label %step, label %fail\nstep:\n  %np = getelementptr inbounds [13 x ptr], ptr @zen_llvm_names, i64 0, i64 %ci\n  %name = load ptr, ptr %np, align 8\n  br i1 %use_pfx, label %with_pfx, label %bare\nwith_pfx:\n  %full = call ptr @zen_rt_strcat(ptr %dir, ptr %name)\n  %h1 = call ptr @zen_llvm_try_open_one(ptr %full)\n  call void @zen_rt_free(ptr %full)\n  %ok1 = icmp ne ptr %h1, null\n  br i1 %ok1, label %found1, label %next\nfound1:\n  ret ptr %h1\nbare:\n  %h0 = call ptr @zen_llvm_try_open_one(ptr %name)\n  %ok0 = icmp ne ptr %h0, null\n  br i1 %ok0, label %found0, label %next\nfound0:\n  ret ptr %h0\nnext:\n  %ni = add i64 %ci, 1\n  store i64 %ni, ptr %i, align 8\n  br label %loop\nfail:\n  ret ptr null\n}\n\n",
        "define internal ptr @zen_llvm_find_handle() {\nentry:\n  %env_lib = call ptr @zen_rt_env_get(ptr @.zen_llvm_env_lib)\n  %elen = call i64 @zen_rt_strlen(ptr %env_lib)\n  %has_env = icmp sgt i64 %elen, 0\n  br i1 %has_env, label %try_env, label %try_exe\ntry_env:\n  %h_env = call ptr @zen_llvm_try_open_one(ptr %env_lib)\n  call void @zen_rt_free(ptr %env_lib)\n  %ok_env = icmp ne ptr %h_env, null\n  br i1 %ok_env, label %ret_h_env, label %try_exe\nret_h_env:\n  ret ptr %h_env\ntry_exe:\n  %arg0 = call ptr @zen_rt_argv(i64 0)\n  %exedir = call ptr @zen_llvm_dir_of(ptr %arg0)\n  %exelen = call i64 @zen_rt_strlen(ptr %exedir)\n  %has_exe = icmp sgt i64 %exelen, 0\n  br i1 %has_exe, label %exe_dir_0, label %try_home\nexe_dir_0:\n  %h_e0 = call ptr @zen_llvm_try_dir(ptr %exedir)\n  %ok_e0 = icmp ne ptr %h_e0, null\n  br i1 %ok_e0, label %ret_h_e0, label %exe_dir_1\nret_h_e0:\n  call void @zen_rt_free(ptr %exedir)\n  ret ptr %h_e0\nexe_dir_1:\n  %d_e1 = call ptr @zen_rt_strcat(ptr %exedir, ptr @.zen_llvm_dir_lib)\n  %h_e1 = call ptr @zen_llvm_try_dir(ptr %d_e1)\n  call void @zen_rt_free(ptr %d_e1)\n  %ok_e1 = icmp ne ptr %h_e1, null\n  br i1 %ok_e1, label %ret_h_e1, label %exe_dir_2\nret_h_e1:\n  call void @zen_rt_free(ptr %exedir)\n  ret ptr %h_e1\nexe_dir_2:\n  %d_e2 = call ptr @zen_rt_strcat(ptr %exedir, ptr @.zen_llvm_dir_llvm)\n  %h_e2 = call ptr @zen_llvm_try_dir(ptr %d_e2)\n  call void @zen_rt_free(ptr %d_e2)\n  %ok_e2 = icmp ne ptr %h_e2, null\n  br i1 %ok_e2, label %ret_h_e2, label %exe_parent\nret_h_e2:\n  call void @zen_rt_free(ptr %exedir)\n  ret ptr %h_e2\nexe_parent:\n  %exem1 = sub i64 %exelen, 1\n  %exe_trim = call ptr @zen_rt_substr(ptr %exedir, i64 0, i64 %exem1)\n  call void @zen_rt_free(ptr %exedir)\n  %pdir = call ptr @zen_llvm_dir_of(ptr %exe_trim)\n  call void @zen_rt_free(ptr %exe_trim)\n  %plen = call i64 @zen_rt_strlen(ptr %pdir)\n  %has_p = icmp sgt i64 %plen, 0\n  br i1 %has_p, label %p_dir_1, label %try_home\np_dir_1:\n  %d_p1 = call ptr @zen_rt_strcat(ptr %pdir, ptr @.zen_llvm_dir_lib)\n  %h_p1 = call ptr @zen_llvm_try_dir(ptr %d_p1)\n  call void @zen_rt_free(ptr %d_p1)\n  %ok_p1 = icmp ne ptr %h_p1, null\n  br i1 %ok_p1, label %ret_h_p1, label %p_dir_2\nret_h_p1:\n  call void @zen_rt_free(ptr %pdir)\n  ret ptr %h_p1\np_dir_2:\n  %d_p2 = call ptr @zen_rt_strcat(ptr %pdir, ptr @.zen_llvm_dir_llvm)\n  %h_p2 = call ptr @zen_llvm_try_dir(ptr %d_p2)\n  call void @zen_rt_free(ptr %d_p2)\n  call void @zen_rt_free(ptr %pdir)\n  %ok_p2 = icmp ne ptr %h_p2, null\n  br i1 %ok_p2, label %ret_h_p2, label %try_home\nret_h_p2:\n  ret ptr %h_p2\ntry_home:\n  %home = call ptr @zen_rt_env_get(ptr @.zen_llvm_env_home)\n  %hlen = call i64 @zen_rt_strlen(ptr %home)\n  %has_home = icmp sgt i64 %hlen, 0\n  br i1 %has_home, label %home_go, label %try_sys0\nhome_go:\n  %hdir = call ptr @zen_rt_strcat(ptr %home, ptr @.zen_llvm_pfx_zenlib)\n  call void @zen_rt_free(ptr %home)\n  %h_hm = call ptr @zen_llvm_try_dir(ptr %hdir)\n  call void @zen_rt_free(ptr %hdir)\n  %ok_hm = icmp ne ptr %h_hm, null\n  br i1 %ok_hm, label %ret_h_hm, label %try_sys0\nret_h_hm:\n  ret ptr %h_hm\ntry_sys0:\n  %h_s0 = call ptr @zen_llvm_try_dir(ptr @.zen_llvm_dir_usr_arch)\n  %ok_s0 = icmp ne ptr %h_s0, null\n  br i1 %ok_s0, label %ret_s0, label %try_sys1\nret_s0:\n  ret ptr %h_s0\ntry_sys1:\n  %h_s1 = call ptr @zen_llvm_try_dir(ptr @.zen_llvm_dir_usr_loc)\n  %ok_s1 = icmp ne ptr %h_s1, null\n  br i1 %ok_s1, label %ret_s1, label %try_sys2\nret_s1:\n  ret ptr %h_s1\ntry_sys2:\n  %h_s2 = call ptr @zen_llvm_try_dir(ptr @.zen_llvm_dir_usr)\n  %ok_s2 = icmp ne ptr %h_s2, null\n  br i1 %ok_s2, label %ret_s2, label %try_sys3\nret_s2:\n  ret ptr %h_s2\ntry_sys3:\n  %h_s3 = call ptr @zen_llvm_try_dir(ptr @.zen_llvm_dir_lib_arch)\n  %ok_s3 = icmp ne ptr %h_s3, null\n  br i1 %ok_s3, label %ret_s3, label %try_bare\nret_s3:\n  ret ptr %h_s3\ntry_bare:\n  %h_bare = call ptr @zen_llvm_try_dir(ptr null)\n  ret ptr %h_bare\n}\n\n",
        "define internal i64 @zen_llvm_ensure_ready() {\nentry:\n  %rdy = load i64, ptr @zen_llvm_ready, align 8\n  %is_rdy = icmp ne i64 %rdy, 0\n  br i1 %is_rdy, label %cached, label %init\ncached:\n  %ok_c = load i64, ptr @zen_llvm_ok, align 8\n  ret i64 %ok_c\ninit:\n  store i64 1, ptr @zen_llvm_ready, align 8\n  %h = call ptr @zen_llvm_find_handle()\n  %h_null = icmp eq ptr %h, null\n  br i1 %h_null, label %no_lib, label %load_syms\nno_lib:\n  call void @zen_rt_eprint_str(ptr @.zen_llvm_e_open)\n  store i64 0, ptr @zen_llvm_ok, align 8\n  ret i64 0\nload_syms:\n  %f0 = call ptr @dlsym(ptr %h, ptr @.s_ctx_c)\n  %f1 = call ptr @dlsym(ptr %h, ptr @.s_ctx_d)\n  %f2 = call ptr @dlsym(ptr %h, ptr @.s_membuf)\n  %f3 = call ptr @dlsym(ptr %h, ptr @.s_parse)\n  %f4 = call ptr @dlsym(ptr %h, ptr @.s_dmod)\n  %f5 = call ptr @dlsym(ptr %h, ptr @.s_gtgt)\n  %f6 = call ptr @dlsym(ptr %h, ptr @.s_mktm)\n  %f7 = call ptr @dlsym(ptr %h, ptr @.s_dtm)\n  %f8 = call ptr @dlsym(ptr %h, ptr @.s_emit)\n  %f9 = call ptr @dlsym(ptr %h, ptr @.s_dmsg)\n  %n0 = icmp eq ptr %f0, null\n  %n1 = icmp eq ptr %f1, null\n  %n2 = icmp eq ptr %f2, null\n  %n3 = icmp eq ptr %f3, null\n  %n4 = icmp eq ptr %f4, null\n  %n5 = icmp eq ptr %f5, null\n  %n6 = icmp eq ptr %f6, null\n  %n7 = icmp eq ptr %f7, null\n  %n8 = icmp eq ptr %f8, null\n  %n9 = icmp eq ptr %f9, null\n  %a01 = or i1 %n0, %n1\n  %a23 = or i1 %n2, %n3\n  %a45 = or i1 %n4, %n5\n  %a67 = or i1 %n6, %n7\n  %a89 = or i1 %n8, %n9\n  %b0 = or i1 %a01, %a23\n  %b1 = or i1 %a45, %a67\n  %b2 = or i1 %b0, %b1\n  %any_null = or i1 %b2, %a89\n  br i1 %any_null, label %bad_sym, label %save_syms\nbad_sym:\n  call void @zen_rt_eprint_str(ptr @.zen_llvm_e_sym)\n  store i64 0, ptr @zen_llvm_ok, align 8\n  ret i64 0\nsave_syms:\n  store ptr %h, ptr @zen_llvm_handle, align 8\n  store ptr %f0, ptr @zen_llvm_fn_ctx_create, align 8\n  store ptr %f1, ptr @zen_llvm_fn_ctx_dispose, align 8\n  store ptr %f2, ptr @zen_llvm_fn_mem_buf, align 8\n  store ptr %f3, ptr @zen_llvm_fn_parse_ir, align 8\n  store ptr %f4, ptr @zen_llvm_fn_disp_mod, align 8\n  store ptr %f5, ptr @zen_llvm_fn_get_tgt, align 8\n  store ptr %f6, ptr @zen_llvm_fn_mk_tm, align 8\n  store ptr %f7, ptr @zen_llvm_fn_disp_tm, align 8\n  store ptr %f8, ptr @zen_llvm_fn_emit, align 8\n  store ptr %f9, ptr @zen_llvm_fn_disp_msg, align 8\n  %fv = call ptr @dlsym(ptr %h, ptr @.s_gver)\n  store ptr %fv, ptr @zen_llvm_fn_get_ver, align 8\n  call void @zen_llvm_init_arch(ptr %h, ptr @.ix0, ptr @.ix1, ptr @.ix2, ptr @.ix3, ptr @.ix4)\n  call void @zen_llvm_init_arch(ptr %h, ptr @.ia0, ptr @.ia1, ptr @.ia2, ptr @.ia3, ptr @.ia4)\n  call void @zen_llvm_init_arch(ptr %h, ptr @.ir0, ptr @.ir1, ptr @.ir2, ptr @.ir3, ptr @.ir4)\n  call void @zen_llvm_init_arch(ptr %h, ptr @.iw0, ptr @.iw1, ptr @.iw2, ptr @.iw3, ptr @.iw4)\n  store i64 1, ptr @zen_llvm_ok, align 8\n  ret i64 1\n}\n\n",
        "define i64 @zen_rt_llvm_compile_obj(ptr %ir_str, ptr %obj_path, ptr %triple, i64 %flags) {\nentry:\n  %rdy = call i64 @zen_llvm_ensure_ready()\n  %ok = icmp eq i64 %rdy, 1\n  br i1 %ok, label %chk_args, label %ret_no_lib\nret_no_lib:\n  ret i64 -1\nchk_args:\n  %n0 = icmp eq ptr %ir_str, null\n  %n1 = icmp eq ptr %obj_path, null\n  %n2 = icmp eq ptr %triple, null\n  %b0 = or i1 %n0, %n1\n  %bad_a = or i1 %b0, %n2\n  br i1 %bad_a, label %ret_bad_a, label %mk_ctx\nret_bad_a:\n  ret i64 -2\nmk_ctx:\n  %fn_ctx_c = load ptr, ptr @zen_llvm_fn_ctx_create, align 8\n  %fn_ctx_d = load ptr, ptr @zen_llvm_fn_ctx_dispose, align 8\n  %fn_mb = load ptr, ptr @zen_llvm_fn_mem_buf, align 8\n  %fn_parse = load ptr, ptr @zen_llvm_fn_parse_ir, align 8\n  %fn_dmod = load ptr, ptr @zen_llvm_fn_disp_mod, align 8\n  %fn_gtgt = load ptr, ptr @zen_llvm_fn_get_tgt, align 8\n  %fn_mktm = load ptr, ptr @zen_llvm_fn_mk_tm, align 8\n  %fn_dtm = load ptr, ptr @zen_llvm_fn_disp_tm, align 8\n  %fn_emit = load ptr, ptr @zen_llvm_fn_emit, align 8\n  %fn_dmsg = load ptr, ptr @zen_llvm_fn_disp_msg, align 8\n  %ctx = call ptr %fn_ctx_c()\n  %ctx_null = icmp eq ptr %ctx, null\n  br i1 %ctx_null, label %fail_ctx, label %mk_mb\nfail_ctx:\n  call void @zen_rt_eprint_str(ptr @.zen_llvm_e_ctx)\n  ret i64 -3\nmk_mb:\n  %ir_len = call i64 @zen_rt_strlen(ptr %ir_str)\n  %mb = call ptr %fn_mb(ptr %ir_str, i64 %ir_len, ptr @.zen_llvm_bufname)\n  %mb_null = icmp eq ptr %mb, null\n  br i1 %mb_null, label %fail_mb, label %parse_ir\nfail_mb:\n  call void %fn_ctx_d(ptr %ctx)\n  call void @zen_rt_eprint_str(ptr @.zen_llvm_e_mb)\n  ret i64 -4\nparse_ir:\n  %mod_p = alloca ptr, align 8\n  %err_p = alloca ptr, align 8\n  %tgt_p = alloca ptr, align 8\n  store ptr null, ptr %mod_p, align 8\n  store ptr null, ptr %err_p, align 8\n  %pr = call i32 %fn_parse(ptr %ctx, ptr %mb, ptr %mod_p, ptr %err_p)\n  %pr_bad = icmp ne i32 %pr, 0\n  br i1 %pr_bad, label %fail_parse, label %get_tgt\nfail_parse:\n  %perr = load ptr, ptr %err_p, align 8\n  %has_pe = icmp ne ptr %perr, null\n  br i1 %has_pe, label %print_pe, label %end_pe\nprint_pe:\n  call void @zen_rt_eprint_str(ptr @.zen_llvm_e_ir)\n  call void @zen_rt_eprint_str(ptr %perr)\n  call void %fn_dmsg(ptr %perr)\n  br label %end_pe\nend_pe:\n  call void %fn_ctx_d(ptr %ctx)\n  ret i64 -5\nget_tgt:\n  %mod = load ptr, ptr %mod_p, align 8\n  store ptr null, ptr %tgt_p, align 8\n  store ptr null, ptr %err_p, align 8\n  %tr = call i32 %fn_gtgt(ptr %triple, ptr %tgt_p, ptr %err_p)\n  %tr_bad = icmp ne i32 %tr, 0\n  br i1 %tr_bad, label %fail_tgt, label %mk_tm\nfail_tgt:\n  %terr = load ptr, ptr %err_p, align 8\n  %has_te = icmp ne ptr %terr, null\n  br i1 %has_te, label %print_te, label %end_te\nprint_te:\n  call void @zen_rt_eprint_str(ptr %terr)\n  call void %fn_dmsg(ptr %terr)\n  br label %end_te\nend_te:\n  call void %fn_dmod(ptr %mod)\n  call void %fn_ctx_d(ptr %ctx)\n  ret i64 -6\nmk_tm:\n  %tgt = load ptr, ptr %tgt_p, align 8\n  %f_rel = and i64 %flags, 1\n  %is_rel = icmp ne i64 %f_rel, 0\n  %opt_lv = select i1 %is_rel, i32 3, i32 2\n  %f_pic_s = lshr i64 %flags, 1\n  %f_pic = and i64 %f_pic_s, 1\n  %is_pic = icmp ne i64 %f_pic, 0\n  %reloc = select i1 %is_pic, i32 2, i32 0\n  %tm = call ptr %fn_mktm(ptr %tgt, ptr %triple, ptr @.zen_llvm_empty, ptr @.zen_llvm_empty, i32 %opt_lv, i32 %reloc, i32 0)\n  %tm_null = icmp eq ptr %tm, null\n  br i1 %tm_null, label %fail_tm, label %do_emit\nfail_tm:\n  call void @zen_rt_eprint_str(ptr @.zen_llvm_e_tm)\n  call void %fn_dmod(ptr %mod)\n  call void %fn_ctx_d(ptr %ctx)\n  ret i64 -7\ndo_emit:\n  store ptr null, ptr %err_p, align 8\n  %er = call i32 %fn_emit(ptr %tm, ptr %mod, ptr %obj_path, i32 1, ptr %err_p)\n  call void %fn_dtm(ptr %tm)\n  call void %fn_dmod(ptr %mod)\n  call void %fn_ctx_d(ptr %ctx)\n  %er_bad = icmp ne i32 %er, 0\n  br i1 %er_bad, label %fail_emit, label %done_ok\nfail_emit:\n  %eerr = load ptr, ptr %err_p, align 8\n  %has_ee = icmp ne ptr %eerr, null\n  br i1 %has_ee, label %print_ee, label %end_ee\nprint_ee:\n  call void @zen_rt_eprint_str(ptr %eerr)\n  call void %fn_dmsg(ptr %eerr)\n  br label %end_ee\nend_ee:\n  ret i64 -8\ndone_ok:\n  ret i64 0\n}\n\n",
        "define ptr @zen_rt_llvm_version() {\nentry:\n  %rdy = call i64 @zen_llvm_ensure_ready()\n  %ok = icmp eq i64 %rdy, 1\n  br i1 %ok, label %chk_ver, label %none\nnone:\n  ret ptr @.zen_llvm_empty\nchk_ver:\n  %fv = load ptr, ptr @zen_llvm_fn_get_ver, align 8\n  %has_v = icmp ne ptr %fv, null\n  br i1 %has_v, label %call_v, label %fb\ncall_v:\n  %majp = alloca i32, align 4\n  %minp = alloca i32, align 4\n  %patp = alloca i32, align 4\n  store i32 0, ptr %majp, align 4\n  store i32 0, ptr %minp, align 4\n  store i32 0, ptr %patp, align 4\n  call void %fv(ptr %majp, ptr %minp, ptr %patp)\n  %maj32 = load i32, ptr %majp, align 4\n  %min32 = load i32, ptr %minp, align 4\n  %pat32 = load i32, ptr %patp, align 4\n  %maj = zext i32 %maj32 to i64\n  %min = zext i32 %min32 to i64\n  %pat = zext i32 %pat32 to i64\n  %smaj = call ptr @zen_rt_int_to_str(i64 %maj)\n  %smin = call ptr @zen_rt_int_to_str(i64 %min)\n  %spat = call ptr @zen_rt_int_to_str(i64 %pat)\n  %t0 = call ptr @zen_rt_strcat(ptr @.zen_llvm_ver_pfx, ptr %smaj)\n  %t1 = call ptr @zen_rt_strcat(ptr %t0, ptr @.zen_llvm_ver_dot)\n  %t2 = call ptr @zen_rt_strcat(ptr %t1, ptr %smin)\n  %t3 = call ptr @zen_rt_strcat(ptr %t2, ptr @.zen_llvm_ver_dot)\n  %t4 = call ptr @zen_rt_strcat(ptr %t3, ptr %spat)\n  %t5 = call ptr @zen_rt_strcat(ptr %t4, ptr @.zen_llvm_ver_sfx)\n  call void @zen_rt_free(ptr %smaj)\n  call void @zen_rt_free(ptr %smin)\n  call void @zen_rt_free(ptr %spat)\n  call void @zen_rt_free(ptr %t0)\n  call void @zen_rt_free(ptr %t1)\n  call void @zen_rt_free(ptr %t2)\n  call void @zen_rt_free(ptr %t3)\n  call void @zen_rt_free(ptr %t4)\n  ret ptr %t5\nfb:\n  ret ptr @.zen_llvm_ver_fb\n}\n"
    ));
    ir
}
