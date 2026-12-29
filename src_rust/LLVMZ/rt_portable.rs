use super::platform::TargetPlatform;
use super::rt_linux_arm64::emit_linux_arm64_nostd_rt_ir;
use super::rt_macos::emit_macos_nostd_rt_ir;
use super::rt_portable_android::emit_android_nostd_rt_ir;
use super::rt_wasm::emit_wasm_nostd_rt_ir;

pub(super) fn emit_portable_nostd_rt_ir(target: TargetPlatform) -> String {
    match target {
        TargetPlatform::LinuxArm64 => emit_linux_arm64_nostd_rt_ir(),
        TargetPlatform::MacosArm64 | TargetPlatform::MacosX64 => {
            emit_macos_nostd_rt_ir(target.triple())
        }
        TargetPlatform::Wasm32 => emit_wasm_nostd_rt_ir(target.triple()),
        TargetPlatform::AndroidArm64 | TargetPlatform::AndroidX64 => {
            emit_android_nostd_rt_ir(target.triple(), false)
        }
        TargetPlatform::AndroidArm32 => emit_android_nostd_rt_ir(target.triple(), true),
        _ => emit_android_nostd_rt_ir(target.triple(), false),
    }
}
