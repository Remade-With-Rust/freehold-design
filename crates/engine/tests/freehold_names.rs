//! Freehold's names in saved files (Tim, 2026-11-07 and 2026-11-08): the build writes the new names
//! and still reads the old ones. A file takes the new name only when a person saves it; nothing on
//! disk is converted.
//!
//! The old names are spelled in pieces (`concat!`), so the brand layer that renamed them in the code
//! can't rename them here too: each test fails if its read-old rule does nothing.

use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use designcraft_engine::Session;
use serde_json::{Value, json};

const OLD_EXT: &str = concat!("design", "craft");
const OLD_MIME: &str = concat!("application/vnd.", "design", "craft", "+zip");
const OLD_FORMAT: &str = concat!("design", "craft");
const OLD_GENERATOR: &str = concat!("Design", "Craft 0.10.0");
const OLD_BOOK_EXT: &str = concat!("dc", "book");
const OLD_LIBRARY_EXT: &str = concat!("dc", "lib");

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("freehold-design-names-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ps(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// A session with one document holding two text frames.
fn session() -> Session {
    let mut s = Session::new();
    s.execute("file.new", &json!({})).unwrap();
    s.execute("frame.create", &json!({"rect": [72, 72, 300, 200], "content": "text", "text": "Freehold", "caret": false})).unwrap();
    s.execute("frame.create", &json!({"rect": [72, 300, 300, 400], "content": "text", "text": "names", "caret": false})).unwrap();
    s
}

fn item_count(s: &Session) -> usize {
    s.doc().unwrap().doc.spreads.iter().map(|sp| sp.items.len()).sum()
}

/// Every entry of a zip: (name, stored?, bytes), in order.
fn entries(bytes: &[u8]) -> Vec<(String, bool, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let stored = f.compression() == zip::CompressionMethod::Stored;
            let mut v = Vec::new();
            f.read_to_end(&mut v).unwrap();
            (f.name().to_string(), stored, v)
        })
        .collect()
}

fn entry(bytes: &[u8], name: &str) -> Vec<u8> {
    entries(bytes).into_iter().find(|(n, _, _)| n == name).map(|(_, _, v)| v).unwrap_or_default()
}

/// `bytes` (a document Freehold saved) as the old app wrote it: its mimetype, format id and
/// generator.
fn as_the_old_app_wrote_it(bytes: &[u8]) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        for (name, stored, data) in entries(bytes) {
            let method = if stored { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
            z.start_file(name.as_str(), zip::write::SimpleFileOptions::default().compression_method(method)).unwrap();
            let data = match name.as_str() {
                "mimetype" => OLD_MIME.as_bytes().to_vec(),
                "meta.json" => {
                    let mut meta: Value = serde_json::from_slice(&data).unwrap();
                    meta["format"] = json!(OLD_FORMAT);
                    meta["generator"] = json!(OLD_GENERATOR);
                    meta.to_string().into_bytes()
                }
                _ => data,
            };
            z.write_all(&data).unwrap();
        }
        z.finish().unwrap();
    }
    out.into_inner()
}

/// The names a Freehold save must carry, and none of the old ones.
fn assert_new_names(bytes: &[u8], what: &str) {
    assert_eq!(String::from_utf8(entry(bytes, "mimetype")).unwrap(), "application/vnd.mata.freehold-design+zip", "{what}: mimetype");
    let meta: Value = serde_json::from_slice(&entry(bytes, "meta.json")).unwrap();
    assert_eq!(meta["format"], "freehold-design", "{what}: format id");
    assert!(meta["generator"].as_str().unwrap().starts_with("Freehold Design "), "{what}: generator {meta}");
    for part in ["mimetype", "meta.json", "document.json"] {
        let text = String::from_utf8_lossy(&entry(bytes, part)).to_lowercase();
        assert!(!text.contains(OLD_EXT), "{what}: {part} still names the old app");
    }
}

fn saved_bytes(s: &mut Session, dir: &Path, name: &str) -> Vec<u8> {
    let r = s.execute("file.saveAs", &json!({"path": ps(&dir.join(name))})).unwrap();
    std::fs::read(r["path"].as_str().unwrap()).unwrap()
}

#[test]
fn a_fresh_save_carries_only_the_new_names_and_extension() {
    let dir = folder("fresh");
    let mut s = session();
    let r = s.execute("file.saveAs", &json!({"path": ps(&dir.join("Brochure"))})).unwrap();
    let written = PathBuf::from(r["path"].as_str().unwrap());
    assert_eq!(written, dir.join("Brochure.free-design"), "a name typed without an extension gets the new one");
    assert_new_names(&std::fs::read(&written).unwrap(), "a fresh save");
    assert_eq!(designcraft_format::EXTENSION, "free-design");
}

#[test]
fn a_file_the_old_app_saved_opens_and_save_writes_the_new_name_beside_it() {
    let dir = folder("beside");
    let mut s = session();
    let old = as_the_old_app_wrote_it(&saved_bytes(&mut s, &dir, "source.free-design"));
    assert_eq!(String::from_utf8(entry(&old, "mimetype")).unwrap(), OLD_MIME);
    // Recognised by its first bytes, as a drop or File > Open recognises a document.
    assert!(designcraft_format::starts_designcraft(&old), "the old mimetype is still recognised");
    assert!(designcraft_engine::cmd::is_document(&old[..old.len().min(64 << 10)]));
    let old_path = dir.join(format!("Old.{OLD_EXT}"));
    std::fs::write(&old_path, &old).unwrap();

    let mut t = Session::new();
    t.execute("file.open", &json!({"path": ps(&old_path)})).unwrap();
    assert_eq!(item_count(&t), 2, "the old file opens as the same document");
    t.execute("frame.create", &json!({"rect": [300, 72, 400, 172]})).unwrap();
    let r = t.execute("file.save", &json!({})).unwrap();
    let new_path = dir.join("Old.free-design");
    assert_eq!(PathBuf::from(r["path"].as_str().unwrap()), new_path, "Save writes the new name beside the old file");
    assert_eq!(std::fs::read(&old_path).unwrap(), old, "the old file is never written");
    let new = std::fs::read(&new_path).unwrap();
    assert_new_names(&new, "an old file saved again");
    assert_eq!(t.doc().unwrap().path.as_deref(), Some(ps(&new_path).as_str()), "the document is now the new file");
    // A second save goes to the new file, not back to the old one.
    t.execute("frame.create", &json!({"rect": [300, 300, 400, 400]})).unwrap();
    t.execute("file.save", &json!({})).unwrap();
    assert_eq!(std::fs::read(&old_path).unwrap(), old);

    let mut u = Session::new();
    u.execute("file.open", &json!({"path": ps(&new_path)})).unwrap();
    assert_eq!(item_count(&u), 4);
}

#[test]
fn save_keeps_to_the_old_file_when_the_new_name_is_taken() {
    let dir = folder("taken");
    let mut s = session();
    let old = as_the_old_app_wrote_it(&saved_bytes(&mut s, &dir, "source.free-design"));
    let old_path = dir.join(format!("Taken.{OLD_EXT}"));
    std::fs::write(&old_path, &old).unwrap();
    std::fs::write(dir.join("Taken.free-design"), b"another file").unwrap();
    let mut t = Session::new();
    t.execute("file.open", &json!({"path": ps(&old_path)})).unwrap();
    let r = t.execute("file.save", &json!({})).unwrap();
    assert_eq!(PathBuf::from(r["path"].as_str().unwrap()), old_path);
    assert_eq!(std::fs::read(dir.join("Taken.free-design")).unwrap(), b"another file", "another file is never replaced");
    assert_new_names(&std::fs::read(&old_path).unwrap(), "saved to the opened file");
}

#[test]
fn a_name_typed_with_the_old_extension_is_kept_and_written_in_freeholds_format() {
    let dir = folder("typed");
    let mut s = session();
    let r = s.execute("file.saveAs", &json!({"path": ps(&dir.join(format!("Typed.{OLD_EXT}")))})).unwrap();
    assert_eq!(PathBuf::from(r["path"].as_str().unwrap()), dir.join(format!("Typed.{OLD_EXT}")));
    assert_new_names(&std::fs::read(dir.join(format!("Typed.{OLD_EXT}"))).unwrap(), "a typed old name");
}

#[test]
fn an_old_book_and_library_are_read_and_saved_under_the_new_names() {
    let dir = folder("collections");
    let mut s = session();
    let chapter = dir.join("Chapter.free-design");
    s.execute("file.saveAs", &json!({"path": ps(&chapter)})).unwrap();

    // Book: made under the old name (a name a person typed is kept), then opened again.
    let old_book = dir.join(format!("Guide.{OLD_BOOK_EXT}"));
    s.execute("book.new", &json!({"path": ps(&old_book)})).unwrap();
    let before = std::fs::read(&old_book).unwrap();
    let mut t = Session::new();
    t.execute("book.open", &json!({"path": ps(&old_book)})).unwrap();
    t.execute("book.add", &json!({"path": ps(&chapter)})).unwrap();
    let new_book = dir.join("Guide.free-design-book");
    assert!(new_book.exists(), "a change to an old book is saved under the new name");
    assert_eq!(std::fs::read(&old_book).unwrap(), before, "the old book file is never written");
    let mut u = Session::new();
    assert_eq!(u.execute("book.open", &json!({"path": ps(&new_book)})).unwrap()["documents"], 1);

    // Library, the same way.
    let old_lib = dir.join(format!("Brand.{OLD_LIBRARY_EXT}"));
    s.execute("library.new", &json!({"path": ps(&old_lib)})).unwrap();
    let before = std::fs::read(&old_lib).unwrap();
    let mut v = session();
    v.execute("library.open", &json!({"path": ps(&old_lib)})).unwrap();
    v.execute("frame.create", &json!({"rect": [0, 0, 50, 50]})).unwrap();
    v.execute("library.add", &json!({"name": "Keep"})).unwrap();
    let new_lib = dir.join("Brand.free-design-library");
    assert!(new_lib.exists(), "a change to an old library is saved under the new name");
    assert_eq!(std::fs::read(&old_lib).unwrap(), before, "the old library file is never written");
    // Its snippets are documents saved by Freehold, so they carry the new names too.
    let lib: Value = serde_json::from_slice(&std::fs::read(&new_lib).unwrap()).unwrap();
    let snippet = designcraft_engine::cmd::base64_decode(lib["items"][0]["snippet"].as_str().unwrap());
    assert_new_names(&snippet, "a library item");
}
