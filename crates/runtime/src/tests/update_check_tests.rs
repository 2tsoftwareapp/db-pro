use super::*;

fn release(tag: &str) -> Release {
    Release {
        tag_name: tag.to_owned(),
        html_url: format!("{RELEASE_PAGE_PREFIX}releases/tag/{tag}"),
    }
}

#[test]
fn only_a_higher_version_is_an_update() {
    for tag in ["v0.1.0", "v0.0.9"] {
        assert_eq!(newer_release("0.1.0", release(tag)).expect("readable"), None, "{tag}");
    }
    let update = newer_release("0.1.0", release("v0.10.0"))
        .expect("readable")
        .expect("newer");
    assert_eq!(update.version, "v0.10.0");
}

#[test]
fn an_unreadable_tag_or_a_foreign_page_is_an_error() {
    assert!(newer_release("0.1.0", release("nightly")).is_err());
    let foreign = Release {
        tag_name: "v9.0.0".to_owned(),
        html_url: "https://example.com/download".to_owned(),
    };
    assert!(newer_release("0.1.0", foreign).is_err());
}

#[test]
fn a_release_is_newer_than_its_own_pre_release() {
    let update = newer_release("1.0.0-beta", release("v1.0.0")).expect("readable");
    assert!(update.is_some());
    assert_eq!(newer_release("1.0.0", release("v1.0.0-rc.1")).expect("readable"), None);
    assert_eq!(newer_release("1.0.0+local", release("v1.0.0")).expect("readable"), None);
}
