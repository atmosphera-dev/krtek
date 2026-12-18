pub(crate) fn android_release_tag_refs(version: &str) -> [String; 2] {
    [
        format!("refs/tags/v{version}"),
        format!("refs/tags/android/{version}"),
    ]
}

pub(crate) fn matches_release_tag(head: &str, candidates: &[Option<String>]) -> bool {
    candidates.iter().flatten().any(|commit| commit == head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_release_tags_cover_krtek_and_mullvad() {
        assert_eq!(
            android_release_tag_refs("0.1.0"),
            ["refs/tags/v0.1.0", "refs/tags/android/0.1.0"]
        );
        assert_eq!(
            android_release_tag_refs("2026.12"),
            ["refs/tags/v2026.12", "refs/tags/android/2026.12"]
        );
    }

    #[test]
    fn either_release_tag_can_match_head() {
        let head = "0123456789abcdef";
        let other = "fedcba9876543210";

        assert!(matches_release_tag(head, &[Some(head.into()), None]));
        assert!(matches_release_tag(head, &[None, Some(head.into())]));
        assert!(matches_release_tag(
            head,
            &[Some(other.into()), Some(head.into())]
        ));
        assert!(!matches_release_tag(head, &[None, Some(other.into())]));
        assert!(!matches_release_tag(head, &[None, None]));
    }
}
