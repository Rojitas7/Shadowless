use serde_json::{json, Value};
use shadowless_update::*;
use std::cell::RefCell;
use std::collections::HashMap;

const TAG: &str = "linux-v0.2.5";
const NAME: &str = "Shadowless-0.2.5-linux-x86_64.AppImage";
fn url(tag: &str, name: &str) -> String { format!("https://github.com/Zefth051/Shadowless/releases/download/{tag}/{name}") }
fn digest(c: char) -> String { format!("sha256:{}", c.to_string().repeat(64)) }
fn release(tag: &str, name: &str, link: &str, digest: Option<String>, size: u64) -> Value {
    let mut asset = json!({"name": name, "size": size, "browser_download_url": link});
    if let Some(d) = digest { asset["digest"] = json!(d); }
    json!({"tag_name": tag, "draft": false, "prerelease": false, "assets": [asset]})
}
fn good() -> Value { release(TAG, NAME, &url(TAG, NAME), Some(digest('a')), 100) }

#[test]
fn sha256_matches_known_vectors() {
    let h = |b: &[u8]| sha256_hex(&mut &b[..]).unwrap();
    assert_eq!(h(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(h(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(h(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(h(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

#[test]
fn selects_only_a_stable_linux_release_newer_than_current() {
    let list = json!([{"tag_name": "v9.0.0", "assets": []}, good()]);
    let found = newest_linux_release(&list, "0.2.4").unwrap();
    assert_eq!((found.version.as_str(), found.size), ("0.2.5", 100));
    assert_eq!(found.sha256, "a".repeat(64));
    assert!(newest_linux_release(&list, "0.2.5").is_none());
    assert!(newest_linux_release(&list, "0.2.6").is_none());
    assert!(newest_linux_release(&list, "garbage").is_none());
    let mut draft = good(); draft["draft"] = json!(true);
    let mut pre = good(); pre["prerelease"] = json!(true);
    assert!(newest_linux_release(&json!([draft]), "0.2.4").is_none());
    assert!(newest_linux_release(&json!([pre]), "0.2.4").is_none());
    let newer = release("linux-v0.2.9", "Shadowless-0.2.9-linux-x86_64.AppImage", &url("linux-v0.2.9", "Shadowless-0.2.9-linux-x86_64.AppImage"), Some(digest('b')), 5);
    assert_eq!(newest_linux_release(&json!([good(), newer, good()]), "0.2.4").unwrap().version, "0.2.9");
}

#[test]
fn rejects_untrusted_urls_names_digests_and_sizes() {
    for bad in [
        "https://github.com/attacker/Shadowless/releases/download/linux-v0.2.5/Shadowless-0.2.5-linux-x86_64.AppImage",
        "http://github.com/Zefth051/Shadowless/releases/download/linux-v0.2.5/Shadowless-0.2.5-linux-x86_64.AppImage",
        "https://github.com:444/Zefth051/Shadowless/releases/download/linux-v0.2.5/Shadowless-0.2.5-linux-x86_64.AppImage",
        "https://user@github.com/Zefth051/Shadowless/releases/download/linux-v0.2.5/Shadowless-0.2.5-linux-x86_64.AppImage",
        "https://github.com/Zefth051/Shadowless/releases/download/linux-v0.2.5/Shadowless-0.2.5-linux-x86_64.AppImage?x=1",
        "https://evil.example/Zefth051/Shadowless/releases/download/linux-v0.2.5/Shadowless-0.2.5-linux-x86_64.AppImage",
    ] {
        assert!(newest_linux_release(&json!([release(TAG, NAME, bad, Some(digest('a')), 100)]), "0.2.4").is_none(), "{bad}");
    }
    let l = url(TAG, NAME);
    assert!(newest_linux_release(&json!([release(TAG, NAME, &l, None, 100)]), "0.2.4").is_none());
    assert!(newest_linux_release(&json!([release(TAG, NAME, &l, Some("sha256:zz".into()), 100)]), "0.2.4").is_none());
    assert!(newest_linux_release(&json!([release(TAG, NAME, &l, Some(digest('a')), 0)]), "0.2.4").is_none());
    assert!(newest_linux_release(&json!([release(TAG, NAME, &l, Some(digest('a')), MAX_ASSET + 1)]), "0.2.4").is_none());
    assert!(newest_linux_release(&json!([release(TAG, "Other.AppImage", &l, Some(digest('a')), 100)]), "0.2.4").is_none());
    assert!(newest_linux_release(&json!([release("linux-v0.2.5-rc1", NAME, &l, Some(digest('a')), 100)]), "0.2.4").is_none());
}

struct Fake { pages: RefCell<Vec<Result<Response, FetchError>>>, seen: RefCell<Vec<String>>, files: HashMap<String, Response> }
impl Transport for Fake {
    fn get(&self, url: &str, _max: usize, _json: bool) -> Result<Response, FetchError> {
        self.seen.borrow_mut().push(url.into());
        if let Some(r) = self.files.get(url) { return Ok(Response { status: r.status, body: r.body.clone(), next_page: false, redirect: r.redirect.clone() }); }
        self.pages.borrow_mut().remove(0)
    }
}
fn page(body: Value, next: bool) -> Result<Response, FetchError> { Ok(Response { status: 200, body: body.to_string().into_bytes(), next_page: next, redirect: None }) }
fn fake(pages: Vec<Result<Response, FetchError>>) -> Fake { Fake { pages: RefCell::new(pages), seen: RefCell::new(vec![]), files: HashMap::new() } }

#[test]
fn check_walks_pages_and_reports_every_failure_kind() {
    assert_eq!(check(&fake(vec![page(json!([]), false)]), "0.2.4"), Check::UpToDate);
    let t = fake(vec![page(json!([good()]), true), page(json!([]), false)]);
    assert!(matches!(check(&t, "0.2.4"), Check::Available(r) if r.version == "0.2.5"));
    assert_eq!(t.seen.borrow().len(), 2);
    let Check::Failed(m) = check(&fake(vec![Err(FetchError::Http(403))]), "0.2.4") else { panic!() };
    assert!(m.contains("403") && m.contains("rate-limited"));
    let Check::Failed(m) = check(&fake(vec![Err(FetchError::Tls("bad cert".into()))]), "0.2.4") else { panic!() };
    assert!(m.contains("TLS") && m.contains("bad cert"));
    let Check::Failed(m) = check(&fake(vec![page(json!({"a": 1}), false)]), "0.2.4") else { panic!() };
    assert!(m.contains("invalid release list"));
    let Check::Failed(m) = check(&fake((0..25).map(|_| page(json!([]), true)).collect()), "0.2.4") else { panic!() };
    assert!(m.contains("Too many release pages"));
}

fn setup(content: &[u8]) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("Shadowless.AppImage");
    std::fs::write(&app, b"original").unwrap();
    let dl = dir.path().join("dl.bin");
    std::fs::write(&dl, content).unwrap();
    (dir, app, dl)
}

#[test]
fn install_verifies_digest_then_replaces_atomically_and_keeps_exec_bit() {
    let (dir, app, dl) = setup(b"new build");
    let good_digest = sha256_hex(&mut &b"new build"[..]).unwrap();
    assert!(install_appimage(&app, &dl, &"0".repeat(64)).unwrap_err().contains("SHA-256"));
    assert_eq!(std::fs::read(&app).unwrap(), b"original");
    install_appimage(&app, &dl, &good_digest.to_uppercase()).unwrap();
    assert_eq!(std::fs::read(&app).unwrap(), b"new build");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; assert!(std::fs::metadata(&app).unwrap().permissions().mode() & 0o100 != 0); }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "no temp left");
}

#[cfg(unix)]
#[test]
fn install_refuses_symlinks_relative_and_missing_targets() {
    let (dir, app, dl) = setup(b"x");
    let d = sha256_hex(&mut &b"x"[..]).unwrap();
    let link = dir.path().join("link.AppImage");
    std::os::unix::fs::symlink(&app, &link).unwrap();
    assert!(install_appimage(&link, &dl, &d).is_err());
    assert!(install_appimage(std::path::Path::new("rel.AppImage"), &dl, &d).is_err());
    assert!(install_appimage(&dir.path().join("none"), &dl, &d).is_err());
    assert!(install_appimage(&app, &dir.path().join("missing"), &d).is_err());
    assert_eq!(std::fs::read(&app).unwrap(), b"original");
}

fn rel_for(content: &[u8]) -> Release {
    Release { version: "0.2.5".into(), url: url(TAG, NAME), sha256: sha256_hex(&mut &content[..]).unwrap(), size: content.len() as u64 }
}
fn ok(body: &[u8]) -> Response { Response { status: 200, body: body.to_vec(), next_page: false, redirect: None } }
fn redirect(to: &str) -> Response { Response { status: 302, body: vec![], next_page: false, redirect: Some(to.into()) } }

#[test]
fn download_follows_only_allowlisted_redirects_and_checks_size_and_digest() {
    let content = b"new build bytes";
    let r = rel_for(content);
    let cdn = "https://release-assets.githubusercontent.com/x/y";
    let mut t = fake(vec![]);
    t.files.insert(r.url.clone(), redirect(cdn));
    t.files.insert(cdn.into(), ok(content));
    let (dir, app, _) = setup(b"");
    download_and_install(&t, &r, &app, dir.path()).unwrap();
    assert_eq!(std::fs::read(&app).unwrap(), content);

    for bad in ["https://evil.example/x", "http://github.com/x", "https://github.com:8443/x", "https://user@github.com/x"] {
        let mut t = fake(vec![]);
        t.files.insert(r.url.clone(), redirect(bad));
        let (dir, app, _) = setup(b"");
        assert!(download_and_install(&t, &r, &app, dir.path()).is_err(), "{bad}");
        assert_eq!(std::fs::read(&app).unwrap(), b"original");
    }
    // wrong size and wrong bytes of the right size
    for body in [&b"short"[..], &b"new build byteX"[..]] {
        let mut t = fake(vec![]);
        t.files.insert(r.url.clone(), ok(body));
        let (dir, app, _) = setup(b"");
        assert!(download_and_install(&t, &r, &app, dir.path()).is_err());
        assert_eq!(std::fs::read(&app).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "download scratch removed (app + fixture only)");
    }
    // a link planted at the scratch download path is never followed (the linked file stays intact)
    #[cfg(unix)]
    {
        let mut t = fake(vec![]);
        t.files.insert(r.url.clone(), ok(content));
        let (dir, app, _) = setup(b"");
        let victim = dir.path().join("victim");
        std::fs::write(&victim, b"keep me").unwrap();
        let planted = dir.path().join(format!("shadowless-update-{}.download", std::process::id()));
        std::os::unix::fs::symlink(&victim, &planted).unwrap();
        assert_eq!(download_and_install(&t, &r, &app, dir.path()).unwrap_err(), "Cannot create a temporary update download.");
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep me");
        assert_eq!(std::fs::read(&app).unwrap(), b"original");
        assert!(std::fs::symlink_metadata(&planted).unwrap().file_type().is_symlink());
    }
    // a caller-forged selection is refused before any request
    let forged = Release { url: "https://github.com/attacker/x".into(), ..r.clone() };
    let t = fake(vec![]);
    let (dir, app, _) = setup(b"");
    assert_eq!(download_and_install(&t, &forged, &app, dir.path()).unwrap_err(), "Invalid update selection.");
    assert!(t.seen.borrow().is_empty());
}

#[test]
fn curl_header_dump_parsing() {
    use shadowless_update::curl::parse_response;
    let r = parse_response(b"HTTP/2 200 \r\nlink: <https://api.github.com/x?page=2>; rel=\"next\"\r\n\r\n[1]").unwrap();
    assert_eq!((r.status, r.next_page, r.body.as_slice()), (200, true, &b"[1]"[..]));
    let r = parse_response(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/2 302\r\nLocation: https://objects.githubusercontent.com/a\r\n\r\n").unwrap();
    assert_eq!((r.status, r.redirect.as_deref(), r.next_page), (302, Some("https://objects.githubusercontent.com/a"), false));
    assert!(parse_response(b"garbage").is_err());
    assert!(!enabled() || cfg!(feature = "public-updates"));
}

#[test]
fn install_reports_phases_in_order_and_stops_at_the_failing_one() {
    let content = b"new build bytes";
    let r = rel_for(content);
    let mut t = fake(vec![]);
    t.files.insert(r.url.clone(), ok(content));
    let (dir, app, _) = setup(b"");
    let mut phases = vec![];
    download_and_install_with(&t, &r, &app, dir.path(), &mut |p| phases.push(p)).unwrap();
    assert_eq!(phases, [Phase::Downloading, Phase::Verifying, Phase::Installing]);

    let mut t = fake(vec![]);
    t.files.insert(r.url.clone(), ok(b"new build byteX"));
    let (dir, app, _) = setup(b"");
    let mut phases = vec![];
    assert!(download_and_install_with(&t, &r, &app, dir.path(), &mut |p| phases.push(p)).is_err());
    assert_eq!(phases, [Phase::Downloading, Phase::Verifying], "a digest mismatch never reaches the install step");
    assert_eq!(std::fs::read(&app).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn install_rejects_group_or_other_writable_directory() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, app, dl) = setup(b"new build");
    let digest = sha256_hex(&mut &b"new build"[..]).unwrap();
    for mode in [0o2775, 0o707] {
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode)).unwrap();
        let result = install_appimage(&app, &dl, &digest);
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        assert_eq!(std::fs::read(&app).unwrap(), b"original");
    }
}

#[test]
fn install_does_not_unlink_an_existing_temp() {
    let (dir, app, dl) = setup(b"new build");
    let temp = dir.path().join(format!(".Shadowless.AppImage.update-{}", std::process::id()));
    std::fs::write(&temp, b"another writer").unwrap();
    let digest = sha256_hex(&mut &b"new build"[..]).unwrap();
    assert!(install_appimage(&app, &dl, &digest).is_err());
    assert_eq!(std::fs::read(&temp).unwrap(), b"another writer");
    assert_eq!(std::fs::read(&app).unwrap(), b"original");
}

#[test]
fn version_build_comparison_supports_independent_platform_hotfixes() {
    use shadowless_update::manifest::is_newer;
    assert!(is_newer("0.4.1", 1, "0.4.1", 2));
    assert!(!is_newer("0.4.1", 2, "0.4.1", 2));
    assert!(!is_newer("0.4.1", 3, "0.4.1", 2));
    assert!(is_newer("0.4.1", 9, "0.4.2", 1));
    assert!(!is_newer("0.4.2", 1, "0.4.1", 99));
}

#[test]
fn linux_manifest_delta_install_and_automatic_full_fallback() {
    use shadowless_update::manifest::{AssetSpec, DeltaSpec, LinuxChannelUpdate};
    use std::process::Command;
    if Command::new("zstd").arg("--version").output().is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let app = dir.path().join("Shadowless.AppImage");
    let old_bytes = b"linux-appimage-build-1-shared-body-0123456789abcdef0123456789abcdef".to_vec();
    let new_bytes = b"linux-appimage-build-2-shared-body-0123456789abcdef0123456789abcdef-hotfix".to_vec();
    std::fs::write(&app, &old_bytes).unwrap();

    let old_tmp = dir.path().join("old.bin");
    let new_tmp = dir.path().join("new.bin");
    let delta_tmp = dir.path().join("delta.zst");
    std::fs::write(&old_tmp, &old_bytes).unwrap();
    std::fs::write(&new_tmp, &new_bytes).unwrap();
    let st = Command::new("zstd")
        .args(["-q", "-f", "-3", "--long=27"])
        .arg(format!("--patch-from={}", old_tmp.display()))
        .arg(&new_tmp)
        .arg("-o")
        .arg(&delta_tmp)
        .status()
        .unwrap();
    assert!(st.success());
    let delta_bytes = std::fs::read(&delta_tmp).unwrap();

    let full_url = "https://github.com/Zefth051/Shadowless/releases/download/linux-v0.4.1/Shadowless-0.4.1-linux-x86_64.AppImage".to_string();
    let delta_url = "https://github.com/Zefth051/Shadowless/releases/download/linux-v0.4.1/Shadowless-0.4.1-b1-to-b2.delta.zst".to_string();
    let update = LinuxChannelUpdate {
        version: "0.4.1".into(),
        build: 2,
        full: AssetSpec {
            url: full_url.clone(),
            sha256: sha256_hex(&mut &new_bytes[..]).unwrap(),
            size: new_bytes.len() as u64,
        },
        deltas: vec![DeltaSpec {
            from_sha256: sha256_hex(&mut &old_bytes[..]).unwrap(),
            url: delta_url.clone(),
            sha256: sha256_hex(&mut &delta_bytes[..]).unwrap(),
            size: delta_bytes.len() as u64,
        }],
    };

    // 1) Delta path succeeds without downloading full AppImage.
    let mut t = fake(vec![]);
    t.files.insert(delta_url.clone(), ok(&delta_bytes));
    let kind = download_and_install_linux_manifest(&t, &update, &app, dir.path(), &mut |_| {}).unwrap();
    assert_eq!(kind, DownloadKind::Delta);
    assert_eq!(std::fs::read(&app).unwrap(), new_bytes);

    // 2) Tampered delta automatically falls back to full AppImage.
    std::fs::write(&app, &old_bytes).unwrap();
    let mut tampered = delta_bytes.clone();
    tampered[0] ^= 0xFF;
    let mut t = fake(vec![]);
    t.files.insert(delta_url, ok(&tampered));
    t.files.insert(full_url, ok(&new_bytes));
    let kind = download_and_install_linux_manifest(&t, &update, &app, dir.path(), &mut |_| {}).unwrap();
    assert_eq!(kind, DownloadKind::Full);
    assert_eq!(std::fs::read(&app).unwrap(), new_bytes);
}

#[test]
fn manifest_check_falls_back_to_legacy_releases_api_when_manifest_missing() {
    let manifest_url = shadowless_update::manifest::DEFAULT_MANIFEST_URL;
    let mut t = fake(vec![Ok(Response {
        status: 200,
        body: b"[]".to_vec(),
        next_page: false,
        redirect: None,
    })]);
    t.files.insert(manifest_url.into(), Response { status: 404, body: vec![], next_page: false, redirect: None });
    assert_eq!(
        check_manifest_linux(&t, manifest_url, "0.4.1", 1, None),
        ManifestCheck::UpToDate
    );
}
