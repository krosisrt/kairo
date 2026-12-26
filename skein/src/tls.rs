//! TLS for the protocols Skein speaks itself: FTPS (SKEIN-41) and PostgreSQL (SKEIN-68).
//!
//! rustls with the ring provider and Skein's own certificate check. A certificate is accepted when
//! the system's authorities vouch for it for this host, or when it is the one the user trusted
//! before (its SHA-256 fingerprint, pinned). Any other ends the handshake and leaves a [`Refusal`],
//! so the user is asked: never accepted silently.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use std::sync::{Arc, Mutex, OnceLock};

/// A certificate's SHA-256 fingerprint as Skein shows and pins it: lowercase hex pairs joined by
/// colons (`3f:a0:…`).
pub fn fingerprint(der: &[u8]) -> String {
    let d = ring::digest::digest(&ring::digest::SHA256, der);
    d.as_ref().iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")
}

/// Two fingerprints are the same, whatever their case and colons.
fn same_fingerprint(a: &str, b: &str) -> bool {
    let bare = |s: &str| s.chars().filter(|c| *c != ':' && !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    !bare(a).is_empty() && bare(a) == bare(b)
}

/// The crypto provider, named: test builds carry aws-lc-rs too (through libunftp), and rustls
/// would not choose between two. rustls 0.23.48 marks ring's provider deprecated because it has
/// no post-quantum key exchange; aws-lc-rs has one, at the price of a C build (aws-lc-sys) in
/// the app. FTPS and PostgreSQL servers offering it are rare, so ring stays.
#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// The check against the system's trusted authorities, read once; None when there are none.
fn system_roots() -> Option<Arc<WebPkiServerVerifier>> {
    static ROOTS: OnceLock<Option<Arc<WebPkiServerVerifier>>> = OnceLock::new();
    ROOTS
        .get_or_init(|| {
            let mut store = RootCertStore::empty();
            store.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
            WebPkiServerVerifier::builder_with_provider(Arc::new(store), provider()).build().ok()
        })
        .clone()
}

/// Why the certificate check refused a server, for the dialog that asks the user.
#[derive(Clone, Debug)]
pub struct Refusal {
    pub fingerprint: String,
    pub reason: String,
}

/// Where a refusal is left for the caller: rustls passes only its own error on.
pub type Refused = Arc<Mutex<Option<Refusal>>>;

/// The refusal of the last handshake, if the check refused it.
pub fn take(refused: &Refused) -> Option<Refusal> {
    refused.lock().unwrap_or_else(|p| p.into_inner()).take()
}

/// Skein's certificate check: the system's authorities for this host name, or the pinned
/// fingerprint. A refusal is written to `refused` for `connect` to report. The handshake's
/// signatures are checked by rustls's own functions with the ring provider's algorithms, so a
/// pinned certificate also proves the server holds its key.
#[derive(Debug)]
struct Check {
    roots: Option<Arc<WebPkiServerVerifier>>,
    pin: Option<String>,
    algorithms: WebPkiSupportedAlgorithms,
    refused: Refused,
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fingerprint = fingerprint(end_entity.as_ref());
        if self.pin.as_deref().is_some_and(|p| same_fingerprint(p, &fingerprint)) {
            return Ok(ServerCertVerified::assertion());
        }
        let e = match &self.roots {
            Some(v) => match v.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now) {
                Ok(ok) => return Ok(ok),
                Err(e) => e,
            },
            None => rustls::Error::General("this computer's trusted authorities could not be read".into()),
        };
        let reason = refusal_words(&e, server_name);
        *self.refused.lock().unwrap_or_else(|p| p.into_inner()) = Some(Refusal { fingerprint, reason });
        Err(e)
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Why the system's authorities refused a certificate, in words.
fn refusal_words(e: &rustls::Error, name: &ServerName<'_>) -> String {
    use rustls::CertificateError as C;
    match e {
        rustls::Error::InvalidCertificate(c) => match c {
            C::UnknownIssuer => "no authority this computer trusts vouches for it (it may be self-signed)".into(),
            C::NotValidForName | C::NotValidForNameContext { .. } => format!("it is made out to another name than {}", name.to_str()),
            C::Expired | C::ExpiredContext { .. } => "it has expired".into(),
            C::NotValidYet | C::NotValidYetContext { .. } => "it is not valid yet".into(),
            C::Revoked => "it has been revoked".into(),
            C::BadSignature => "its signature does not hold".into(),
            C::InvalidPurpose | C::InvalidPurposeContext { .. } => "it is not made for a server".into(),
            // webpki's own errors come as Other; a self-signed certificate made as an authority
            // (openssl req -x509, many NAS boxes) is the usual one.
            other if format!("{other:?}").contains("CaUsedAsEndEntity") => "it is self-signed (an authority's own certificate, used as a server's)".into(),
            other => format!("it did not pass the check ({other})"),
        },
        rustls::Error::General(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A client that checks the server's certificate, with `pin` the fingerprint the user trusted for
/// this host, if any. TLS 1.2 or 1.3.
pub async fn checked(pin: Option<&str>, refused: Refused) -> Result<Arc<ClientConfig>, String> {
    // Reading the system's authorities touches files or the keychain: off the async threads.
    let roots = tokio::task::spawn_blocking(system_roots).await.unwrap_or(None);
    let algorithms = provider().signature_verification_algorithms;
    config(Arc::new(Check { roots, pin: pin.map(str::to_string), algorithms, refused }))
}

/// A client that takes any certificate: encryption without knowing the other end. Only for a
/// connection that may be unencrypted anyway ("use TLS when offered"), and the app says so.
pub fn unchecked() -> Result<Arc<ClientConfig>, String> {
    config(Arc::new(AnyCertificate(provider().signature_verification_algorithms)))
}

fn config(verifier: Arc<dyn ServerCertVerifier>) -> Result<Arc<ClientConfig>, String> {
    let config = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS: {e}"))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

#[derive(Debug)]
struct AnyCertificate(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0)
    }

    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the dialog says of a self-signed certificate: an authority's own one (openssl req -x509,
    /// many NAS boxes) and a plain one (SKEIN-41's look found the first shown as webpki's name).
    #[test]
    fn a_self_signed_certificate_is_called_so() {
        // Each its own name: rcgen gives every certificate the same one, and webpki would take
        // the unrelated root for the issuer.
        let made = |dns: &str, cn: &str, ca: bool| {
            let mut p = rcgen::CertificateParams::new(vec![dns.to_string()]).unwrap();
            p.distinguished_name = rcgen::DistinguishedName::new();
            p.distinguished_name.push(rcgen::DnType::CommonName, cn);
            if ca {
                p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
            }
            p.self_signed(&rcgen::KeyPair::generate().unwrap()).unwrap()
        };
        // An unrelated authority, so the verifier has a root to be built with.
        let mut roots = RootCertStore::empty();
        roots.add(made("other.lan", "Other Authority", true).der().clone()).unwrap();
        let v = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider()).build().unwrap();
        let name = ServerName::try_from("nas.local").unwrap();
        let words = |ca: bool| {
            let cert = made("nas.local", "nas.local", ca);
            let e = v.verify_server_cert(cert.der(), &[], &name, &[], UnixTime::now()).unwrap_err();
            refusal_words(&e, &name)
        };
        let (ca, plain) = (words(true), words(false));
        assert!(ca.starts_with("it is self-signed"), "{ca}");
        assert!(plain.contains("it may be self-signed"), "{plain}");
    }

    #[test]
    fn fingerprints() {
        // SHA-256 of "abc" (FIPS 180-2's example).
        let fp = fingerprint(b"abc");
        assert_eq!(fp, "ba:78:16:bf:8f:01:cf:ea:41:41:40:de:5d:ae:22:23:b0:03:61:a3:96:17:7a:9c:b4:10:ff:61:f2:00:15:ad");
        assert!(same_fingerprint(&fp.to_uppercase(), &fp));
        assert!(same_fingerprint(&fp.replace(':', ""), &fp));
        assert!(!same_fingerprint(&fingerprint(b"abd"), &fp));
        assert!(!same_fingerprint("", ""));
    }
}
