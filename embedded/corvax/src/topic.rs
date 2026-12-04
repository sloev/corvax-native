//! Topics (SPEC §6): leased, signed presence. Names map to ids; a provider record says "key k is in topic t until exp".
//! Storage peers (any anchor, incl. the Cloudflare Worker) keep records; readers verify every one they get.
//!   id      = SHA-256("cx/topic:" ‖ normalize(name))      normalize: NFKC, trim, collapse spaces, lowercase; 1–200 B
//!   record  = bencode { t, k, seq, exp, sig }            sig = Ed25519("cx-topic" ‖ bencode{ t, k, seq, exp })
//! Records are signed through a closure, so any Ed25519 key can publish (an `Identity`, or another system's key whose
//! public half is its address, e.g. an iroh endpoint id).
use crate::bencode::{decode, dict, encode, Value};
use crate::crypto::{sha256, verify, Identity};
use crate::net::{rpc, Net};
use std::io::{Error, ErrorKind, Result};
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// The longest lease a storage peer accepts (10 min); renew at half of it.
pub const LEASE_MS: u64 = 600_000;

pub fn normalize(name: &str) -> Option<String> {
    let n = name.nfkc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    (1..=200).contains(&n.len()).then_some(n)
}
pub fn topic_id(name: &str) -> Option<[u8; 32]> { Some(sha256(format!("cx/topic:{}", normalize(name)?).as_bytes())) }

#[derive(Clone, Debug, PartialEq)]
pub struct Record { pub t: [u8; 32], pub k: [u8; 32], pub seq: u64, pub exp: u64, pub sig: [u8; 64] }

fn signed(t: &[u8; 32], k: &[u8; 32], seq: u64, exp: u64) -> Vec<u8> {
    let f = dict([("t", Value::from(&t[..])), ("k", Value::from(&k[..])), ("seq", Value::Int(seq as i64)), ("exp", Value::Int(exp as i64))]);
    [b"cx-topic".as_slice(), &encode(&f)].concat()
}

impl Record {
    /// A record for public key `k`, signed by `sign` (which must hold k's secret half).
    pub fn make(t: [u8; 32], k: [u8; 32], seq: u64, exp: u64, sign: impl FnOnce(&[u8]) -> [u8; 64]) -> Record {
        let sig = sign(&signed(&t, &k, seq, exp));
        Record { t, k, seq, exp, sig }
    }
    pub fn by(id: &Identity, t: [u8; 32], seq: u64, exp: u64) -> Record { Record::make(t, id.ed_pub, seq, exp, |m| id.sign(m)) }
    pub fn encode(&self) -> Vec<u8> {
        encode(&dict([("t", Value::from(&self.t[..])), ("k", Value::from(&self.k[..])), ("seq", Value::Int(self.seq as i64)),
                      ("exp", Value::Int(self.exp as i64)), ("sig", Value::from(&self.sig[..]))]))
    }
    /// Decode and verify (raw bencode or an already decoded dictionary); None if malformed or the signature is wrong.
    pub fn read(v: &Value) -> Option<Record> {
        let v = match v { Value::Bytes(b) => decode(b)?, x => x.clone() };
        let int = |k| v.get(k).and_then(Value::int).filter(|i| *i >= 0).map(|i| i as u64);
        let r = Record { t: v.get("t")?.bytes()?.try_into().ok()?, k: v.get("k")?.bytes()?.try_into().ok()?,
                         seq: int("seq")?, exp: int("exp")?, sig: v.get("sig")?.bytes()?.try_into().ok()? };
        verify(&r.k, &r.sig, &signed(&r.t, &r.k, r.seq, r.exp)).then_some(r)
    }
}

/// `cx_tpub` to one storage peer (≤ 32 records): one status per record ("ok", "dup", "stale", "full", …).
pub fn publish(net: &dyn Net, url: &str, records: &[Record], timeout: Duration) -> Result<Vec<String>> {
    let r = rpc(net, url, "cx_tpub", dict([("r", Value::List(records.iter().map(|r| r.encode().into()).collect()))]), timeout)?;
    let ok = r.get("ok").and_then(Value::list).ok_or_else(|| Error::new(ErrorKind::InvalidData, "no ok"))?;
    Ok(ok.iter().map(|s| s.str().unwrap_or("?").to_string()).collect())
}

/// `cx_tfind` on one storage peer (≤ 16 topics): the verified records it holds for them, live ones only (`now` in ms).
pub fn find(net: &dyn Net, url: &str, topics: &[[u8; 32]], now: u64, timeout: Duration) -> Result<Vec<Record>> {
    let r = rpc(net, url, "cx_tfind", dict([("t", Value::List(topics.iter().map(|t| Value::from(&t[..])).collect()))]), timeout)?;
    Ok(r.get("r").and_then(Value::list).unwrap_or_default().iter().filter_map(Record::read)
        .filter(|x| topics.contains(&x.t) && x.exp > now).collect())
}
