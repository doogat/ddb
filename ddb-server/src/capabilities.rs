//! Server version and feature-flag set for the capabilities handshake.

/// Feature flags this server supports, in stable order.
pub const FLAGS: &[&str] = &[
    "typed_orderby_base_fields",
    "relation_where_filters",
    "inline_zone_ddl",
    "schema_apply",
    "offline_sdl",
    "capabilities_handshake",
];

/// Server version, fixed at compile time.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Supported feature flags as owned strings, in `FLAGS` order.
pub fn capabilities() -> Vec<String> {
    FLAGS.iter().map(|s| s.to_string()).collect()
}

/// Supported feature flags as a JSON object: `{ "<flag>": true, ... }`.
pub fn capabilities_object() -> serde_json::Map<String, serde_json::Value> {
    FLAGS
        .iter()
        .map(|flag| (flag.to_string(), serde_json::Value::Bool(true)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED_FLAGS: [&str; 6] = [
        "typed_orderby_base_fields",
        "relation_where_filters",
        "inline_zone_ddl",
        "schema_apply",
        "offline_sdl",
        "capabilities_handshake",
    ];

    fn expected_owned() -> Vec<String> {
        EXPECTED_FLAGS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_pin_exact_initial_set_in_stable_order() {
        assert_eq!(FLAGS, &EXPECTED_FLAGS[..]);
    }

    #[test]
    fn capabilities_returns_all_flags_as_owned_strings_in_order() {
        let caps: Vec<String> = capabilities();
        assert_eq!(caps, expected_owned());
    }

    #[test]
    fn capabilities_object_maps_each_of_the_six_flags_to_true() {
        assert_eq!(
            serde_json::Value::Object(capabilities_object()),
            serde_json::json!({
                "typed_orderby_base_fields": true,
                "relation_where_filters": true,
                "inline_zone_ddl": true,
                "schema_apply": true,
                "offline_sdl": true,
                "capabilities_handshake": true,
            })
        );
    }

    #[test]
    fn capabilities_object_keys_equal_flags_and_omit_unsupported_names() {
        let object = capabilities_object();
        let keys: std::collections::BTreeSet<&str> = object.keys().map(String::as_str).collect();
        let flags: std::collections::BTreeSet<&str> = FLAGS.iter().copied().collect();
        assert_eq!(keys, flags);
        // Unsupported means absent, never `false`.
        for near_miss in ["schema", "schema_apply_v2", "offline", "orderby", ""] {
            assert_eq!(object.get(near_miss), None, "unexpected key {near_miss:?}");
        }
    }

    #[test]
    fn version_reports_crate_package_version() {
        let v = version();
        assert!(!v.is_empty());
        assert_eq!(v, env!("CARGO_PKG_VERSION"));
    }
}
