//! AT Protocol OAuth uses ES256 DPoP for both the issuer and resource server.
//! ring handles key generation, entropy, SHA-256 and all signature operations.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
    signature::{self, EcdsaKeyPair, KeyPair},
};

const KEY_ERROR: Error = Error("Secure sign-in isn’t available on this device.");
pub(super) fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| KEY_ERROR)?;
    Ok(B64.encode(bytes))
}
pub(super) fn hash(bytes: &[u8]) -> String {
    B64.encode(digest::digest(&digest::SHA256, bytes))
}
#[derive(Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub(super) struct Proof {
    private: Vec<u8>,
    pub client_id: String,
    issuer_nonce: Option<String>,
    resource_nonce: Option<String>,
}
impl Proof {
    pub fn new(client_id: String) -> Result<Self> {
        let secret = EcdsaKeyPair::generate_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &SystemRandom::new(),
        )
        .map_err(|_| KEY_ERROR)?;
        Ok(Self {
            private: secret.as_ref().to_vec(),
            client_id,
            issuer_nonce: None,
            resource_nonce: None,
        })
    }
    fn sign(&self, r: &Request<'_>, token: Option<&str>) -> Result<String> {
        let rng = SystemRandom::new();
        let key = EcdsaKeyPair::from_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &self.private,
            &rng,
        )
        .map_err(|_| KEY_ERROR)?;
        let p = key.public_key().as_ref();
        let head = json!({"alg":"ES256","typ":"dpop+jwt","jwk":{"kty":"EC","crv":"P-256",
            "x":B64.encode(&p[1..33]),"y":B64.encode(&p[33..])}});
        let mut u = checked_url(r.url)?;
        u.set_query(None);
        let mut payload = json!({"htm":r.method(),"htu":u.as_str(),"iat":epoch(),"jti":random()?});
        if let Some(access) = token {
            payload["ath"] = hash(access.as_bytes()).into()
        }
        let nonce = if token.is_some() {
            &self.resource_nonce
        } else {
            &self.issuer_nonce
        };
        if let Some(s) = nonce {
            payload["nonce"] = s.as_str().into()
        }
        let signed = format!(
            "{}.{}",
            B64.encode(head.to_string()),
            B64.encode(payload.to_string())
        );
        let sig = key.sign(&rng, signed.as_bytes()).map_err(|_| KEY_ERROR)?;
        Ok(format!("{signed}.{}", B64.encode(sig.as_ref())))
    }
    pub fn send<'a>(
        &mut self,
        t: &dyn Transport,
        request: impl Fn() -> Result<Request<'a>>,
        token: Option<&str>,
    ) -> Result<Reply> {
        for attempt in 0..2 {
            let mut req = request()?;
            let proof = self.sign(&req, token)?;
            if let Some(access) = token {
                req = req.header("Authorization", format!("DPoP {access}"))
            }
            let mut reply = t.send(req.header("DPoP", proof))?;
            if let Some(n) = reply.nonce.take() {
                if token.is_some() {
                    self.resource_nonce = Some(n)
                } else {
                    self.issuer_nonce = Some(n)
                }
                if attempt == 0
                    && matches!(reply.status, 400 | 401)
                    && reply.fault() == "use_dpop_nonce"
                {
                    continue;
                }
            }
            return Ok(reply);
        }
        Err(INVALID)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proof_is_bound_to_method_token_origin_and_nonce() {
        let mut key = Proof::new("client".into()).unwrap();
        key.resource_nonce = Some("challenge".into());
        let req = Request::get("https://example.net/feed?private=hidden", 9);
        let a = key.sign(&req, Some("sample")).unwrap();
        let b = key.sign(&req, Some("sample")).unwrap();
        assert_ne!(a, b);
        let v = a.split('.').collect::<Vec<_>>();
        let payload: Value = serde_json::from_slice(&B64.decode(v[1]).unwrap()).unwrap();
        assert_eq!(payload["htu"], "https://example.net/feed");
        assert_eq!(payload["nonce"], "challenge");
        assert_eq!(payload["htm"], "GET");
        assert_eq!(payload["ath"], hash(b"sample"));
        let head: Value = serde_json::from_slice(&B64.decode(v[0]).unwrap()).unwrap();
        let mut pk = vec![4];
        for field in ["x", "y"] {
            pk.extend(B64.decode(head["jwk"][field].as_str().unwrap()).unwrap())
        }
        signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, pk)
            .verify(
                format!("{}.{}", v[0], v[1]).as_bytes(),
                &B64.decode(v[2]).unwrap(),
            )
            .unwrap();
    }
}
