//! `outdated` / `audit` / `dedupe` / `prune` against in-memory registries.
//! No network: npm and JSR metadata come from mocks, audit HTTP from a
//! mock [`AuditClient`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha512};
use vaeljs_npm::{
    AuditClient, AuditLevel, AuditOptions, AuditSource, DedupeOptions, GithubPackageClient,
    JsrFetchError, JsrRegistry, LOCKFILE_NAME, LOCKFILE_VERSION_V2, LockedJsrPackage,
    LockedPackage, Lockfile, NpmRegistry, OutdatedOptions, PackageName, Packument, PackumentDist,
    PackumentVersion, PruneOptions, ResolverError, audit_project, dedupe_project, outdated_project,
    prune_project,
};
use vaeljs_remote::jsr::{PackageId, PackageVersion};

struct MockRegistry {
    origin: String,
    packages: BTreeMap<String, Packument>,
    tarballs: BTreeMap<String, Vec<u8>>,
}

impl MockRegistry {
    fn new() -> Self {
        Self {
            origin: "https://registry.npmjs.org".to_owned(),
            packages: BTreeMap::new(),
            tarballs: BTreeMap::new(),
        }
    }

    fn publish_version(
        &mut self,
        name: &str,
        version: &str,
        pkg_json: &str,
        files: &[(&str, &str)],
        deps: &[(&str, &str)],
    ) {
        let (tgz, sri) = build_tgz(pkg_json, files);
        let url = format!("{}/{name}/-/{name}-{version}.tgz", self.origin);
        self.tarballs.insert(url.clone(), tgz);
        let pack = self
            .packages
            .entry(name.to_owned())
            .or_insert_with(|| Packument {
                name: name.to_owned(),
                dist_tags: BTreeMap::new(),
                versions: BTreeMap::new(),
            });
        pack.versions.insert(
            version.to_owned(),
            PackumentVersion {
                version: version.to_owned(),
                dist: PackumentDist {
                    tarball: url,
                    integrity: Some(sri),
                    shasum: None,
                },
                dependencies: deps
                    .iter()
                    .map(|(n, r)| ((*n).to_owned(), (*r).to_owned()))
                    .collect(),
                optional_dependencies: BTreeMap::new(),
                peer_dependencies: BTreeMap::new(),
                peer_dependencies_meta: BTreeMap::new(),
                os: None,
                cpu: None,
                libc: None,
            },
        );
        pack.dist_tags
            .insert("latest".to_owned(), version.to_owned());
    }
}

impl NpmRegistry for MockRegistry {
    fn registry_origin(&self) -> &str {
        &self.origin
    }

    fn fetch_packument(&self, package_name: &PackageName) -> Result<Packument, ResolverError> {
        self.packages
            .get(package_name.as_str())
            .cloned()
            .ok_or_else(|| ResolverError::Registry {
                package: package_name.to_string(),
                reason: "HTTP 404".to_owned(),
            })
    }

    fn fetch_tarball(&self, tarball_url: &str, _integrity: &str) -> Result<Vec<u8>, ResolverError> {
        self.tarballs
            .get(tarball_url)
            .cloned()
            .ok_or_else(|| ResolverError::Registry {
                package: "<tarball>".to_owned(),
                reason: "HTTP 404".to_owned(),
            })
    }
}

struct MockJsr {
    meta: String,
}

impl JsrRegistry for MockJsr {
    fn package_metadata(&self, _package: &PackageId) -> Result<Vec<u8>, JsrFetchError> {
        Ok(self.meta.clone().into_bytes())
    }

    fn version_metadata(&self, _package: &PackageVersion) -> Result<Vec<u8>, JsrFetchError> {
        Err(JsrFetchError::NotFound)
    }

    fn file(&self, _package: &PackageVersion, _path: &str) -> Result<Vec<u8>, JsrFetchError> {
        Err(JsrFetchError::NotFound)
    }
}

struct MockAudit {
    registry_response: Vec<u8>,
    osv_response: Vec<u8>,
    osv_detail_response: Vec<u8>,
    osv_pages: Mutex<Vec<Vec<u8>>>,
    calls: Mutex<Vec<(String, String)>>,
}

impl MockAudit {
    fn new(registry_response: &str, osv_response: &str) -> Self {
        Self::with_osv_detail(registry_response, osv_response, OSV_DETAIL_RESPONSE)
    }

    fn with_osv_detail(
        registry_response: &str,
        osv_response: &str,
        osv_detail_response: &str,
    ) -> Self {
        Self {
            registry_response: registry_response.as_bytes().to_vec(),
            osv_response: osv_response.as_bytes().to_vec(),
            osv_detail_response: osv_detail_response.as_bytes().to_vec(),
            osv_pages: Mutex::new(Vec::new()),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn with_osv_pages(pages: &[&str]) -> Self {
        Self {
            osv_pages: Mutex::new(pages.iter().map(|page| page.as_bytes().to_vec()).collect()),
            ..Self::with_osv_detail("", "", OSV_DETAIL_RESPONSE)
        }
    }
}

impl AuditClient for MockAudit {
    fn post_json(&self, url: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
        self.calls
            .lock()
            .unwrap()
            .push((url.to_owned(), String::from_utf8_lossy(body).into_owned()));
        if url.ends_with("/-/npm/v1/security/advisories/bulk") {
            Ok((200, self.registry_response.clone()))
        } else {
            let mut pages = self.osv_pages.lock().unwrap();
            if !pages.is_empty() {
                Ok((200, pages.remove(0)))
            } else {
                Ok((200, self.osv_response.clone()))
            }
        }
    }

    fn post_json_unauthenticated(&self, url: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
        // The mock distinguishes endpoints by URL suffix, not auth, so the
        // unauthenticated path shares the same handler (explicit override;
        // the trait default now fails closed).
        self.post_json(url, body)
    }

    fn get_json_unauthenticated(&self, url: &str) -> Result<(u16, Vec<u8>), String> {
        self.calls
            .lock()
            .unwrap()
            .push((url.to_owned(), "GET".to_owned()));
        Ok((200, self.osv_detail_response.clone()))
    }
}

fn build_tgz(pkg_json: &str, files: &[(&str, &str)]) -> (Vec<u8>, String) {
    let mut entries = vec![("package.json", pkg_json)];
    entries.extend_from_slice(files);
    let mut tar = Vec::new();
    for (rel, body) in entries {
        let name = format!("package/{rel}");
        let bytes = body.as_bytes();
        tar.extend_from_slice(&tar_header(&name, b'0', bytes.len()));
        tar.extend_from_slice(bytes);
        let pad = (512 - (bytes.len() % 512)) % 512;
        tar.resize(tar.len() + pad, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&tar).unwrap();
    let tgz = gz.finish().unwrap();
    let sri = format!("sha512-{}", BASE64_STANDARD.encode(Sha512::digest(&tgz)));
    (tgz, sri)
}

fn tar_header(name: &str, typeflag: u8, size: usize) -> [u8; 512] {
    let mut header = [0u8; 512];
    let name_bytes = name.as_bytes();
    header[..name_bytes.len().min(100)].copy_from_slice(&name_bytes[..name_bytes.len().min(100)]);
    header[100..108].copy_from_slice(b"0000644\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    let size_str = format!("{size:011o}\0");
    header[124..136].copy_from_slice(size_str.as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[148..156].copy_from_slice(b"        ");
    header[156] = typeflag;
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
    let csum = format!("{sum:06o}\0 ");
    header[148..156].copy_from_slice(csum.as_bytes());
    header
}

fn locked(version: &str, deps: &[(&str, &str)]) -> LockedPackage {
    LockedPackage {
        version: version.to_owned(),
        integrity: format!("sha256-{}", "a".repeat(64)),
        tree_sha256: None,
        tarball_url: format!("https://registry.npmjs.org/pkg/-/pkg-{version}.tgz"),
        dependencies: deps
            .iter()
            .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
            .collect(),
    }
}

fn write_project(dir: &Path, manifest: &str, lock: &Lockfile) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("vael.jsonc"), manifest).unwrap();
    lock.write_atomic(&dir.join(LOCKFILE_NAME)).unwrap();
}

fn hello_registry() -> MockRegistry {
    let mut registry = MockRegistry::new();
    registry.publish_version(
        "hello-vael",
        "1.0.0",
        r#"{"name":"hello-vael","version":"1.0.0","type":"module","exports":"./index.js"}"#,
        &[("index.js", "export const v = 1;\n")],
        &[],
    );
    registry.publish_version(
        "hello-vael",
        "1.2.0",
        r#"{"name":"hello-vael","version":"1.2.0","type":"module","exports":"./index.js"}"#,
        &[("index.js", "export const v = 2;\n")],
        &[],
    );
    registry
}

fn hello_project(dir: &Path) {
    let mut lock = Lockfile::new();
    lock.version = LOCKFILE_VERSION_V2;
    lock.specifiers.insert(
        "hello-vael@^1.0.0".to_owned(),
        "hello-vael@1.0.0".to_owned(),
    );
    lock.packages
        .insert("hello-vael@1.0.0".to_owned(), locked("1.0.0", &[]));
    write_project(
        dir,
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"hello-vael\": \"npm:hello-vael@^1.0.0\"\n  }\n}\n",
        &lock,
    );
}

#[test]
fn outdated_reports_npm_wanted_and_latest_with_table_and_json() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    hello_project(&dir);
    let registry = hello_registry();

    let report = outdated_project(
        &OutdatedOptions {
            cwd: dir.clone(),
            ..Default::default()
        },
        Some(&registry),
        None::<&dyn JsrRegistry>,
    )
    .unwrap();
    assert!(report.has_outdated());
    assert_eq!(report.outdated.len(), 1);
    let entry = &report.outdated[0];
    assert_eq!(entry.name, "hello-vael");
    assert_eq!(entry.current.as_deref(), Some("1.0.0"));
    assert_eq!(entry.wanted, "1.2.0");
    assert_eq!(entry.latest, "1.2.0");
    assert_eq!(entry.registry, "https://registry.npmjs.org");
    for needle in [
        "Package",
        "Current",
        "Wanted",
        "Latest",
        "Registry",
        "hello-vael",
        "1.0.0",
        "1.2.0",
    ] {
        assert!(
            report.stdout.contains(needle),
            "stdout lacks {needle}: {}",
            report.stdout
        );
    }

    let json_report = outdated_project(
        &OutdatedOptions {
            cwd: dir.clone(),
            json: true,
            ..Default::default()
        },
        Some(&registry),
        None::<&dyn JsrRegistry>,
    )
    .unwrap();
    let value: serde_json::Value = serde_json::from_str(&json_report.stdout).unwrap();
    let array = value.as_array().unwrap();
    assert_eq!(array.len(), 1);
    assert_eq!(array[0]["name"], "hello-vael");
    assert_eq!(array[0]["current"], "1.0.0");
    assert_eq!(array[0]["wanted"], "1.2.0");
    assert_eq!(array[0]["latest"], "1.2.0");
}

#[test]
fn outdated_up_to_date_has_no_entries() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    hello_project(&dir);
    let mut registry = MockRegistry::new();
    registry.publish_version(
        "hello-vael",
        "1.0.0",
        r#"{"name":"hello-vael","version":"1.0.0","type":"module","exports":"./index.js"}"#,
        &[("index.js", "export const v = 1;\n")],
        &[],
    );
    let report = outdated_project(
        &OutdatedOptions {
            cwd: dir,
            ..Default::default()
        },
        Some(&registry),
        None::<&dyn JsrRegistry>,
    )
    .unwrap();
    assert!(!report.has_outdated());
    assert!(report.stdout.contains("up to date"), "{}", report.stdout);
}

#[test]
fn outdated_reports_jsr_packages() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    let mut lock = Lockfile::new();
    lock.version = LOCKFILE_VERSION_V2;
    lock.jsr.specifiers.insert(
        "@scope/pkg@^1.0.0".to_owned(),
        "@scope/pkg@1.0.0".to_owned(),
    );
    lock.jsr.packages.insert(
        "@scope/pkg@1.0.0".to_owned(),
        LockedJsrPackage {
            version: "1.0.0".to_owned(),
            meta_sha256: "a".repeat(64),
            version_meta_sha256: "b".repeat(64),
            exports: BTreeMap::new(),
            files: BTreeMap::new(),
            dependencies: Default::default(),
        },
    );
    write_project(
        &dir,
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"@scope/pkg\": \"jsr:@scope/pkg@^1.0.0\"\n  }\n}\n",
        &lock,
    );
    let jsr = MockJsr {
        meta: r#"{"scope":"scope","name":"pkg","versions":{"1.0.0":{},"1.1.0":{}}}"#.to_owned(),
    };
    let report = outdated_project(
        &OutdatedOptions {
            cwd: dir,
            ..Default::default()
        },
        None::<&MockRegistry>,
        Some(&jsr as &dyn JsrRegistry),
    )
    .unwrap();
    assert!(report.has_outdated());
    let entry = &report.outdated[0];
    assert_eq!(entry.name, "@scope/pkg");
    assert_eq!(entry.current.as_deref(), Some("1.0.0"));
    assert_eq!(entry.wanted, "1.1.0");
    assert_eq!(entry.latest, "1.1.0");
    assert_eq!(entry.registry, "https://jsr.io");
}

// Real npm bulk-advisory wire format: `{ "<pkg>": [ { id, url, title,
// severity, vulnerable_versions } ] }`.
const REGISTRY_AUDIT_RESPONSE: &str = r#"{"hello-vael":[{"id":1001,"url":"https://example.test/adv/1001","title":"Bad thing","severity":"high","vulnerable_versions":"<1.0.1"}]}"#;

// Real OSV querybatch wire format: minimal vulns only (id + modified).
const OSV_AUDIT_RESPONSE: &str =
    r#"{"results":[{"vulns":[{"id":"GHSA-xxxx-yyyy-zzzz","modified":"2024-01-01T00:00:00Z"}]}]}"#;

// Real OSV vulnerability detail (`GET /v1/vulns/<id>`).
const OSV_DETAIL_RESPONSE: &str =
    r#"{"id":"GHSA-xxxx-yyyy-zzzz","summary":"oops","database_specific":{"severity":"MODERATE"}}"#;

#[test]
fn audit_registry_bulk_honors_threshold_and_json() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    hello_project(&dir);
    let client = MockAudit::new(REGISTRY_AUDIT_RESPONSE, OSV_AUDIT_RESPONSE);

    let failed = audit_project(
        &AuditOptions {
            cwd: dir.clone(),
            level: AuditLevel::Low,
            ..Default::default()
        },
        Some(&client as &dyn AuditClient),
    )
    .unwrap();
    assert!(failed.meets_threshold());
    assert_eq!(failed.advisories.len(), 1);
    assert_eq!(failed.advisories[0].severity, "high");
    assert_eq!(failed.advisories[0].id, "1001");
    assert!(failed.stdout.contains("high"), "{}", failed.stdout);
    let calls = client.calls.lock().unwrap();
    assert!(
        calls[0].0.ends_with("/-/npm/v1/security/advisories/bulk"),
        "{}",
        calls[0].0
    );
    // Flat map request: `{ "<pkg>": ["<locked version>"] }`, no tree.
    let sent: serde_json::Value = serde_json::from_str(&calls[0].1).unwrap();
    assert_eq!(sent["hello-vael"], serde_json::json!(["1.0.0"]), "{sent}");
    assert!(sent.get("tree").is_none(), "{sent}");
    drop(calls);

    let passing = audit_project(
        &AuditOptions {
            cwd: dir.clone(),
            level: AuditLevel::Critical,
            json: true,
            ..Default::default()
        },
        Some(&client as &dyn AuditClient),
    )
    .unwrap();
    assert!(!passing.meets_threshold());
    let value: serde_json::Value = serde_json::from_str(&passing.stdout).unwrap();
    assert_eq!(value["advisories"][0]["severity"], "high");
    assert_eq!(value["advisories"][0]["package"], "hello-vael");
    assert_eq!(value["failed"], false);
}

#[test]
fn audit_osv_mock_honors_threshold() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    hello_project(&dir);
    let client = MockAudit::new(REGISTRY_AUDIT_RESPONSE, OSV_AUDIT_RESPONSE);
    let options = AuditOptions {
        cwd: dir.clone(),
        source: AuditSource::Osv,
        osv_url: "https://osv.example.test/v1/querybatch".to_owned(),
        level: AuditLevel::Low,
        ..Default::default()
    };
    let failed = audit_project(&options, Some(&client as &dyn AuditClient)).unwrap();
    assert!(failed.meets_threshold());
    assert_eq!(failed.advisories[0].id, "GHSA-xxxx-yyyy-zzzz");
    assert_eq!(failed.advisories[0].severity, "moderate");
    assert_eq!(failed.advisories[0].package, "hello-vael");
    {
        let calls = client.calls.lock().unwrap();
        assert_eq!(calls[0].0, "https://osv.example.test/v1/querybatch");
        // Detail fetch: unauthenticated GET /v1/vulns/<id> on the OSV base.
        assert!(
            calls
                .iter()
                .any(|(url, _)| url == "https://osv.example.test/v1/vulns/GHSA-xxxx-yyyy-zzzz"),
            "{calls:?}"
        );
    }

    let passing = audit_project(
        &AuditOptions {
            level: AuditLevel::High,
            ..options
        },
        Some(&client as &dyn AuditClient),
    )
    .unwrap();
    assert!(!passing.meets_threshold());
}

#[test]
fn audit_empty_project_needs_no_client() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    write_project(&dir, "{\n  \"name\": \"@app/demo\"\n}\n", &Lockfile::new());
    let report = audit_project(
        &AuditOptions {
            cwd: dir,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(!report.meets_threshold());
    assert!(report.advisories.is_empty());
}

fn dedupe_registry() -> MockRegistry {
    let mut registry = MockRegistry::new();
    for version in ["1.0.0", "1.1.0"] {
        registry.publish_version(
            "shared",
            version,
            &format!(
                r#"{{"name":"shared","version":"{version}","type":"module","exports":"./index.js"}}"#
            ),
            &[("index.js", "export const v = 1;\n")],
            &[],
        );
    }
    for name in ["a-pkg", "b-pkg"] {
        registry.publish_version(
            name,
            "1.0.0",
            &format!(
                r#"{{"name":"{name}","version":"1.0.0","type":"module","exports":"./index.js","dependencies":{{"shared":"^1.0.0"}}}}"#
            ),
            &[("index.js", "export const v = 1;\n")],
            &[("shared", "^1.0.0")],
        );
    }
    registry
}

fn dedupe_project_with_old_lock(dir: &Path) {
    let mut lock = Lockfile::new();
    lock.version = LOCKFILE_VERSION_V2;
    lock.specifiers
        .insert("a-pkg@1.0.0".to_owned(), "a-pkg@1.0.0".to_owned());
    lock.specifiers
        .insert("b-pkg@1.0.0".to_owned(), "b-pkg@1.0.0".to_owned());
    lock.specifiers
        .insert("shared@^1.0.0".to_owned(), "shared@1.0.0".to_owned());
    lock.packages.insert(
        "a-pkg@1.0.0".to_owned(),
        locked("1.0.0", &[("shared", "shared@1.0.0")]),
    );
    lock.packages.insert(
        "b-pkg@1.0.0".to_owned(),
        locked("1.0.0", &[("shared", "shared@1.1.0")]),
    );
    lock.packages
        .insert("shared@1.0.0".to_owned(), locked("1.0.0", &[]));
    lock.packages
        .insert("shared@1.1.0".to_owned(), locked("1.1.0", &[]));
    write_project(
        dir,
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"a-pkg\": \"npm:a-pkg@1.0.0\",\n    \"b-pkg\": \"npm:b-pkg@1.0.0\"\n  }\n}\n",
        &lock,
    );
}

fn shared_versions(lock: &Lockfile) -> BTreeSet<String> {
    lock.packages
        .iter()
        .filter(|(key, _)| {
            key.rsplit_once('@')
                .is_some_and(|(name, _)| name == "shared")
        })
        .map(|(_, pkg)| pkg.version.clone())
        .collect()
}

#[test]
fn dedupe_collapses_duplicate_compatible_versions() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    dedupe_project_with_old_lock(&dir);
    let cache = root.path().join("cache");
    let registry = dedupe_registry();
    let report = dedupe_project(
        &DedupeOptions {
            cwd: dir.clone(),
            cache_root: cache,
            ..Default::default()
        },
        Some(&registry),
        None::<&dyn JsrRegistry>,
        None::<&dyn GithubPackageClient>,
    )
    .unwrap();
    assert_eq!(report.removed_duplicates, 1, "{}", report.stdout);
    assert!(
        report.stdout.contains("removed 1 duplicate"),
        "{}",
        report.stdout
    );
    let lock = Lockfile::read_from_path(&dir.join(LOCKFILE_NAME)).unwrap();
    assert_eq!(
        shared_versions(&lock),
        BTreeSet::from(["1.1.0".to_owned()]),
        "{lock:?}"
    );
    assert_eq!(
        lock.packages["a-pkg@1.0.0"]
            .dependencies
            .get("shared")
            .map(String::as_str),
        Some("shared@1.1.0")
    );
}

#[test]
fn dedupe_dry_run_leaves_lockfile_untouched_and_offline_skips_unverified_transitive() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    dedupe_project_with_old_lock(&dir);
    let cache = root.path().join("cache");
    let before = fs::read(dir.join(LOCKFILE_NAME)).unwrap();
    let registry = dedupe_registry();
    let dry = dedupe_project(
        &DedupeOptions {
            cwd: dir.clone(),
            cache_root: cache.clone(),
            dry_run: true,
            ..Default::default()
        },
        Some(&registry),
        None::<&dyn JsrRegistry>,
        None::<&dyn GithubPackageClient>,
    )
    .unwrap();
    assert_eq!(dry.removed_duplicates, 1);
    assert_eq!(fs::read(dir.join(LOCKFILE_NAME)).unwrap(), before);

    // Offline path must NOT rewrite the transitive a-pkg/b-pkg -> shared
    // edges here: their ranges cannot be verified from this fabricated
    // lockfile (fake integrities, no CAS trees), so no collapse happens.
    let offline = dedupe_project(
        &DedupeOptions {
            cwd: dir.clone(),
            cache_root: cache,
            offline: true,
            ..Default::default()
        },
        None::<&MockRegistry>,
        None::<&dyn JsrRegistry>,
        None::<&dyn GithubPackageClient>,
    )
    .unwrap();
    assert_eq!(offline.removed_duplicates, 0, "{}", offline.stdout);
    let lock = Lockfile::read_from_path(&dir.join(LOCKFILE_NAME)).unwrap();
    assert_eq!(
        shared_versions(&lock),
        BTreeSet::from(["1.0.0".to_owned(), "1.1.0".to_owned()])
    );
}

#[test]
fn prune_drops_orphaned_entries_and_leaves_manifest_untouched() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    let mut lock = Lockfile::new();
    lock.version = LOCKFILE_VERSION_V2;
    lock.specifiers.insert(
        "hello-vael@^1.0.0".to_owned(),
        "hello-vael@1.0.0".to_owned(),
    );
    lock.specifiers
        .insert("orphan@9.9.9".to_owned(), "orphan@9.9.9".to_owned());
    lock.packages
        .insert("hello-vael@1.0.0".to_owned(), locked("1.0.0", &[]));
    lock.packages
        .insert("orphan@9.9.9".to_owned(), locked("9.9.9", &[]));
    write_project(
        &dir,
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"hello-vael\": \"npm:hello-vael@^1.0.0\"\n  }\n}\n",
        &lock,
    );
    let cache = root.path().join("cache");
    let manifest_before = fs::read(dir.join("vael.jsonc")).unwrap();
    let lock_before = fs::read(dir.join(LOCKFILE_NAME)).unwrap();

    let dry = prune_project(&PruneOptions {
        cwd: dir.clone(),
        cache_root: cache.clone(),
        dry_run: true,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(dry.pruned, 1, "{}", dry.stdout);
    assert_eq!(fs::read(dir.join(LOCKFILE_NAME)).unwrap(), lock_before);

    let report = prune_project(&PruneOptions {
        cwd: dir.clone(),
        cache_root: cache,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(report.pruned, 1, "{}", report.stdout);
    assert!(
        report.stdout.contains("pruned 1 lockfile entries"),
        "{}",
        report.stdout
    );
    assert_eq!(fs::read(dir.join("vael.jsonc")).unwrap(), manifest_before);
    let lock = Lockfile::read_from_path(&dir.join(LOCKFILE_NAME)).unwrap();
    assert!(lock.packages.contains_key("hello-vael@1.0.0"));
    assert!(!lock.packages.contains_key("orphan@9.9.9"));
    assert!(!lock.specifiers.contains_key("orphan@9.9.9"));
}

#[test]
fn outdated_without_metadata_fails_loudly() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    hello_project(&dir);
    // No registry client at all (e.g. --offline with nothing cached):
    // must error, never report "up to date" on unknown data.
    let result = outdated_project(
        &OutdatedOptions {
            cwd: dir,
            offline: true,
            ..Default::default()
        },
        None::<&MockRegistry>,
        None::<&dyn JsrRegistry>,
    );
    let err = result.expect_err("metadata unavailable must fail");
    assert!(err.to_string().contains("metadata unavailable"), "{err}");
}

#[test]
fn audit_without_lockfile_but_with_dependencies_fails_loudly() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("vael.jsonc"),
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"hello-vael\": \"npm:hello-vael@^1.0.0\"\n  }\n}\n",
    )
    .unwrap();
    // No vael.lock at all.
    let client = MockAudit::new(REGISTRY_AUDIT_RESPONSE, OSV_AUDIT_RESPONSE);
    let err = audit_project(
        &AuditOptions {
            cwd: dir,
            ..Default::default()
        },
        Some(&client as &dyn AuditClient),
    )
    .expect_err("audit on an unlocked project must fail");
    assert!(err.to_string().contains("vjs install"), "{err}");
    assert!(client.calls.lock().unwrap().is_empty());
}

#[test]
fn audit_osv_follows_pagination_and_deduplicates_detail_fetch() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    // Two locked packages => two OSV queries on the first batch. Only the
    // second query (`second-pkg`) paginates; `first-pkg` completes on page
    // one and must be omitted from the second batch.
    let mut lock = Lockfile::new();
    lock.version = LOCKFILE_VERSION_V2;
    lock.specifiers
        .insert("first-pkg@^1.0.0".to_owned(), "first-pkg@1.0.0".to_owned());
    lock.specifiers.insert(
        "second-pkg@^1.0.0".to_owned(),
        "second-pkg@1.0.0".to_owned(),
    );
    lock.packages
        .insert("first-pkg@1.0.0".to_owned(), locked("1.0.0", &[]));
    lock.packages
        .insert("second-pkg@1.0.0".to_owned(), locked("1.0.0", &[]));
    write_project(
        &dir,
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"first-pkg\": \"npm:first-pkg@^1.0.0\",\n    \"second-pkg\": \"npm:second-pkg@^1.0.0\"\n  }\n}\n",
        &lock,
    );
    // Results are positional, in query order (`first-pkg`, then
    // `second-pkg`): the first result has no `next_page_token` (already
    // completed, no vulns), the second carries the token. Page two answers
    // only the still-active query, with the same vuln id again.
    let client = MockAudit::with_osv_pages(&[
        r#"{"results":[{},{"vulns":[{"id":"GHSA-xxxx-yyyy-zzzz","modified":"2024-01-01T00:00:00Z"}],"next_page_token":"page2"}]}"#,
        r#"{"results":[{"vulns":[{"id":"GHSA-xxxx-yyyy-zzzz","modified":"2024-01-01T00:00:00Z"}]}]}"#,
    ]);
    let report = audit_project(
        &AuditOptions {
            cwd: dir,
            source: AuditSource::Osv,
            osv_url: "https://osv.example.test/v1/querybatch".to_owned(),
            level: AuditLevel::Low,
            ..Default::default()
        },
        Some(&client as &dyn AuditClient),
    )
    .unwrap();
    assert!(report.meets_threshold());
    assert_eq!(report.advisories.len(), 1, "{report:?}");
    assert_eq!(report.advisories[0].package, "second-pkg", "{report:?}");
    let calls = client.calls.lock().unwrap();
    let posts: Vec<&str> = calls
        .iter()
        .map(|(url, _)| url.as_str())
        .filter(|url| url.ends_with("querybatch"))
        .collect();
    assert_eq!(posts.len(), 2, "{calls:?}");
    assert!(calls[1].1.contains("page2"), "{calls:?}");
    // The first batch started with two queries, neither carrying a token.
    let first: serde_json::Value = serde_json::from_str(&calls[0].1).unwrap();
    let first_queries = first["queries"].as_array().unwrap();
    assert_eq!(first_queries.len(), 2, "{first}");
    assert!(
        first_queries
            .iter()
            .all(|query| query.get("page_token").is_none()),
        "{first}"
    );
    // Per OSV protocol the token travels inside the individual query
    // object (not at the batch root), and only the paginating query is
    // re-sent on the second page: the already-completed `first-pkg`
    // query must be omitted from the second batch.
    let second: serde_json::Value = serde_json::from_str(&calls[1].1).unwrap();
    assert!(second.get("page_token").is_none(), "{second}");
    let second_queries = second["queries"].as_array().unwrap();
    assert_eq!(second_queries.len(), 1, "{second}");
    assert_eq!(
        second_queries[0]["package"]["name"], "second-pkg",
        "{second}"
    );
    assert_eq!(second_queries[0]["page_token"], "page2", "{second}");
    assert!(
        second_queries
            .iter()
            .all(|query| query["package"]["name"] != "first-pkg"),
        "second batch must omit the already-completed first-pkg query: {second}"
    );
    let detail_fetches = calls
        .iter()
        .filter(|(url, _)| url.contains("/v1/vulns/"))
        .count();
    assert_eq!(detail_fetches, 1, "{calls:?}");
}

#[test]
fn dedupe_offline_does_not_collapse_peer_context_entries() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("demo");
    let mut lock = Lockfile::new();
    lock.version = LOCKFILE_VERSION_V2;
    lock.specifiers
        .insert("shared@^1.0.0".to_owned(), "shared@1.0.0~ctx-a".to_owned());
    lock.specifiers
        .insert("shared@1.1.0".to_owned(), "shared@1.1.0~ctx-b".to_owned());
    lock.packages
        .insert("shared@1.0.0~ctx-a".to_owned(), locked("1.0.0", &[]));
    lock.packages
        .insert("shared@1.1.0~ctx-b".to_owned(), locked("1.1.0", &[]));
    write_project(
        &dir,
        "{\n  \"name\": \"@app/demo\",\n  \"imports\": {\n    \"shared-a\": \"npm:shared@^1.0.0\",\n    \"shared-b\": \"npm:shared@1.1.0\"\n  }\n}\n",
        &lock,
    );
    let cache = root.path().join("cache");
    let report = dedupe_project(
        &DedupeOptions {
            cwd: dir.clone(),
            cache_root: cache,
            offline: true,
            ..Default::default()
        },
        None::<&MockRegistry>,
        None::<&dyn JsrRegistry>,
        None::<&dyn GithubPackageClient>,
    )
    .unwrap();
    assert_eq!(report.removed_duplicates, 0, "{}", report.stdout);
    let after = Lockfile::read_from_path(&dir.join(LOCKFILE_NAME)).unwrap();
    assert!(
        after.packages.contains_key("shared@1.0.0~ctx-a"),
        "{after:?}"
    );
    assert!(
        after.packages.contains_key("shared@1.1.0~ctx-b"),
        "{after:?}"
    );
}
