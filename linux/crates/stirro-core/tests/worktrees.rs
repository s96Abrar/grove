//! Creating, comparing and removing worktrees with real Git repositories:
//! ignored files, existing branches, `.worktreeinclude`, new files and the base.
use std::path::{Path, PathBuf};
use std::process::Command;
use stirro_core::git::{self, Base, Worktree};

struct Repo {
    folder: PathBuf,
    root: String,
}

impl Repo {
    fn new(tag: &str) -> Repo {
        let folder = std::env::temp_dir().join(format!("stirro-worktrees-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("repo")).expect("folder");
        let folder = folder.canonicalize().expect("real path");
        let root = folder.join("repo").to_string_lossy().into_owned();
        let repo = Repo { folder, root };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.write(&repo.root, ".gitignore", ".env\nnode_modules/\nsecret/\n");
        repo.commit(&repo.root, "start");
        repo
    }

    fn git_at(&self, at: &str, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(["-C", at, "-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .expect("git");
        assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_at(&self.root, args)
    }

    fn write(&self, at: &str, name: &str, text: &str) {
        let path = Path::new(at).join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        std::fs::write(path, text).expect("write");
    }

    fn commit(&self, at: &str, message: &str) {
        self.git_at(at, &["add", "-A"]);
        self.git_at(at, &["commit", "-q", "--allow-empty", "-m", message]);
    }

    fn base(&self) -> Base {
        Base { root: self.root.clone(), reference: "HEAD".into() }
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn ignored_files_go_only_after_they_were_confirmed() {
    let repo = Repo::new("ignored");
    let path = git::create("task", &repo.root, "HEAD").expect("create").path;
    let tree = Worktree { path: path.clone(), branch: "task".into() };
    repo.write(&path, "node_modules/a/index.js", "x");
    repo.write(&path, ".env", "KEY=1");
    let refusal = git::remove(&tree, &repo.root, &[]).expect_err("not confirmed");
    assert!(refusal.contains("not confirmed for deletion"), "{refusal}");
    let shown = git::ignored_entries(&path).expect("entries");
    assert_eq!(shown, [".env", "node_modules/"], "a fully ignored folder is one entry");
    repo.write(&path, "secret/key", "new since the dialog");
    assert!(git::remove(&tree, &repo.root, &shown).is_err(), "something ignored appeared after the dialog");
    std::fs::remove_dir_all(Path::new(&path).join("secret")).expect("clean");
    repo.write(&path, "work.txt", "untracked");
    let refusal = git::remove(&tree, &repo.root, &shown).expect_err("untracked work blocks");
    assert!(refusal.contains("uncommitted"), "{refusal}");
    assert!(Path::new(&path).join(".env").exists(), "a refusal deletes nothing");
    std::fs::remove_file(Path::new(&path).join("work.txt")).expect("clean");
    git::remove(&tree, &repo.root, &shown).expect("removed");
    assert!(!Path::new(&path).exists());
}

#[test]
fn existing_branches_are_opened() {
    let repo = Repo::new("existing");
    repo.git(&["branch", "release/1.2"]);
    let local = git::create("release/1.2", &repo.root, "HEAD").expect("local branch");
    assert_eq!(local.existing.as_deref(), Some("local"));
    assert_eq!(repo.git_at(&local.path, &["branch", "--show-current"]).trim(), "release/1.2");
    let twice = git::create("release/1.2", &repo.root, "HEAD").expect_err("already open elsewhere");
    assert!(twice.contains("release/1.2"), "{twice}");
    assert!(Path::new(&local.path).exists(), "the first checkout is untouched");

    let clone = repo.folder.join("clone").to_string_lossy().into_owned();
    repo.git(&["branch", "fix#42"]);
    repo.git(&["clone", "-q", "--", &repo.root, &clone]);
    let remote = git::create("fix#42", &clone, "HEAD").expect("remote branch");
    assert_eq!(remote.existing.as_deref(), Some("origin/fix#42"));
    assert_eq!(repo.git_at(&remote.path, &["rev-parse", "--abbrev-ref", "@{upstream}"]).trim(), "origin/fix#42");
    let new = git::create("feat/ünï", &clone, "HEAD").expect("new branch");
    assert_eq!(new.existing, None);
    assert_eq!(repo.git_at(&new.path, &["branch", "--show-current"]).trim(), "feat/ünï");
}

#[test]
fn worktreeinclude_copies_only_ignored_files_inside_the_checkout() {
    let repo = Repo::new("include");
    let outside = repo.folder.join("outside");
    std::fs::create_dir_all(&outside).expect("outside");
    repo.write(&repo.root, ".env", "KEY=1");
    repo.write(&repo.root, "secret/deep/key", "k");
    repo.write(&repo.root, "notes.txt", "untracked, not ignored");
    assert_eq!(git::create("none", &repo.root, "HEAD").expect("create").included, Ok(0), "nothing is copied without the file");
    // On this branch "secret" is a link that leaves the checkout.
    repo.git(&["switch", "-q", "-c", "links"]);
    std::fs::rename(Path::new(&repo.root).join("secret"), repo.folder.join("aside")).expect("aside");
    std::os::unix::fs::symlink(&outside, Path::new(&repo.root).join("secret")).expect("link");
    repo.git(&["add", "-f", "secret"]);
    repo.git(&["commit", "-q", "-m", "link"]);
    repo.git(&["switch", "-q", "main"]);
    std::fs::rename(repo.folder.join("aside"), Path::new(&repo.root).join("secret")).expect("back");
    repo.write(&repo.root, ".worktreeinclude", ".env\nsecret/\nnotes.txt\n");
    let made = git::create("task", &repo.root, "HEAD").expect("create");
    assert_eq!(made.included, Ok(2));
    let read = |name: &str| std::fs::read_to_string(Path::new(&made.path).join(name)).ok();
    assert_eq!((read(".env").as_deref(), read("secret/deep/key").as_deref(), read("notes.txt")), (Some("KEY=1"), Some("k"), None));
    let linked = git::create("links", &repo.root, "HEAD").expect("create");
    assert_eq!(linked.included, Ok(1), "only .env: the link leads outside");
    assert_eq!(std::fs::read_dir(&outside).expect("outside").count(), 0, "nothing was written through the link");
}

#[test]
fn new_files_and_committed_work_are_shown() {
    let repo = Repo::new("base");
    let path = git::create("task", &repo.root, "HEAD").expect("create").path;
    let base = repo.base();
    assert_eq!(git::diff_summary(&path, true, Some(&base)), None, "level with the base");
    repo.write(&path, "done.txt", "a\nb\n");
    repo.commit(&path, "work");
    repo.commit(&repo.root, "main moved on");
    let summary = git::diff_summary(&path, true, Some(&base)).expect("ahead");
    assert_eq!((summary.dirty, summary.ahead), (false, 1));
    repo.write(&path, "new dir/néw.txt", "x\ny");
    std::os::unix::fs::symlink("/etc/hostname", Path::new(&path).join("link")).expect("link");
    std::fs::write(Path::new(&path).join("big.bin"), vec![b'x'; 1_000_001]).expect("big");
    let names = |base: Option<&Base>| {
        let (_, diff) = git::changes(&path, true, base).expect("changes");
        stirro_core::diff::parse(&diff.expect("diff")).into_iter().map(|file| (file.path, file.additions)).collect::<Vec<_>>()
    };
    assert_eq!(names(None), [("link".to_string(), 1), ("new dir/néw.txt".to_string(), 2)], "a link shows its target; a big file is left out");
    assert_eq!(names(Some(&base)), [("done.txt".to_string(), 2), ("link".to_string(), 1), ("new dir/néw.txt".to_string(), 2)]);
    assert_eq!(git::diff_summary(&path, true, Some(&base)).expect("dirty").additions, 3);
    let (_, none) = git::changes(&repo.root, true, Some(&base)).expect("main checkout");
    assert_eq!(none.as_deref(), Some(git::NO_BASE), "the main checkout has no upstream here");
}

#[test]
fn scripts_are_read_from_the_old_file_name_only_without_the_new_one() {
    let root = std::env::temp_dir().join(format!("stirro-old-scripts-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let load = || stirro_core::scripts::load_configuration(&root.to_string_lossy());
    std::fs::write(root.join("grove.json"), r#"{"version":1,"scripts":[]}"#).unwrap();
    assert!(load().is_ok());
    std::fs::write(root.join("stirro.json"), "broken").unwrap();
    assert!(load().is_err());
    std::fs::remove_dir_all(&root).unwrap();
}
