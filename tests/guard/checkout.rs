pub(super) const CHECKOUT: &[(&str, &str, bool)] = &[
    ("git checkout c && git push", "feat/cart", true),
    ("git checkout c && git push", "main", false),
    ("git checkout '*.rs' && git push", "main", false),
    ("git checkout missing && git push", "main", false),
    ("git checkout -f '*.rs' && git push", "feat/cart", true),
    (
        "git checkout -b fix/z -t origin/main && git push origin HEAD",
        "main",
        true,
    ),
    ("git -C src checkout main && git push", "feat/cart", false),
    ("git checkout main && git -C src push", "feat/cart", false),
    ("git checkout HEAD && git push", "main", false),
    ("git checkout @ && git push origin HEAD", "main", false),
    (
        "git switch main && git checkout -f HEAD && git push",
        "feat/cart",
        false,
    ),
    (
        "git checkout main && git checkout main-only.txt && git push",
        "feat/cart",
        false,
    ),
    ("git checkout feat/remote && git push", "main", true),
    ("git checkout remote && git push", "main", false),
    (
        "git checkout feat/cart && cargo test && git push",
        "main",
        true,
    ),
    (
        "git switch -c fix/n && echo hi > new.txt && git add -A && git push -u origin HEAD",
        "main",
        true,
    ),
    (
        "git switch -c fix/n && git stash pop && git cherry-pick feat/cart && git push",
        "main",
        true,
    ),
    (
        "git switch -c fix/n && bash -c 'git switch main' && git push",
        "main",
        false,
    ),
    (
        "git switch -c fix/n && git branch -M main && git push",
        "main",
        false,
    ),
    ("git switch -c fix/n && echo hi; git push", "main", false),
];
