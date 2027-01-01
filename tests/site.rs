//! The website has no build step, so this makes sure that no translation is
//! missing or left over, and that browsers do not mix old and new files.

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

/// A short checksum (FNV-1a) that ignores how Git writes line endings.
fn checksum(text: &str) -> String {
    let hash = text
        .bytes()
        .filter(|b| *b != b'\r')
        .fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
    format!("{hash:08x}")
}

/// Browsers keep files for ten minutes. Without a new address, a new page would
/// be shown with the old style.
#[test]
fn changed_files_get_a_new_address() {
    let page = include_str!("../site/index.html");
    for (name, text) in [
        ("style.css", include_str!("../site/style.css")),
        ("lang.js", include_str!("../site/lang.js")),
        ("site.js", include_str!("../site/site.js")),
    ] {
        let address = format!("\"{name}?v={}\"", checksum(text));
        assert!(
            page.contains(&address),
            "write {address} in site/index.html"
        );
    }
}
