//! Cross-platform system accessibility preference probes.
//!
//! macOS exposes Reduce Transparency through Universal Access defaults and
//! Reduce Motion through GPUI's own `reduce_motion` flag. Linux and Windows
//! keep safe opaque/no-animation fallbacks unless the equivalent environment
//! override is set.

/// Returns true when the desktop requests reduced transparency.
pub fn prefers_reduced_transparency() -> bool {
    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("defaults")
            .args(["read", "com.apple.universalaccess", "reduceTransparency"])
            .output()
        {
            return String::from_utf8_lossy(&output.stdout).trim() == "1";
        }
        false
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::env::var("KUBESPARK_REDUCE_TRANSPARENCY")
            .map(|value| matches!(value.as_str(), "1" | "true" | "TRUE"))
            .unwrap_or(false)
    }
}

/// Returns true when the desktop requests reduced motion.
/// GPUI exposes the platform flag through `App::reduce_motion`; this helper
/// covers sessions where the environment override is used instead.
pub fn prefers_reduced_motion() -> bool {
    std::env::var("KUBESPARK_REDUCE_MOTION")
        .map(|value| matches!(value.as_str(), "1" | "true" | "TRUE"))
        .unwrap_or(false)
}
