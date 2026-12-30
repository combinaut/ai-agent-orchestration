use super::*;
use Problem::*;

#[test]
fn each_failure_names_the_next_action() {
    for (issue, text) in [
        (Phone, "switch it on, then scan again"),
        (Port, "port 8765. Close it, then press r"),
        (Replace("target"), "shares target at this address"),
        (Unknown, "public or has a setup orch does not know"),
        (Login("owner"), "Sign in on the phone as owner"),
        (Https, "Click Enable HTTPS"),
        (Changed, "Remove them and pair again?"),
        (Expired, "Press n for a new one"),
        (Damaged("file"), "cannot read file"),
        (Log("file"), "move file away"),
        (Off, "tailscale serve --https=443 off"),
    ] {
        assert!(issue.text().contains(text), "{text}");
    }
}

#[test]
fn pairing_symbol_encodes_only_the_address_and_falls_back_to_text() {
    let url = "https://mac.demo.ts.net";
    let full = pair(url, "2222-2222", 110, 40);
    let second = pair(url, "3333-3333", 110, 40);
    assert_eq!(full.replace("2222-2222", "3333-3333"), second);
    assert!(full.contains(&symbol(url).unwrap()));
    assert!(pair(url, "2222-2222", 28, 10).contains(url));
}

#[test]
fn links_are_fixed() {
    for url in [MAC, DNS, "https://login.tailscale.com/a/abcdef123456"] {
        assert!(allowed(url));
    }
    for url in [
        "https://login.tailscale.com.evil.org/",
        "file:///tmp",
        "https://example.org",
    ] {
        assert!(!allowed(url));
    }
}

#[test]
fn setup_logo_gives_way_to_content() {
    let view = |height| {
        layout(
            "Remote is on",
            "✔ paired",
            "a add a device   q switch off",
            100,
            height,
        )
        .to_string()
    };
    assert!(view(32).contains("▄▀█"));
    assert!(!view(5).contains("▄▀█"));
    assert!(view(5).contains("q switch off"));
}
