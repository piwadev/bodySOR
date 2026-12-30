//! Update channel resolver for bodySOR (prepared for piwadev/bodySOR).

pub const VERSION: &str = env!("BODYSOR_VERSION");
pub const DEFAULT_REPO: &str = env!("BODYSOR_UPDATE_REPO");
const CFG_NAME: &str = "bodySOR-update.cfg";

pub fn resolve_repo() -> String {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cfg = dir.join(CFG_NAME);
            if let Ok(raw) = std::fs::read_to_string(&cfg) {
                for line in raw.lines() {
                    let t = line.trim();
                    if let Some(rest) = t.strip_prefix("repo=") {
                        if !rest.trim().is_empty() {
                            return rest.trim().to_string();
                        }
                    }
                }
            }
        }
    }
    DEFAULT_REPO.to_string()
}
