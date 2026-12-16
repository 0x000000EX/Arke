//! An archive is read as what its first bytes say it is; its name only decides when they say
//! nothing. A compressed tar called `x.tar`, a plain tar called `x.tar.gz`, a zip called `x.tar`:
//! listing it as a folder, listing it for the preview and extracting it all work.

use super::tree::{paths, try_tree};
use super::*;

const BODY: &[u8] = b"what the archive holds";

fn tar_bytes() -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(BODY.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder.append_data(&mut header, "a.txt", BODY).unwrap();
    builder.into_inner().unwrap()
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(bytes).unwrap();
    gz.finish().unwrap()
}

fn zip_bytes(scratch: &Path) -> Vec<u8> {
    write_zip(scratch, &[(b"a.txt", BODY)]);
    fs::read(scratch).unwrap()
}

fn seven_bytes(scratch: &Path) -> Vec<u8> {
    let mut writer = sevenz_rust2::ArchiveWriter::create(scratch).unwrap();
    writer
        .push_archive_entry(sevenz_rust2::ArchiveEntry::new_file("a.txt"), Some(BODY))
        .unwrap();
    writer.finish().unwrap();
    fs::read(scratch).unwrap()
}

#[test]
fn an_archive_is_read_as_what_its_bytes_say() {
    let sb = Sandbox::new("sniff");
    let tar = tar_bytes();
    let cases = [
        ("gzip-in-tar-name.tar", gzip(&tar)),
        ("tar-in-tgz-name.tar.gz", tar.clone()),
        ("tar-in-zip-name.zip", tar),
        ("zip-in-tar-name.tar", zip_bytes(&sb.0.join("made.zip"))),
        ("gzip-in-zip-name.zip", gzip(&tar_bytes())),
        ("seven-in-zip-name.zip", seven_bytes(&sb.0.join("made.7z"))),
        ("zip-in-7z-name.7z", zip_bytes(&sb.0.join("made.zip"))),
    ];
    for (name, bytes) in cases {
        let dir = sb.0.join(name.replace('.', "_"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        let kind = archive_kind(name).unwrap();

        let listing = list_path(kind, &path, 100, &fake_big5)
            .unwrap_or_else(|e| panic!("{name}: list_path: {e:?}"));
        let listed: Vec<&str> = listing.items.iter().map(|i| i.path.as_str()).collect();
        assert_eq!(listed, ["a.txt"], "{name}: list_path");

        let tree = try_tree(&path, None).unwrap_or_else(|e| panic!("{name}: read_tree: {e:?}"));
        assert_eq!(paths(&tree), ["a.txt"], "{name}: read_tree");

        let out = dir.join("out");
        let cancel = AtomicBool::new(false);
        let summary = extract(&path, &out, kind, &opts(&cancel, &|_| {}))
            .unwrap_or_else(|e| panic!("{name}: extract: {e:?}"));
        assert_eq!(summary.files, 1, "{name}: extract");
        assert_eq!(fs::read(out.join("a.txt")).unwrap(), BODY, "{name}");
    }
}
