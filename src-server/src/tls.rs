use std::path::Path;
use std::sync::Arc;

use rustls::pki_types::CertificateDer;
use sha2::{Digest, Sha256};

use crate::private_file;

/// Load existing TLS cert/key or generate a self-signed one.
pub fn load_or_generate_tls(
    config_dir: &Path,
) -> Result<Arc<rustls::ServerConfig>, Box<dyn std::error::Error>> {
    let cert_path = config_dir.join("cert.pem");
    let key_path = config_dir.join("key.pem");

    if !cert_path.exists() || !key_path.exists() {
        generate_self_signed(config_dir)?;
    }
    // Older versions let everybody on this machine read them.
    private_file::tighten(&cert_path);
    private_file::tighten(&key_path);
    private_file::tighten_own_folder(config_dir, &crate::config_dir());

    let cert_pem = std::fs::read(&cert_path)?;
    let key_pem = std::fs::read(&key_path)?;

    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut &cert_pem[..])
        .filter_map(|r| r.ok())
        .collect();
    let key = rustls_pemfile::private_key(&mut &key_pem[..])?.ok_or("No private key found")?;

    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)?;

    Ok(Arc::new(config))
}

fn generate_self_signed(config_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let hostname = gethostname::gethostname().to_string_lossy().to_string();

    let mut params = rcgen::CertificateParams::new(vec![hostname.clone()])?;
    params
        .subject_alt_names
        .push(rcgen::SanType::DnsName(hostname.try_into()?));
    params
        .subject_alt_names
        .push(rcgen::SanType::DnsName("localhost".to_string().try_into()?));

    let key_pair = rcgen::KeyPair::generate()?;
    let cert = params.self_signed(&key_pair)?;

    let key = key_pair.serialize_pem();
    private_file::write(&config_dir.join("cert.pem"), cert.pem().as_bytes())?;
    private_file::write(&config_dir.join("key.pem"), key.as_bytes())?;

    Ok(())
}

/// Compute SHA-256 fingerprint of the server's certificate (hex-encoded).
pub fn cert_fingerprint(config_dir: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let cert_pem = std::fs::read(config_dir.join("cert.pem"))?;
    let cert = rustls_pemfile::certs(&mut &cert_pem[..])
        .next()
        .ok_or("No certificate found")??;

    let mut hasher = Sha256::new();
    hasher.update(cert.as_ref());
    let hash = hasher.finalize();
    Ok(hex::encode(hash))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::private_file::tests::{mode, set_mode};

    #[test]
    fn only_the_owner_reads_the_key() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().join("tls");
        generate_self_signed(&dir).unwrap();
        let files = ["key.pem", "cert.pem"].map(|name| dir.join(name));
        for path in [&dir, &files[0], &files[1]] {
            assert_eq!(mode(path) & 0o077, 0, "{}", path.display());
        }

        // As a version before this one left them. Clients pin the
        // certificate, so it stays.
        let before = cert_fingerprint(&dir).unwrap();
        for path in &files {
            set_mode(path, 0o644);
        }
        load_or_generate_tls(&dir).unwrap();
        for path in &files {
            assert_eq!(mode(path) & 0o077, 0, "{}", path.display());
        }
        assert_eq!(cert_fingerprint(&dir).unwrap(), before);
    }
}
