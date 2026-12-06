use std::path::{Path, PathBuf};

use compuse_companion::{Artifact, Brief};
use compuse_delegate::{Fetcher, Job, PrepareError, links_to_fetch, prepare};

fn brief() -> Brief {
    Brief {
        goal: "Cut this to 60 seconds".to_owned(),
        requested_by: Some("Alex".to_owned()),
        due_ms: None,
        context: vec!["Alex asked: cut this".to_owned()],
        artifacts: vec![
            Artifact::Link("https://drive.example/shoot-raw.mp4".to_owned()),
            Artifact::File("brand-font.otf".to_owned()),
            Artifact::Link("http://insecure.example/x".to_owned()),
        ],
        acceptance: "A draft".to_owned(),
        confirm_before: vec!["delivering anything to Alex".to_owned()],
    }
}

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("compuse-prepare-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

struct Writes(Vec<String>);

impl Fetcher for Writes {
    fn fetch(&mut self, url: &str, folder: &Path) -> Result<PathBuf, String> {
        self.0.push(url.to_owned());
        let file = folder.join("shoot-raw.mp4");
        std::fs::write(&file, b"video").unwrap();
        Ok(file)
    }
}

struct Escapes;

impl Fetcher for Escapes {
    fn fetch(&mut self, _: &str, _: &Path) -> Result<PathBuf, String> {
        Ok(std::env::temp_dir())
    }
}

struct Fails;

impl Fetcher for Fails {
    fn fetch(&mut self, _: &str, _: &Path) -> Result<PathBuf, String> {
        Err("signed out".to_owned())
    }
}

#[test]
fn only_secure_links_are_fetched() {
    assert_eq!(
        links_to_fetch(&brief()),
        [(
            "https://drive.example/shoot-raw.mp4".to_owned(),
            "web:drive.example".to_owned()
        )]
    );
}

#[test]
fn fetched_links_become_local_inputs_before_the_agent_is_briefed() {
    let folder = folder("ok");
    let mut fetcher = Writes(Vec::new());
    let prepared = prepare(&brief(), &folder, &mut fetcher).unwrap();
    assert_eq!(fetcher.0, ["https://drive.example/shoot-raw.mp4"]);
    assert_eq!(
        prepared.artifacts,
        [
            Artifact::File("shoot-raw.mp4".to_owned()),
            Artifact::File("brand-font.otf".to_owned()),
            Artifact::Link("http://insecure.example/x".to_owned()),
        ]
    );
    let job = Job::from_brief(&prepared, folder.clone(), std::time::Duration::from_secs(1));
    assert!(job.prompt.contains("- shoot-raw.mp4\n"), "{}", job.prompt);
    assert!(!job.prompt.contains("drive.example"), "{}", job.prompt);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_failed_or_escaping_fetch_stops_the_chain() {
    let folder = folder("bad");
    assert_eq!(
        prepare(&brief(), &folder, &mut Fails),
        Err(PrepareError::Fetch {
            site: "web:drive.example".to_owned(),
            reason: "signed out".to_owned()
        })
    );
    assert_eq!(
        prepare(&brief(), &folder, &mut Escapes),
        Err(PrepareError::OutsideFolder {
            site: "web:drive.example".to_owned()
        })
    );
    let _ = std::fs::remove_dir_all(&folder);
}
