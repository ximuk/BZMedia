/// 确定性 128 位 GUID 风格 ID，供 Emby 客户端兼容使用。
/// 由两次不同种子的 FNV-1a 64 位哈希拼接而成，无外部依赖，重启后保持稳定。
pub fn stable_guid(input: &str) -> String {
    let hi = fnv1a(0xcbf29ce484222325, input);
    let lo = fnv1a(0x9e3779b97f4a7c15, &format!("bzmedia:{input}"));
    let hex = format!("{hi:016x}{lo:016x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn fnv1a(mut hash: u64, input: &str) -> u64 {
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_is_stable_and_well_formed() {
        let a = stable_guid("library:movies");
        assert_eq!(a, stable_guid("library:movies"));
        assert_ne!(a, stable_guid("library:tv"));
        assert_eq!(a.len(), 36);
        assert_eq!(a.chars().filter(|c| *c == '-').count(), 4);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    }
}
