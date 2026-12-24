//! Scoped, opt-in Codex registration. Never rewrite a user's config from a
//! startup snapshot: other apps may edit the file while CourSys is running.
use super::Toggle;
use crate::utils::fingerprint;
use anyhow::{Context, Result, ensure};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use toml_edit::{DocumentMut, Item};

pub const HEADER: &str = "X-CourSys-Grant";
const NAME: &str = "coursys";

pub struct Settings {
    pub port: u16,
    config: PathBuf,
    local: PathBuf,
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn write(path: &Path, before: Option<&str>, text: &str) -> Result<()> {
    let dir = path.parent().context("配置路径无效")?;
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    ensure!(read(path)?.as_deref() == before, "配置刚刚发生变更，请重试");
    file.persist(path)?;
    Ok(())
}

fn parse(text: &str) -> Result<DocumentMut> {
    text.parse()
        .map_err(|_| anyhow::anyhow!("Codex 的 config.toml 格式无效，已保留原文件"))
}

fn server_entry(doc: &DocumentMut) -> Option<&Item> {
    doc.get("mcp_servers")?.get(NAME)
}

fn block(url: &str, key: &str) -> String {
    format!(
        "\n# CourSys MCP\n[mcp_servers.{NAME}]\nurl = \"{url}\"\nhttp_headers = {{ {HEADER} = \"{key}\" }}\n"
    )
}

impl Settings {
    pub fn discover(port: u16) -> Option<Self> {
        let home = env::var_os("CODEX_HOME")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))?;
        // Canonicalizing a previously absent file can change its lock key on
        // Windows. Resolve only actual symlinks so writes preserve the link.
        let path = home.join("config.toml");
        let config = if path.is_symlink() {
            fs::canonicalize(&path).unwrap_or(path)
        } else {
            path
        };
        let local = dirs::data_local_dir()?.join("CourSys").join("mcp");
        let settings = Self {
            port,
            config,
            local,
        };
        // A crash releases the OS lock. A live window keeps its registration.
        if settings.lock_path().exists() {
            let _ = settings.lock();
        }
        Some(settings)
    }

    fn lock_path(&self) -> PathBuf {
        let id = fingerprint(&self.config.to_string_lossy());
        self.local.join(format!("{id}.lock"))
    }

    fn preference(&self, account: &str) -> PathBuf {
        self.local.join(format!("{account}.json"))
    }

    pub fn saved(&self, account: &str) -> Result<Toggle> {
        read(&self.preference(account))?
            .map(|s| serde_json::from_str(&s))
            .transpose()
            .map(Option::unwrap_or_default)
            .context("读取 MCP 偏好失败")
    }

    pub fn save(&self, account: &str, settings: Toggle) -> Result<()> {
        let path = self.preference(account);
        write(
            &path,
            read(&path)?.as_deref(),
            &serde_json::to_string(&settings)?,
        )
    }

    fn lock(&self) -> Result<Registration> {
        fs::create_dir_all(&self.local)?;
        let mut lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.lock_path())?;
        lock.try_lock()
            .context("另一个 CourSys 窗口正在使用 Codex MCP")?;
        let mut record = String::new();
        lock.read_to_string(&mut record)?;
        let mut registration = Registration {
            path: self.config.clone(),
            lock,
            record,
        };
        registration.remove()?;
        Ok(registration)
    }

    pub fn register(&self, key: &str) -> Result<Registration> {
        let mut registration = self.lock()?;
        ensure!(
            !self.config.is_symlink(),
            "无法解析 Codex 配置文件的符号链接"
        );
        let before = read(&self.config)?;
        let text = before.as_deref().unwrap_or_default();
        ensure!(
            server_entry(&parse(text)?).is_none(),
            "Codex 中已有名为 coursys 的 MCP 配置，未覆盖"
        );
        let addition = block(&format!("http://127.0.0.1:{}/mcp", self.port), key);
        let next = format!("{text}{addition}");
        ensure!(
            server_entry(&parse(&next)?).is_some(),
            "无法向 Codex 添加 MCP 配置"
        );
        // Record only a digest, never a copy of the user's TOML or a credential.
        registration.record = format!(
            "{}{}",
            if before.is_none() { '+' } else { '-' },
            fingerprint(&addition)
        );
        registration.lock.rewind()?;
        registration
            .lock
            .write_all(registration.record.as_bytes())?;
        registration.lock.sync_all()?;
        write(&self.config, before.as_deref(), &next)?;
        Ok(registration)
    }
}

pub struct Registration {
    path: PathBuf,
    lock: File,
    record: String,
}

impl Registration {
    pub fn remove(&mut self) -> Result<()> {
        if self.record.is_empty() {
            return Ok(());
        }
        if let Some(text) = read(&self.path)? {
            let mut doc = parse(&text)?;
            if let Some(entry) = server_entry(&doc) {
                let url = entry.get("url").and_then(Item::as_str).unwrap_or_default();
                let key = entry
                    .get("http_headers")
                    .and_then(|h| h.get(HEADER))
                    .and_then(Item::as_str)
                    .unwrap_or_default();
                let ours = block(url, key);
                if self.record.get(1..) == Some(&fingerprint(&ours)) {
                    ensure!(
                        entry.as_table_like().is_some_and(|t| t.len() == 2)
                            && entry["http_headers"]
                                .as_table_like()
                                .is_some_and(|t| t.len() == 1),
                        "CourSys 的 MCP 配置已被编辑，已停止访问并保留编辑"
                    );
                    let next = if text.contains(&ours) {
                        text.replacen(&ours, "", 1)
                    } else {
                        // Codex can normalize TOML when writing unrelated settings.
                        doc["mcp_servers"].as_table_like_mut().unwrap().remove(NAME);
                        doc.to_string()
                    };
                    ensure!(
                        server_entry(&parse(&next)?).is_none(),
                        "无法安全清理 MCP 配置"
                    );
                    if next.is_empty()
                        && self.record.starts_with('+')
                        && read(&self.path)?.as_ref() == Some(&text)
                    {
                        fs::remove_file(&self.path)?;
                    } else {
                        write(&self.path, Some(&text), &next)?;
                    }
                }
            }
        }
        self.lock.set_len(0)?;
        self.record.clear();
        Ok(())
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        if let Err(err) = self.remove() {
            tracing::warn!("无法清理 CourSys MCP 配置: {err}");
        }
    }
}

#[cfg(test)]
impl Settings {
    pub(super) fn test(home: &Path, port: u16) -> Self {
        Self {
            port,
            config: home.join("config.toml"),
            local: home.join("app"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELAY: &str = "# 私人配置\r\nmodel_provider = 'relay'\r\n[model_providers.relay]\r\nname = 'example'\r\n[mcp_servers.browser]\r\ncommand = 'brave'";

    #[test]
    fn preserves_user_config_and_edits_while_registered() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings::test(tmp.path(), 43219);
        fs::write(&settings.config, RELAY).unwrap();
        let registration = settings.register("key").unwrap();
        assert!(settings.register("second").is_err());
        let active = fs::read_to_string(&settings.config).unwrap();
        assert_eq!(
            parse(&active).unwrap()["mcp_servers"]["coursys"]["http_headers"][HEADER].as_str(),
            Some("key")
        );
        let added = "\n[profiles.personal]\nmodel = 'example'\n";
        fs::write(&settings.config, active + added).unwrap();
        drop(registration);
        assert_eq!(
            fs::read_to_string(&settings.config).unwrap(),
            RELAY.to_owned() + added
        );
    }

    #[test]
    fn user_owned_or_invalid_config_is_never_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings::test(tmp.path(), 43219);
        for original in [
            "[mcp_servers.coursys]\ncommand='keep'\n",
            "[unfinished",
            "mcp_servers = { coursys = {url = 'http://local'} }",
        ] {
            fs::write(&settings.config, original).unwrap();
            assert!(settings.register("test").is_err());
            assert_eq!(fs::read_to_string(&settings.config).unwrap(), original);
        }
        fs::write(&settings.config, RELAY).unwrap();
        let registration = settings.register("test").unwrap();
        let replaced = "[mcp_servers.coursys]\nurl='http://example.invalid'\n";
        fs::write(&settings.config, replaced).unwrap();
        drop(registration);
        assert_eq!(fs::read_to_string(&settings.config).unwrap(), replaced);
    }

    #[test]
    fn reformatting_is_safe_but_edits_to_the_owned_entry_stop_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = Settings::test(tmp.path(), 43219);
        let grant = settings.register("temporary").unwrap();
        let reordered = format!(
            "model_provider='relay'\n[mcp_servers.coursys]\nurl='http://127.0.0.1:43219/mcp'\n[mcp_servers.coursys.http_headers]\n{HEADER}='temporary'\n"
        );
        fs::write(&settings.config, reordered).unwrap();
        drop(grant);
        let updated = fs::read_to_string(&settings.config).unwrap();
        assert!(!updated.contains("temporary"));
        assert_eq!(
            parse(&updated).unwrap()["model_provider"].as_str(),
            Some("relay")
        );
        let mut grant = settings.register("temporary").unwrap();
        let edited = fs::read_to_string(&settings.config).unwrap() + "enabled = false\n";
        fs::write(&settings.config, &edited).unwrap();
        assert!(grant.remove().is_err());
        drop(grant);
        assert_eq!(fs::read_to_string(&settings.config).unwrap(), edited);
    }

    #[test]
    fn recovers_stale_registration_and_keeps_preferences_separate() {
        let tmp = tempfile::tempdir().unwrap();
        let s = Settings::test(tmp.path(), 43219);
        let mut stale = s.register("old").unwrap();
        // Leave the on-disk recovery record and release only the OS lock.
        stale.record.clear();
        drop(stale);
        let live = s.register("new").unwrap();
        let text = fs::read_to_string(&s.config).unwrap();
        assert!(!text.contains("old") && text.contains("new"));
        drop(live);
        assert!(!s.config.exists());
        let mut pref = Toggle {
            enabled: true,
            mode: crate::reviews::Mode::Campus,
        };
        s.save("alice", pref).unwrap();
        assert_eq!(s.saved("alice").unwrap(), pref);
        assert_eq!(s.saved("bob").unwrap(), Toggle::default());
        pref.enabled = false;
        s.save("alice", pref).unwrap();
        assert_eq!(s.saved("alice").unwrap(), pref);
    }
}
