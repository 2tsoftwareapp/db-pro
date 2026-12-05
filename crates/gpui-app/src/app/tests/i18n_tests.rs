use super::*;

#[test]
fn language_codes_round_trip() {
    for lang in UiLanguage::ALL {
        assert_eq!(UiLanguage::from_code(lang.code()), *lang);
    }
    assert_eq!(UiLanguage::from_code("zh-CN"), UiLanguage::Chinese);
    assert_eq!(UiLanguage::from_code("unknown"), UiLanguage::English);
}

#[test]
fn applying_locale_translates_gpui_keys() {
    UiLanguage::Vietnamese.apply();
    assert_eq!(tr("gpui.section_language"), "Ngôn ngữ");
    UiLanguage::Japanese.apply();
    assert_eq!(tr("gpui.section_language"), "言語");
    UiLanguage::Chinese.apply();
    assert_eq!(tr("gpui.section_language"), "语言");
    UiLanguage::Korean.apply();
    assert_eq!(tr("gpui.section_language"), "언어");
    UiLanguage::English.apply();
    assert_eq!(tr("gpui.section_language"), "Language");
}
