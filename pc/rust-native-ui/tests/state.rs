use eardrop_native_prototype::state::{Draft, Provider, Page};

#[test]
fn navigation_preserves_each_provider_draft() {
    let mut draft = Draft::default();
    draft.url = "http://localhost:11434/v1".into();
    draft.model = "local-model".into();
    draft.key = "local-secret".into();
    draft.page = Page::Settings;
    draft.select_provider(Provider::Exaone);
    assert_eq!(draft.url, "https://api.exaone.ai/v1");
    assert!(draft.key.is_empty());
    draft.key = "exaone-secret".into();
    draft.page = Page::Results;
    draft.select_provider(Provider::Custom);
    assert_eq!(draft.url, "http://localhost:11434/v1");
    assert_eq!(draft.model, "local-model");
    assert_eq!(draft.key, "local-secret");
    draft.select_provider(Provider::Exaone);
    assert_eq!(draft.key, "exaone-secret");
}

#[test]
fn provider_indices_are_constrained() {
    assert_eq!(Provider::from_index(0), Some(Provider::Custom));
    assert_eq!(Provider::from_index(1), Some(Provider::Exaone));
    assert_eq!(Provider::from_index(2), Some(Provider::Nim));
    assert_eq!(Provider::from_index(3), Some(Provider::OpenRouter));
    assert_eq!(Provider::from_index(4), None);
}
