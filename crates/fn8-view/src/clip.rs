//! The choices of Settings > Clip that the panel of a game in Settings > Games shows too
//! (`LENGTHS` and `PROFILES` of `Settings.svelte`): 1 copy for both sections.

use fn8_types::config::EncodeProfile;

/// The choices of `Length` in seconds.
pub const LENGTHS: [u32; 9] = [15, 30, 45, 60, 90, 120, 180, 240, 300];

/// The profiles (WP-E1): the value, the word and the tooltip of each segment.
pub const PROFILES: [(EncodeProfile, &str, &str); 3] = [
    (
        EncodeProfile::Fluid,
        "Fluid",
        "AV1 at 60 fps, and long clips get a smaller picture.",
    ),
    (
        EncodeProfile::Sharp,
        "Sharp",
        "AV1 with the largest picture, and long clips drop to 30 fps.",
    ),
    (
        EncodeProfile::Classic,
        "Classic",
        "H.264 plays on every phone and PC.",
    ),
];

/// The word of `profile` (`Fluid`, `Sharp`, `Classic`).
pub fn profile_word(profile: EncodeProfile) -> &'static str {
    PROFILES
        .iter()
        .find(|(value, _, _)| *value == profile)
        .map_or("Fluid", |(_, word, _)| word)
}

#[cfg(test)]
mod tests {
    use fn8_types::config::ClipConfig;

    use super::*;

    #[test]
    fn the_lengths_rise_and_hold_the_default_length() {
        assert!(LENGTHS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(LENGTHS.contains(&ClipConfig::default().seconds));
    }

    #[test]
    fn each_profile_has_its_word() {
        assert_eq!(profile_word(EncodeProfile::Fluid), "Fluid");
        assert_eq!(profile_word(EncodeProfile::Sharp), "Sharp");
        assert_eq!(profile_word(EncodeProfile::Classic), "Classic");
        assert!(PROFILES.iter().all(|(_, _, tip)| tip.ends_with('.')));
    }
}
