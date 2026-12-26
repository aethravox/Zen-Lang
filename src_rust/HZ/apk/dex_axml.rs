// Minimal DEX 035, Binary AndroidManifest.xml (AXML), and Minimal resources.arsc builders

use crate::hz::manifest::ZenAppManifest;

use super::crypto::{adler32, push_u16, push_u32, sha1, write_le_u16, write_le_u32};

#[allow(dead_code)]
pub(super) fn build_minimal_zen_dex() -> Vec<u8> {
    let mut dex = vec![0u8; 128];
    dex[0..8].copy_from_slice(b"dex\n035\0");
    write_le_u32(&mut dex, 32, 128);
    write_le_u32(&mut dex, 36, 112);
    write_le_u32(&mut dex, 40, 0x12345678);
    write_le_u32(&mut dex, 52, 112);
    write_le_u32(&mut dex, 104, 16);
    write_le_u32(&mut dex, 108, 112);

    dex.resize(112 + 28, 0);
    let total_sz = dex.len() as u32;
    write_le_u32(&mut dex, 32, total_sz);
    write_le_u32(&mut dex, 104, 28);

    write_le_u32(&mut dex, 112, 2);
    write_le_u16(&mut dex, 116, 0x0000);
    write_le_u32(&mut dex, 120, 1);
    write_le_u32(&mut dex, 124, 0);
    write_le_u16(&mut dex, 128, 0x1000);
    write_le_u32(&mut dex, 132, 1);
    write_le_u32(&mut dex, 136, 112);

    let sig = sha1(&dex[32..]);
    dex[12..32].copy_from_slice(&sig);

    let csum = adler32(&dex[12..]);
    write_le_u32(&mut dex, 8, csum);
    dex
}

pub(super) fn build_binary_android_manifest(manifest: &ZenAppManifest, has_code: bool) -> Vec<u8> {
    let mut strings: Vec<&str> = vec![
        "label",
        "name",
        "hasCode",
        "exported",
        "screenOrientation",
        "configChanges",
        "value",
        "minSdkVersion",
        "versionCode",
        "versionName",
        "targetSdkVersion",
        "extractNativeLibs",
        "android",
        "http://schemas.android.com/apk/res/android",
        "manifest",
        "package",
        &manifest.package_id,
        &manifest.version,
        "uses-sdk",
        "uses-permission",
        "application",
        &manifest.name,
        "activity",
        "android.app.NativeActivity",
        "meta-data",
        "android.app.lib_name",
        "zen_app",
        "intent-filter",
        "action",
        "android.intent.action.MAIN",
        "category",
        "android.intent.category.LAUNCHER",
    ];
    let perm_start_idx = strings.len();
    for p in &manifest.permissions {
        strings.push(p.as_str());
    }

    let res_ids: [u32; 12] = [
        0x01010001,
        0x01010003,
        0x0101000c,
        0x01010010,
        0x0101001e,
        0x0101001f,
        0x01010024,
        0x0101020c,
        0x0101021b,
        0x0101021c,
        0x01010270,
        0x010104ea,
    ];

    let mut body = Vec::new();
    body.extend_from_slice(&encode_res_string_pool(&strings, false));
    body.extend_from_slice(&encode_xml_resource_map(&res_ids));

    const NS_PREFIX: u32 = 12;
    const NS_URI: u32 = 13;
    let bool_true: u32 = 0xFFFF_FFFF;
    let has_code_val: u32 = if has_code { bool_true } else { 0 };

    body.extend_from_slice(&encode_xml_ns(0x0100, NS_PREFIX, NS_URI));

    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        14,
        &[
            (NS_URI, 8, u32::MAX, 0x10, manifest.version_code),
            (NS_URI, 9, 17, 0x03, 17),
            (u32::MAX, 15, 16, 0x03, 16),
        ],
    ));

    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        18,
        &[
            (NS_URI, 7, u32::MAX, 0x10, manifest.min_sdk),
            (NS_URI, 10, u32::MAX, 0x10, manifest.target_sdk),
        ],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 18));

    for i in 0..manifest.permissions.len() {
        let s_idx = (perm_start_idx + i) as u32;
        body.extend_from_slice(&encode_xml_start_elem(
            u32::MAX,
            19,
            &[(NS_URI, 1, s_idx, 0x03, s_idx)],
        ));
        body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 19));
    }

    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        20,
        &[
            (NS_URI, 0, 21, 0x03, 21),
            (NS_URI, 2, u32::MAX, 0x12, has_code_val),
            (NS_URI, 11, u32::MAX, 0x12, bool_true),
        ],
    ));

    let mut act_attrs = vec![
        (NS_URI, 0, 21, 0x03, 21),
        (NS_URI, 1, 23, 0x03, 23),
        (NS_URI, 3, u32::MAX, 0x12, bool_true),
    ];
    if let Some(orient_val) = manifest.android_screen_orientation() {
        act_attrs.push((NS_URI, 4, u32::MAX, 0x10, orient_val));
    }
    act_attrs.push((NS_URI, 5, u32::MAX, 0x11, 0x04a0));
    body.extend_from_slice(&encode_xml_start_elem(u32::MAX, 22, &act_attrs));

    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        24,
        &[(NS_URI, 1, 25, 0x03, 25), (NS_URI, 6, 26, 0x03, 26)],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 24));

    body.extend_from_slice(&encode_xml_start_elem(u32::MAX, 27, &[]));
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        28,
        &[(NS_URI, 1, 29, 0x03, 29)],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 28));
    body.extend_from_slice(&encode_xml_start_elem(
        u32::MAX,
        30,
        &[(NS_URI, 1, 31, 0x03, 31)],
    ));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 30));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 27));

    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 22));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 20));
    body.extend_from_slice(&encode_xml_end_elem(u32::MAX, 14));
    body.extend_from_slice(&encode_xml_ns(0x0101, NS_PREFIX, NS_URI));

    let mut out = Vec::with_capacity(8 + body.len());
    push_u16(&mut out, 0x0003);
    push_u16(&mut out, 8);
    push_u32(&mut out, (8 + body.len()) as u32);
    out.extend_from_slice(&body);
    out
}

fn encode_res_string_pool(strings: &[&str], utf8: bool) -> Vec<u8> {
    let count = strings.len() as u32;
    let mut offsets = Vec::with_capacity(strings.len());
    let mut str_data = Vec::new();

    for s in strings {
        offsets.push(str_data.len() as u32);
        if utf8 {
            let char_len = s.chars().count();
            let byte_len = s.len();
            push_len8(&mut str_data, char_len);
            push_len8(&mut str_data, byte_len);
            str_data.extend_from_slice(s.as_bytes());
            str_data.push(0);
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            push_u16(&mut str_data, units.len() as u16);
            for u in units {
                push_u16(&mut str_data, u);
            }
            push_u16(&mut str_data, 0);
        }
    }
    while str_data.len() % 4 != 0 {
        str_data.push(0);
    }

    let header_size = 28u32;
    let strings_start = header_size + count * 4;
    let total_size = strings_start + str_data.len() as u32;
    let flags = if utf8 { 1u32 << 8 } else { 0u32 };

    let mut out = Vec::with_capacity(total_size as usize);
    push_u16(&mut out, 0x0001);
    push_u16(&mut out, header_size as u16);
    push_u32(&mut out, total_size);
    push_u32(&mut out, count);
    push_u32(&mut out, 0);
    push_u32(&mut out, flags);
    push_u32(&mut out, strings_start);
    push_u32(&mut out, 0);
    for off in offsets {
        push_u32(&mut out, off);
    }
    out.extend_from_slice(&str_data);
    out
}

fn push_len8(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(len as u8);
    } else {
        out.push(((len >> 8) as u8) | 0x80);
        out.push((len & 0xFF) as u8);
    }
}

fn encode_xml_resource_map(ids: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + ids.len() * 4);
    push_u16(&mut out, 0x0180);
    push_u16(&mut out, 8);
    push_u32(&mut out, (8 + ids.len() * 4) as u32);
    for &id in ids {
        push_u32(&mut out, id);
    }
    out
}

fn encode_xml_ns(chunk_type: u16, prefix: u32, uri: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    push_u16(&mut out, chunk_type);
    push_u16(&mut out, 16);
    push_u32(&mut out, 24);
    push_u32(&mut out, 1);
    push_u32(&mut out, u32::MAX);
    push_u32(&mut out, prefix);
    push_u32(&mut out, uri);
    out
}

fn encode_xml_start_elem(ns: u32, name: u32, attrs: &[(u32, u32, u32, u8, u32)]) -> Vec<u8> {
    let total_size = 36 + attrs.len() * 20;
    let mut out = Vec::with_capacity(total_size);
    push_u16(&mut out, 0x0102);
    push_u16(&mut out, 16);
    push_u32(&mut out, total_size as u32);
    push_u32(&mut out, 1);
    push_u32(&mut out, u32::MAX);
    push_u32(&mut out, ns);
    push_u32(&mut out, name);
    push_u16(&mut out, 20);
    push_u16(&mut out, 20);
    push_u16(&mut out, attrs.len() as u16);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    for &(a_ns, a_name, raw_val, vtype, vdata) in attrs {
        push_u32(&mut out, a_ns);
        push_u32(&mut out, a_name);
        push_u32(&mut out, raw_val);
        push_u16(&mut out, 8);
        out.push(0);
        out.push(vtype);
        push_u32(&mut out, vdata);
    }
    out
}

fn encode_xml_end_elem(ns: u32, name: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    push_u16(&mut out, 0x0103);
    push_u16(&mut out, 16);
    push_u32(&mut out, 24);
    push_u32(&mut out, 1);
    push_u32(&mut out, u32::MAX);
    push_u32(&mut out, ns);
    push_u32(&mut out, name);
    out
}

pub(super) fn build_minimal_resources_arsc(pkg_name: &str, app_label: &str) -> Vec<u8> {
    let global_pool = encode_res_string_pool(&[app_label], true);
    let type_strings = encode_res_string_pool(&["string"], true);
    let key_strings = encode_res_string_pool(&["app_name"], true);

    let mut type_spec = Vec::with_capacity(20);
    push_u16(&mut type_spec, 0x0202);
    push_u16(&mut type_spec, 16);
    push_u32(&mut type_spec, 20);
    type_spec.push(1);
    type_spec.push(0);
    push_u16(&mut type_spec, 0);
    push_u32(&mut type_spec, 1);
    push_u32(&mut type_spec, 0);

    let mut type_chunk = Vec::new();
    let type_hdr_size = 84u16;
    let entries_start = type_hdr_size as u32 + 4;
    let entry_bytes_len = 8 + 8;
    let total_type_sz = entries_start + entry_bytes_len as u32;
    push_u16(&mut type_chunk, 0x0201);
    push_u16(&mut type_chunk, type_hdr_size);
    push_u32(&mut type_chunk, total_type_sz);
    type_chunk.push(1);
    type_chunk.push(0);
    push_u16(&mut type_chunk, 0);
    push_u32(&mut type_chunk, 1);
    push_u32(&mut type_chunk, entries_start);
    push_u32(&mut type_chunk, 64);
    type_chunk.extend_from_slice(&[0u8; 60]);
    push_u32(&mut type_chunk, 0);
    push_u16(&mut type_chunk, 8);
    push_u16(&mut type_chunk, 0);
    push_u32(&mut type_chunk, 0);
    push_u16(&mut type_chunk, 8);
    type_chunk.push(0);
    type_chunk.push(0x03);
    push_u32(&mut type_chunk, 0);

    let pkg_hdr_size = 288u32;
    let type_strings_off = pkg_hdr_size;
    let key_strings_off = type_strings_off + type_strings.len() as u32;
    let pkg_body_len = type_strings.len() + key_strings.len() + type_spec.len() + type_chunk.len();
    let pkg_total = pkg_hdr_size + pkg_body_len as u32;

    let mut pkg_chunk = Vec::with_capacity(pkg_total as usize);
    push_u16(&mut pkg_chunk, 0x0200);
    push_u16(&mut pkg_chunk, pkg_hdr_size as u16);
    push_u32(&mut pkg_chunk, pkg_total);
    push_u32(&mut pkg_chunk, 0x7f);
    let mut name_units: Vec<u16> = pkg_name.encode_utf16().take(127).collect();
    name_units.resize(128, 0);
    for u in name_units {
        push_u16(&mut pkg_chunk, u);
    }
    push_u32(&mut pkg_chunk, type_strings_off);
    push_u32(&mut pkg_chunk, 1);
    push_u32(&mut pkg_chunk, key_strings_off);
    push_u32(&mut pkg_chunk, 1);
    push_u32(&mut pkg_chunk, 0);
    pkg_chunk.extend_from_slice(&type_strings);
    pkg_chunk.extend_from_slice(&key_strings);
    pkg_chunk.extend_from_slice(&type_spec);
    pkg_chunk.extend_from_slice(&type_chunk);

    let table_total = 12 + global_pool.len() + pkg_chunk.len();
    let mut out = Vec::with_capacity(table_total);
    push_u16(&mut out, 0x0002);
    push_u16(&mut out, 12);
    push_u32(&mut out, table_total as u32);
    push_u32(&mut out, 1);
    out.extend_from_slice(&global_pool);
    out.extend_from_slice(&pkg_chunk);
    out
}
