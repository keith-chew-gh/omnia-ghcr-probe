use anyhow::{Context, Result, ensure};
use std::env;
use std::fmt::Write as _;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::time::timeout;
use wasm_pkg_client::oci::{BasicCredentials, OciRegistryConfig};
use wasm_pkg_client::{Client, Config, Error, PackageRef, Version};

const WAIT: Duration = Duration::from_secs(45);

fn kind(error: &Error) -> &str {
    match error {
        Error::PackageNotFound => "PackageNotFound",
        Error::RegistryError(_) => "RegistryError",
        Error::RegistryMetadataError(_) => "RegistryMetadataError",
        Error::VersionNotFound(_) => "VersionNotFound",
        _ => "Other",
    }
}

async fn probe() -> Result<()> {
    let token = env::var("GHCR_TOKEN").context("GHCR_TOKEN must contain a read-only credential")?;
    ensure!(!token.is_empty(), "GHCR_TOKEN must not be empty");
    let username = env::var("GHCR_USERNAME").context("GHCR_USERNAME must name the token owner")?;
    let mut config = Config::from_toml(
        r#"[namespace_registries]
omnia = { registry = "ghcr.io", metadata = { preferredProtocol = "oci", oci = { registry = "ghcr.io", namespacePrefix = "augentic/" } } }
"#,
    )?;
    config
        .get_or_insert_registry_config_mut(&"ghcr.io".parse()?)
        .set_backend_config(
            "oci",
            &OciRegistryConfig {
                credentials: Some(BasicCredentials {
                    username,
                    password: token.clone().into(),
                }),
                ..OciRegistryConfig::default()
            },
        )?;
    let client = Client::new(config);
    let known: PackageRef = "omnia:identity".parse()?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let missing: PackageRef =
        format!("omnia:verify-probe-x{nonce:x}{:x}", std::process::id()).parse()?;
    let absent_version: Version = "999999.0.0".parse()?;
    let mut rows = Vec::new();

    let (actual, passed) = match timeout(WAIT, client.list_all_versions(&known)).await {
        Ok(Ok(versions)) => {
            let valid =
                !versions.is_empty() && versions.iter().all(|v| v.version != absent_version);
            let listed = versions
                .iter()
                .map(|v| v.version.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            (format!("Success: {listed}"), valid)
        }
        Ok(Err(error)) => (format!("{}: {error}", kind(&error)), false),
        Err(_) => ("Timed out".into(), false),
    };
    rows.push((
        format!("List existing `{known}` versions"),
        "Nonempty list, without 999999.0.0",
        actual,
        passed,
    ));

    let (actual, passed) = match timeout(WAIT, client.list_all_versions(&missing)).await {
        Ok(Err(error)) => (
            format!("{}: {error}", kind(&error)),
            matches!(error, Error::PackageNotFound),
        ),
        Ok(Ok(versions)) => (
            format!("Unexpected success: {} versions", versions.len()),
            false,
        ),
        Err(_) => ("Timed out".into(), false),
    };
    rows.push((
        format!("List nonexistent `{missing}` versions"),
        "PackageNotFound",
        actual,
        passed,
    ));

    let (actual, passed) = match timeout(WAIT, client.get_release(&known, &absent_version)).await {
        Ok(Err(error)) => {
            let message = error.to_string();
            let valid = matches!(error, Error::RegistryError(_))
                && message.to_ascii_lowercase().contains("manifest unknown");
            (format!("{}: {message}", kind(&error)), valid)
        }
        Ok(Ok(_)) => ("Unexpected success".into(), false),
        Err(_) => ("Timed out".into(), false),
    };
    rows.push((
        format!("Read nonexistent `{known}@{absent_version}`"),
        "RegistryError: manifest unknown",
        actual,
        passed,
    ));

    let mut report = String::from(
        "# Live GHCR read-only probe

Client: `wasm-pkg-client 0.16.3`. Registry: `ghcr.io`, namespace prefix: `augentic/`.

| Operation | Expected | Actual | Result |
| --- | --- | --- | --- |
",
    );
    for (operation, expected, actual, passed) in &rows {
        let actual = actual
            .replace(&token, "[REDACTED]")
            .replace([char::from(10), char::from(13)], " ")
            .replace(char::from(124), "&#124;");
        writeln!(
            report,
            "| {operation} | {expected} | {actual} | {} |",
            if *passed { "PASS" } else { "FAIL" }
        )?;
    }
    report.push_str("
Only metadata reads were performed. No publish request was made. A missing-version read tests the error shape, not a listed-release deletion race.
");
    print!("{report}");
    if let Some(path) = env::var_os("GITHUB_STEP_SUMMARY") {
        std::fs::write(path, &report).context("cannot write job summary")?;
    }
    ensure!(
        rows.iter().all(|row| row.3),
        "one or more live registry checks failed"
    );
    Ok(())
}

fn main() -> Result<()> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(probe())
}
