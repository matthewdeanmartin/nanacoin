use std::path::{Path, PathBuf};

/// Credentials the firmware embeds. The environment always wins; these files
/// are the fallback so an ordinary `make firmware` works without exporting
/// anything by hand.
///
/// Both forms are already gitignored repo-wide (`config.py` by name, `.env`
/// under this crate), so nothing read here is in version control. Searched
/// nearest-first, and the first file that defines a key supplies it.
const CREDENTIAL_FILES: [&str; 4] = [".env", "config.py", "../.env", "../nanacoin_web/config.py"];

/// Reads `KEY = "value"` / `KEY=value` pairs. Covers both the Python config
/// files and dotenv syntax: `#` comments, optional `export`, single or double
/// quotes. Values are not unescaped, matching what the Python files contain.
fn parse(text: &str, want: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != want {
            continue;
        }
        // Strip a trailing comment only when the value is unquoted; a quoted
        // password may legitimately contain '#'.
        let value = value.trim();
        let unquoted = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')));
        let value = match unquoted {
            Some(v) => v.to_string(),
            None => value.split('#').next().unwrap_or("").trim().to_string(),
        };
        if !value.is_empty() {
            return Some(value);
        }
    }
    None
}

/// Maps a firmware variable to the names the config files use for it.
fn aliases(key: &str) -> &'static [&'static str] {
    match key {
        "NANACOIN_WIFI_SSID" => &["NANACOIN_WIFI_SSID", "WIFI_SSID"],
        "NANACOIN_WIFI_PASSWORD" => &["NANACOIN_WIFI_PASSWORD", "WIFI_PASSWORD"],
        "NANACOIN_STATUS_LED_PIN" => &["NANACOIN_STATUS_LED_PIN"],
        "NANACOIN_MINICLOUD_URL" => &["NANACOIN_MINICLOUD_URL"],
        "NANACOIN_MINICLOUD_BANK" => &["NANACOIN_MINICLOUD_BANK"],
        "NANACOIN_MINICLOUD_SECRET" => &["NANACOIN_MINICLOUD_SECRET"],
        "NANACOIN_ORIGINS" => &["NANACOIN_ORIGINS"],
        "NANACOIN_NTP_SERVER" => &["NANACOIN_NTP_SERVER", "NTP_SERVER"],
        _ => &[],
    }
}

fn main() {
    // A build-instance identity, including dirty/uncommitted rebuilds. No
    // credential material enters this public health fingerprint.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let built = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("build clock is before Unix epoch")
        .as_secs();
    println!("cargo:rustc-env=NANACOIN_BUILD_FINGERPRINT=build-{built}");
    println!("cargo:rerun-if-env-changed=NANACOIN_COBOL_STATIC_DIR");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("espidf")
        && std::env::var_os("CARGO_FEATURE_COBOL_CORE").is_some()
    {
        let directory =
            PathBuf::from(std::env::var_os("NANACOIN_COBOL_STATIC_DIR").expect(
                "Set NANACOIN_COBOL_STATIC_DIR to the matching build_target_bank.py output",
            ));
        assert!(
            directory.is_absolute(),
            "NANACOIN_COBOL_STATIC_DIR must be absolute"
        );
        let contract = directory.join("bank-target.txt");
        let expected_target = std::env::var("TARGET").unwrap();
        let actual =
            std::fs::read_to_string(&contract).expect("Missing static COBOL target contract");
        assert!(
            actual.lines().eq([expected_target.as_str(), "7", "64"]),
            "Static COBOL module target/ABI mismatch"
        );
        println!("cargo:rerun-if-changed={}", contract.display());
        println!("cargo:rustc-link-search=native={}", directory.display());
        for library in ["ncbank", "cob", "gmp", "ltdl"] {
            let archive = directory.join(format!("lib{library}.a"));
            assert!(
                archive.is_file(),
                "Missing COBOL target archive: {}",
                archive.display()
            );
            println!("cargo:rerun-if-changed={}", archive.display());
            println!("cargo:rustc-link-lib=static={library}");
        }
    }
    println!("cargo:rerun-if-env-changed=NANACOIN_RECOVER_HTTP");
    let recovery = std::env::var("NANACOIN_RECOVER_HTTP").unwrap_or_else(|_| "0".into());
    assert!(matches!(recovery.as_str(), "0" | "1"));
    println!("cargo:rustc-env=NANACOIN_RECOVER_HTTP={recovery}");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_BUNDLED_WEB").is_some() {
        // scripts/bundle-web.mjs writes one directory per board.
        let dir = if std::env::var_os("CARGO_FEATURE_BOARD_S2").is_some() {
            ".embuild/web-s2"
        } else if std::env::var_os("CARGO_FEATURE_BOARD_P4").is_some() {
            ".embuild/web-p4"
        } else {
            ".embuild/web"
        };
        let assets = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(dir);
        assert!(
            assets.join("assets.rs").exists(),
            "Run bash scripts/build-web.sh before building with bundled-web"
        );
        println!("cargo:rerun-if-changed={}", assets.display());
        std::fs::copy(
            assets.join("assets.rs"),
            PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("assets.rs"),
        )
        .unwrap();
    }
    #[cfg(feature = "esp32")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("espidf") {
        embuild::espidf::sysenv::output();
    }

    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into()));
    // Shared private household credentials, including GameMatcher's key. Never copied into the UI.
    // Only firmware embeds them: a desktop build must not send real email (or carry the key)
    // unless NANACOIN_BREVO_API_KEY is set when the server starts.
    let firmware = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("espidf");
    let mut mail_files = vec![
        root.join(".env"),
        root.join("../.env"),
        root.join("../../microcontroller/apps/gamematcher/api/.env"),
        root.join("../../microcontroller/apps/gamematcher/.env"),
    ];
    println!("cargo:rerun-if-env-changed=MINIFRAMEWORK_ENV");
    if let Some(path) = std::env::var_os("MINIFRAMEWORK_ENV") {
        mail_files.push(path.into());
    }
    mail_files.push(root.join("../../.env"));
    for (key, names) in [
        (
            "NANACOIN_BREVO_API_KEY",
            &[
                "NANACOIN_BREVO_API_KEY",
                "GAMEMATCHER_BREVO_API_KEY",
                "BREVO_API_KEY",
                "BREVO_OTHER_KEY",
            ][..],
        ),
        (
            "NANACOIN_MAIL_FROM",
            &[
                "NANACOIN_MAIL_FROM",
                "GAMEMATCHER_MAIL_FROM",
                "BREVO_SENDER",
            ][..],
        ),
    ]
    .into_iter()
    .filter(|_| firmware)
    {
        for name in names {
            println!("cargo:rerun-if-env-changed={name}");
        }
        let value = names
            .iter()
            .find_map(|name| std::env::var(name).ok())
            .or_else(|| {
                mail_files.iter().find_map(|path| {
                    if path.exists() {
                        println!("cargo:rerun-if-changed={}", path.display());
                    }
                    let text = std::fs::read_to_string(path).ok()?;
                    names.iter().find_map(|name| parse(&text, name))
                })
            });
        if let Some(value) = value {
            println!("cargo:rustc-env={key}={value}");
        }
    }
    let sources: Vec<(PathBuf, String)> = CREDENTIAL_FILES
        .iter()
        .map(|relative| root.join(relative))
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            // Rebuild when a file we actually read changes. Declaring a path
            // that does not exist would make Cargo rebuild every time.
            println!("cargo:rerun-if-changed={}", path.display());
            Some((path, text))
        })
        .collect();

    for key in [
        "NANACOIN_WIFI_SSID",
        "NANACOIN_WIFI_PASSWORD",
        "NANACOIN_STATUS_LED_PIN",
        "NANACOIN_ORIGINS",
        "NANACOIN_NTP_SERVER",
        "NANACOIN_MINICLOUD_URL",
        "NANACOIN_MINICLOUD_BANK",
        "NANACOIN_MINICLOUD_SECRET",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
        if std::env::var_os(key).is_some() {
            continue;
        }
        let found = sources.iter().find_map(|(path, text)| {
            aliases(key)
                .iter()
                .find_map(|name| parse(text, name))
                .map(|value| (path.as_path(), value))
        });
        if let Some((path, value)) = found {
            // The value itself is never printed: build logs are shared more
            // freely than the files they came from.
            let shown: &Path = path.strip_prefix(&root).unwrap_or(path);
            println!("cargo:warning={key} taken from {}", shown.display());
            println!("cargo:rustc-env={key}={value}");
        }
    }

    println!("cargo:rerun-if-changed=certs/nanacoin-ca-signed.crt");
    println!("cargo:rerun-if-changed=certs/nanacoin-ca-signed.key");
    println!("cargo:rerun-if-changed=certs/nanacoin-s2-ca-signed.crt");
    println!("cargo:rerun-if-changed=certs/nanacoin-s2-ca-signed.key");
    println!("cargo:rerun-if-changed=certs/nanacoin-p4-ca-signed.crt");
    println!("cargo:rerun-if-changed=certs/nanacoin-p4-ca-signed.key");
}
