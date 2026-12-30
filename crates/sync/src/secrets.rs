//! The API keys travel too, so a new computer needs only `neon.url`. They are encrypted here (AES-256-GCM) with a key made
//! from the connection string: a copy of the database alone does not reveal them.
use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{anyhow, ensure};
use base64::{Engine, prelude::BASE64_STANDARD as BASE64};
use hmac::{Hmac, Mac};
use sha2::Sha256;

const TAG: usize = 16;

pub struct Cipher([u8; 32]);

impl Cipher {
    pub fn new(passphrase: &str) -> anyhow::Result<Self> {
        let mut key = [0; 32];
        let params = scrypt::Params::new(14, 8, 1, 32).map_err(|e| anyhow!("{e}"))?;
        scrypt::scrypt(passphrase.as_bytes(), b"phoenix-a/secrets/v1", &params, &mut key)
            .map_err(|e| anyhow!("{e}"))?;
        Ok(Self(key))
    }

    /// Equal files compare equal, and the database does not learn them.
    pub fn hash(&self, text: &str) -> String {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.0).expect("any length of key is good");
        mac.update(text.as_bytes());
        mac.finalize().into_bytes()[..16].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// `iv.tag.data`, each in base64.
    pub fn encrypt(&self, text: &str) -> anyhow::Result<String> {
        let iv = Aes256Gcm::generate_nonce(&mut OsRng);
        let sealed =
            Aes256Gcm::new(&self.0.into()).encrypt(&iv, text.as_bytes()).map_err(|_| anyhow!("not encrypted"))?;
        let (data, tag) = sealed.split_at(sealed.len() - TAG);
        Ok([&iv[..], tag, data].map(|part| BASE64.encode(part)).join("."))
    }

    /// Fails with the key of another `neon.url`, and when the text was changed.
    pub fn decrypt(&self, sealed: &str) -> anyhow::Result<String> {
        let parts = sealed.split('.').map(|p| BASE64.decode(p)).collect::<Result<Vec<_>, _>>()?;
        let [iv, tag, data] = &parts[..] else { return Err(anyhow!("not a secret")) };
        ensure!(iv.len() == 12 && tag.len() == TAG, "not a secret");
        let clear = Aes256Gcm::new(&self.0.into()).decrypt(Nonce::from_slice(iv), [&data[..], tag].concat().as_slice());
        Ok(String::from_utf8(clear.map_err(|_| anyhow!("another key"))?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_first_version_of_phx_wrote() {
        // Made with the `secretKey`, `secretHash` and `encryptSecret` of its lib/secrets.ts.
        let c = Cipher::new("postgres://test").unwrap();
        assert_eq!(c.hash("sk-secret\n"), "569505747f247d821f44db820efa8b48");
        assert_eq!(c.decrypt("1q56OFyPebXUnmmK.Qwu1ls0vIQDo8lVZaNc4aw==.2tkL9lo8+tLzqQ==").unwrap(), "sk-secret\n");
    }

    #[test]
    fn only_the_same_url_opens_it() {
        let (a, b) = (Cipher::new("a").unwrap(), Cipher::new("b").unwrap());
        let sealed = a.encrypt("key").unwrap();
        assert_eq!(a.decrypt(&sealed).unwrap(), "key");
        assert!(b.decrypt(&sealed).is_err() && a.decrypt("x.y").is_err() && a.decrypt("AAAA.AAAA.AAAA").is_err());
        assert_ne!(sealed, a.encrypt("key").unwrap());
    }
}
