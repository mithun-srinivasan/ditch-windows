//! The website has no build step, so this makes sure that no translation is
//! missing or left over.

/// The parts of `text` between `start` and the next quote.
fn quoted<'a>(text: &'a str, start: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(start)
        .skip(1)
        .filter_map(|s| s.split('"').next())
}

#[test]
fn the_website_is_translated_completely() {
    let page = include_str!("../site/index.html");
    let table = include_str!("../site/lang.js");
    let mut keys: Vec<_> = quoted(page, "data-t=\"").collect();
    assert!(keys.len() > 40);
    // These are used by site.js.
    keys.extend(["copy", "copied", "goes-in", "back-linux", "back-windows"]);
    let languages: Vec<_> = table
        .split("\n  },")
        .filter(|l| l.contains("boxes: ["))
        .collect();
    assert_eq!(languages.len(), 3);
    for language in languages {
        let have: Vec<_> = quoted(language, "\n    \"").collect();
        for key in &keys {
            assert!(have.contains(key), "missing: {key} in {}", &language[..20]);
        }
        for key in &have {
            assert!(keys.contains(key), "no longer used: {key}");
        }
    }
}
