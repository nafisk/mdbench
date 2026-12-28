use mdbench::{identity::ActivityId, input::Root};
use serde_json::Value;
use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

pub struct Fixture(pub PathBuf);
impl Fixture {
    pub fn new() -> Self {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        for file in fs::read_dir("tests/fixtures/packs/mini").unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), dir.join(file.file_name())).unwrap();
        }
        Self(dir)
    }
    pub fn write(&self, file: &str, data: &str) {
        fs::write(self.0.join(file), data).unwrap();
    }
    pub fn manifest(&self) -> Value {
        serde_json::from_str(include_str!("../fixtures/packs/mini/pack.json")).unwrap()
    }
    pub fn open(&self) -> Root {
        Root::open(&self.0).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
