//! Bind storage to a network before opening mutable block, pool or cache files.
use requant_consensus::{
    block::{genesis, Block},
    params::{Network, MAX_BLOCK_BYTES},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

fn mismatch() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "data directory belongs to another network/genesis or has an invalid network identity; use a separate data directory")
}

fn identity(net: &Network) -> String {
    format!(
        "requant-network:1\n{}\n{}\n{}\n",
        net.name,
        crate::rpc::hex(&net.chain_id),
        crate::rpc::hex(&genesis(net).id(net))
    )
}

fn check_marker(path: &Path, expected: &str) -> io::Result<()> {
    if fs::metadata(path)?.len() > 512 || fs::read_to_string(path)? != expected {
        return Err(mismatch());
    }
    Ok(())
}

/// Legacy folders are adopted only if the first complete block identifies this
/// genesis. Inspect read-only: Store::open can truncate a damaged record tail.
fn check_legacy_blocks(dir: &Path, net: &Network) -> io::Result<()> {
    let mut file = match File::open(dir.join("blocks.dat")) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if file.metadata()?.len() == 0 {
        return Ok(());
    }
    let mut header = [0; 8];
    file.read_exact(&mut header).map_err(|_| mismatch())?;
    let len = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
    if len == 0 || len > MAX_BLOCK_BYTES {
        return Err(mismatch());
    }
    let mut bytes = vec![0; len];
    file.read_exact(&mut bytes).map_err(|_| mismatch())?;
    if tnet::sha256::sha256(&bytes)[..4] != header[4..] {
        return Err(mismatch());
    }
    let block = Block::decode(&bytes, net).map_err(|_| mismatch())?;
    let expected = genesis(net).id(net);
    if !((block.header.height == 1 && block.header.prev == expected)
        || (block.header.height == 0 && block.id(net) == expected))
    {
        return Err(mismatch());
    }
    Ok(())
}

pub(crate) fn bind_directory(dir: &Path, net: &Network) -> io::Result<()> {
    let marker = dir.join("network.identity");
    let expected = identity(net);
    match fs::metadata(&marker) {
        Ok(_) => return check_marker(&marker, &expected),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    check_legacy_blocks(dir, net)?;
    fs::create_dir_all(dir)?;
    match OpenOptions::new().write(true).create_new(true).open(&marker) {
        Ok(mut f) => {
            f.write_all(expected.as_bytes())?;
            f.sync_all()?;
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => check_marker(&marker, &expected)?,
        Err(e) => return Err(e),
    }
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use requant_consensus::chain::Chain;

    fn temp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("requant-identity-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn identity_rejects_another_chain_or_genesis_without_modifying_files() {
        let dir = temp("marker");
        let net = Network::regtest();
        bind_directory(&dir, &net).unwrap();
        fs::write(dir.join("pool.json"), b"accounting sentinel").unwrap();
        let original = fs::read(dir.join("network.identity")).unwrap();
        let mut changed = net.clone();
        changed.genesis_time += 1;
        assert!(bind_directory(&dir, &changed).is_err());
        changed = net.clone();
        changed.chain_id[0] ^= 1;
        assert!(bind_directory(&dir, &changed).is_err());
        assert_eq!(fs::read(dir.join("network.identity")).unwrap(), original);
        assert_eq!(fs::read(dir.join("pool.json")).unwrap(), b"accounting sentinel");
        bind_directory(&dir, &net).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legacy_adoption_checks_first_block_before_any_truncation() {
        let dir = temp("legacy");
        let net = Network::regtest();
        let chain = Chain::new(net.clone(), 1);
        let b = chain.template(&[7; 32], vec![], net.genesis_time + 60);
        let (mut store, _) = crate::store::Store::open(&dir).unwrap();
        store.append(&b.encode()).unwrap();
        drop(store);
        let original = fs::read(dir.join("blocks.dat")).unwrap();
        let mut changed = net.clone();
        changed.genesis_time += 1;
        assert!(bind_directory(&dir, &changed).is_err());
        assert!(!dir.join("network.identity").exists());
        assert_eq!(fs::read(dir.join("blocks.dat")).unwrap(), original);
        bind_directory(&dir, &net).unwrap();
        assert_eq!(fs::read(dir.join("blocks.dat")).unwrap(), original);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_legacy_header_is_preserved_and_refused() {
        let dir = temp("damaged");
        fs::write(dir.join("blocks.dat"), [255; 8]).unwrap();
        assert!(bind_directory(&dir, &Network::regtest()).is_err());
        assert_eq!(fs::read(dir.join("blocks.dat")).unwrap(), [255; 8]);
        assert!(!dir.join("network.identity").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
