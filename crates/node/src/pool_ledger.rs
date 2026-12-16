//! Durable, checksummed pool state. A parse/write error must never become an empty balance sheet.
use super::*;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use tnet::sha256::sha256;

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}
fn array(v: &Value) -> io::Result<&Vec<Value>> {
    v.as_array().ok_or_else(|| invalid("expected ledger array"))
}
fn object(v: &Value) -> io::Result<&serde_json::Map<String, Value>> {
    v.as_object().ok_or_else(|| invalid("expected ledger map"))
}
fn number(v: &Value) -> io::Result<u64> {
    v.as_u64().ok_or_else(|| invalid("invalid ledger amount or counter"))
}
fn hash(v: &Value) -> io::Result<Hash> {
    h32(v).ok_or_else(|| invalid("invalid ledger key or transaction id"))
}
fn add(sum: &mut u64, n: u64) -> io::Result<()> {
    *sum = sum.checked_add(n).ok_or_else(|| invalid("ledger amount overflow"))?;
    Ok(())
}
fn pairs(v: &Value) -> io::Result<Vec<(Hash, u64)>> {
    let mut keys = HashSet::new();
    array(v)?
        .iter()
        .map(|r| {
            if array(r)?.len() != 2 {
                return Err(invalid("invalid credit row"));
            }
            let pair = (hash(&r[0])?, number(&r[1])?);
            if !keys.insert(pair.0) {
                return Err(invalid("duplicate credit recipient"));
            }
            Ok(pair)
        })
        .collect()
}

/// Financial fields are mandatory. Optional old telemetry fields never authorize payment.
fn validate(v: &Value, owner: Hash, chain_id: Hash) -> io::Result<()> {
    object(v)?;
    let mut obligation = 0;
    let mut balances = HashSet::new();
    for (key, value) in object(&v["balances"])? {
        if !balances.insert(hash(&json!(key))?) {
            return Err(invalid("duplicate balance owner"));
        }
        add(&mut obligation, number(value)?)?;
    }
    let mut miners = HashMap::new();
    for (key, row) in object(&v["miners"])? {
        if array(row)?.len() != 4 {
            return Err(invalid("incomplete miner accounting"));
        }
        for n in array(row)? {
            number(n)?;
        }
        if miners.insert(hash(&json!(key))?, number(&row[3])?).is_some() {
            return Err(invalid("duplicate miner owner"));
        }
    }
    if balances.iter().any(|key| !miners.contains_key(key)) {
        return Err(invalid("balance has no miner record"));
    }
    let mut immature = HashMap::new();
    for row in array(&v["immature"])? {
        let block = hash(&row["block"])?;
        let height = number(&row["height"])?;
        let mut total = 0;
        for (miner, amount) in pairs(&row["credits"])? {
            if !miners.contains_key(&miner) {
                return Err(invalid("credit has no miner record"));
            }
            add(&mut total, amount)?;
        }
        add(&mut obligation, total)?;
        if immature.insert(block, (height, total)).is_some() {
            return Err(invalid("duplicate block credit"));
        }
    }
    let mut found = HashSet::new();
    for row in array(&v["found"])? {
        if !(6..=7).contains(&array(row)?.len()) {
            return Err(invalid("invalid found block"));
        }
        let height = number(&row[0])?;
        let block = hash(&row[1])?;
        number(&row[2])?;
        hash(&row[3])?;
        let reward = number(&row[4])?;
        if !found.insert(block) {
            return Err(invalid("duplicate found block"));
        }
        match row[5].as_str() {
            Some("immature") => match immature.remove(&block) {
                Some((h, amount)) if h == height && amount <= reward => {}
                _ => return Err(invalid("inconsistent immature block credit")),
            },
            Some("credited" | "orphaned") if !immature.contains_key(&block) => {}
            _ => return Err(invalid("unknown or inconsistent block status")),
        }
    }
    if !immature.is_empty() {
        return Err(invalid("credit has no found block"));
    }
    let mut payouts = HashSet::new();
    let mut reserved = HashSet::new();
    let mut paid_by_miner = HashMap::new();
    for row in array(&v["payouts"])? {
        if array(row)?.len() != 7 {
            return Err(invalid("incomplete payout record; reconcile legacy history"));
        }
        let id = hash(&row[0])?;
        if !payouts.insert(id) {
            return Err(invalid("duplicate payout transaction"));
        }
        number(&row[1])?;
        let total = number(&row[2])?;
        let count = number(&row[3])?;
        let paid = pairs(&row[5])?;
        let mut sum = 0;
        if paid.is_empty() || count != paid.len() as u64 {
            return Err(invalid("payout recipient count mismatch"));
        }
        for (miner, amount) in &paid {
            if !miners.contains_key(miner) || *amount == 0 {
                return Err(invalid("unknown or empty payout recipient"));
            }
            add(&mut sum, *amount)?;
            if row[4] != "returned" {
                add(paid_by_miner.entry(*miner).or_insert(0), *amount)?;
            }
        }
        if sum != total {
            return Err(invalid("payout total mismatch"));
        }
        match row[4].as_str() {
            Some("pending" | "confirming" | "confirmed" | "held") => {
                let bytes =
                    row[6].as_str().and_then(|s| unhex(s).ok()).ok_or_else(|| invalid("missing signed payout"))?;
                let tx = Tx::decode_exact(&bytes).map_err(|_| invalid("invalid signed payout"))?;
                if tx.txid() != id {
                    return Err(invalid("signed payout id mismatch"));
                }
                tx.check_standalone(&chain_id).map_err(|_| invalid("invalid payout signature or transaction shape"))?;
                let Tx::Transfer { inputs, outputs } = tx else {
                    return Err(invalid("payout is not a transfer"));
                };
                if inputs.is_empty() || outputs.len() < paid.len() || outputs.len() > paid.len() + 1 {
                    return Err(invalid("invalid payout input or output count"));
                }
                for input in inputs {
                    if !input.is_plain() || pkh(&input.pubkey) != owner || !reserved.insert(input.prev) {
                        return Err(invalid("wrong payout signer or input reserved twice"));
                    }
                }
                for (o, (miner, amount)) in outputs.iter().zip(&paid) {
                    if o.pkh != *miner || o.value != *amount {
                        return Err(invalid("signed payout does not match debit"));
                    }
                }
                if outputs.get(paid.len()).is_some_and(|o| o.pkh != owner) {
                    return Err(invalid("payout change has wrong owner"));
                }
            }
            Some("legacy_confirmed") if row[6].is_null() => {}
            _ => return Err(invalid("unknown or incomplete payout status")),
        }
    }
    for (miner, paid) in miners {
        if paid_by_miner.get(&miner).copied().unwrap_or(0) != paid {
            return Err(invalid("miner paid total does not match payout history"));
        }
        add(&mut obligation, paid)?;
    }
    number(&v["last_payout"])?;
    // These optional fields are present in current ledgers, but older telemetry may omit them.
    for key in ["window", "workers", "history"] {
        if !v[key].is_null() {
            array(&v[key])?;
        }
    }
    if !v["miner_history"].is_null() {
        object(&v["miner_history"])?;
    }
    Ok(())
}

fn marker(path: &Path) -> PathBuf {
    path.with_extension("initialized")
}

pub(super) fn load(path: &Path, owner: Hash, chain_id: Hash) -> io::Result<Option<Value>> {
    let marked = match std::fs::read(marker(path)) {
        Ok(bytes) if bytes == hex(&owner).as_bytes() => true,
        Ok(_) => return Err(invalid("pool wallet does not match ledger marker")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound && !marked => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut v = serde_json::from_slice::<UniqueValue>(&bytes)
        .map_err(|_| invalid("unreadable pool ledger or duplicate field"))?
        .0;
    if let Some(version) = v.get("format_version") {
        if (version != 1 && version != 2) || v["owner"] != hex(&owner) || v["chain_id"] != hex(&chain_id) {
            return Err(invalid("unsupported ledger, wrong pool wallet or network"));
        }
        let expected = v
            .as_object_mut()
            .ok_or_else(|| invalid("invalid ledger"))?
            .remove("checksum")
            .ok_or_else(|| invalid("missing ledger checksum"))?;
        if expected != hex(&sha256(v.to_string().as_bytes())) {
            return Err(invalid("pool ledger checksum mismatch"));
        }
    } else if marked || v.get("checksum").is_some() || v.get("owner").is_some() || v.get("chain_id").is_some() {
        return Err(invalid("ledger format removed or legacy rollback after migration"));
    }
    if v.get("format_version").is_none() || v["format_version"] == 1 {
        // Pre-P2 terminal rows have no replay bytes. Never hide a legacy refund that may pay twice.
        for row in v["payouts"].as_array_mut().into_iter().flatten() {
            if row[4] == "returned" {
                return Err(invalid("legacy returned payout requires operator reconciliation"));
            }
            if row[4] == "confirmed" && row[6].is_null() {
                row[4] = json!("legacy_confirmed");
            }
        }
    }
    validate(&v, owner, chain_id)?;
    Ok(Some(v))
}

pub(super) fn save(path: &Path, owner: Hash, chain_id: Hash, mut v: Value) -> io::Result<()> {
    validate(&v, owner, chain_id)?;
    v["format_version"] = json!(2);
    v["owner"] = json!(hex(&owner));
    v["chain_id"] = json!(hex(&chain_id));
    v["checksum"] = json!(hex(&sha256(v.to_string().as_bytes())));
    // The marker makes a missing ledger distinguishable from a never-initialized pool.
    if !marker(path).exists() {
        atomic_write(&marker(path), hex(&owner).as_bytes(), false)?;
    }
    atomic_write(path, v.to_string().as_bytes(), true)
}

fn checkpoint(name: &str) -> io::Result<()> {
    #[cfg(test)]
    {
        if std::env::var("REQUANT_POOL_CRASH_AT").as_deref() == Ok(name) {
            std::process::exit(86);
        }
        if std::env::var("REQUANT_POOL_IO_ERROR_AT").as_deref() == Ok(name) {
            return Err(io::Error::other(format!("injected ledger I/O error at {name}")));
        }
    }
    let _ = name;
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8], ledger: bool) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = path.with_extension("tmp");
    if ledger {
        checkpoint("before_write")?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // A previous process may have left an uncommitted file. Never load it as accounting.
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    if ledger {
        checkpoint("after_write")?;
    }
    file.sync_all()?;
    if ledger {
        checkpoint("after_file_sync")?;
    }
    drop(file);
    replace(&tmp, path)?;
    if ledger {
        checkpoint("after_rename")?;
    }
    #[cfg(unix)]
    File::open(parent)?.sync_all()?;
    let _ = parent;
    if ledger {
        checkpoint("after_directory_sync")?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let wide = |p: &Path| -> io::Result<Vec<u16>> {
        let mut v: Vec<_> = p.as_os_str().encode_wide().collect();
        if v.contains(&0) {
            return Err(invalid("NUL in ledger path"));
        }
        v.push(0);
        Ok(v)
    };
    let (from, to) = (wide(from)?, wide(to)?);
    // REPLACE_EXISTING | WRITE_THROUGH, following the prior file FlushFileBuffers (sync_all).
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0x1 | 0x8) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

// serde_json::Value normally accepts duplicate map keys by keeping the last value.
// A ledger must reject ambiguous entries, including in an old, unsigned-format file.
struct UniqueValue(Value);
impl<'de> serde::Deserialize<'de> for UniqueValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = UniqueValue;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("unambiguous JSON")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueValue(json!(v)))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueValue(json!(v)))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueValue(json!(v)))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Ok(UniqueValue(json!(v)))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueValue(json!(v)))
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(UniqueValue(json!(v)))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Null))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(UniqueValue(v)) = a.next_element()? {
                    values.push(v);
                }
                Ok(UniqueValue(Value::Array(values)))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
                let mut values = serde_json::Map::new();
                while let Some((k, UniqueValue(v))) = a.next_entry::<String, UniqueValue>()? {
                    if values.insert(k, v).is_some() {
                        return Err(serde::de::Error::custom("duplicate ledger field"));
                    }
                }
                Ok(UniqueValue(Value::Object(values)))
            }
        }
        d.deserialize_any(Visitor)
    }
}

/// Keep the lock inode in place. The OS releases ownership when the process exits, including crashes.
pub(super) fn lock(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path.with_extension("lock"))?;
    lock_file(&file)?;
    Ok(file)
}

#[cfg(unix)]
fn lock_file(file: &File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    extern "C" {
        fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
    }
    if unsafe { flock(file.as_raw_fd(), 2 | 4) } != 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn lock_file(file: &File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: *mut std::ffi::c_void,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LockFileEx(
            file: *mut std::ffi::c_void,
            flags: u32,
            reserved: u32,
            low: u32,
            high: u32,
            overlapped: *mut Overlapped,
        ) -> i32;
    }
    let mut overlapped =
        Overlapped { internal: 0, internal_high: 0, offset: 0, offset_high: 0, event: std::ptr::null_mut() };
    // LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY on a synchronously opened file.
    if unsafe { LockFileEx(file.as_raw_handle(), 2 | 1, 0, 1, 0, &mut overlapped) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(unix, windows)))]
fn lock_file(_: &File) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "pool ledger locking unsupported"))
}
