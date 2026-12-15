//! IPv4 静态配置档案的持久化层。
//!
//! 档案保存在 `%APPDATA%\NetPilot\ipv4_profiles.toml`，与主配置 `config.toml` 分离：
//! - 便于用户单独备份 / 迁移网络配置；
//! - 与系统当前生效的配置解耦：档案只是“模板”，只有点击“应用静态配置”并经确认后
//!   才会写入 Windows；
//! - 所有写操作（创建 / 更新 / 删除）先改内存副本，写盘失败自动回滚，保证内存与磁盘一致；
//! - 读取时逐条校验，损坏文件自动备份为 `ipv4_profiles.corrupt-*.toml` 后以空列表继续，
//!   非法或重复的档案会被跳过并记录告警，不会阻止应用启动。

use crate::domain::ipv4::{summarize_errors, validate_profile, Ipv4Profile};
use crate::error::{AppError, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tracing::{info, warn};

/// 当前档案文件格式版本；未来结构变更时用于迁移。
pub const PROFILE_STORE_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProfilesFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    profiles: Vec<Ipv4Profile>,
}

fn default_version() -> u32 {
    PROFILE_STORE_VERSION
}

/// 内存中的档案集合及其持久化状态。
#[derive(Clone, Debug)]
pub struct ProfileStore {
    pub path: PathBuf,
    /// 已通过校验并规范化的档案列表（保持保存顺序）。
    pub profiles: Vec<Ipv4Profile>,
    /// 加载阶段产生的告警（损坏备份、跳过非法 / 重复档案等），供页面横幅展示。
    pub load_warnings: Vec<String>,
    /// 最近一次成功保存的时间（HH:MM:SS）。
    pub last_saved_clock: Option<String>,
}

impl ProfileStore {
    /// 从指定路径加载；文件不存在视为空集合。
    pub fn load(path: PathBuf) -> Self {
        let mut store = Self {
            path,
            profiles: Vec::new(),
            load_warnings: Vec::new(),
            last_saved_clock: None,
        };
        store.reload_from_disk();
        store
    }

    fn reload_from_disk(&mut self) {
        self.load_warnings.clear();
        if !self.path.exists() {
            return;
        }
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(err) => {
                let msg = format!("读取 IPv4 配置档案失败（{}），本次以空列表启动", err);
                warn!(path = %self.path.display(), error = %err, "读取 IPv4 配置档案失败");
                self.load_warnings.push(msg);
                return;
            }
        };

        let file: ProfilesFile = match toml::from_str(&text) {
            Ok(f) => f,
            Err(err) => {
                // 解析失败：先备份损坏文件，避免下一次保存时无提示覆盖用户数据
                let backup = self
                    .path
                    .with_file_name(format!(
                        "ipv4_profiles.corrupt-{}.toml",
                        Local::now().format("%Y%m%d-%H%M%S")
                    ));
                let backup_note = match std::fs::rename(&self.path, &backup) {
                    Ok(()) => format!("原文件已备份为 {}", backup.display()),
                    Err(rename_err) => format!("备份损坏文件失败（{rename_err}）"),
                };
                let msg = format!("IPv4 配置档案格式损坏（{err}）；{backup_note}，本次以空列表启动");
                warn!(path = %self.path.display(), error = %err, "IPv4 配置档案解析失败");
                self.load_warnings.push(msg);
                return;
            }
        };

        if file.version > PROFILE_STORE_VERSION {
            self.load_warnings.push(format!(
                "档案文件版本为 {}，高于当前支持的版本 {}；已尽力读取可识别字段",
                file.version, PROFILE_STORE_VERSION
            ));
        }

        for raw in file.profiles {
            match validate_profile(&raw) {
                Ok((normalized, _)) => {
                    if self.profiles.iter().any(|p| p.name == normalized.name) {
                        let msg = format!("跳过重复名称的档案“{}”", normalized.name);
                        warn!("{msg}");
                        self.load_warnings.push(msg);
                    } else {
                        self.profiles.push(normalized);
                    }
                }
                Err(errors) => {
                    let msg = format!(
                        "跳过无效档案“{}”：{}",
                        raw.name.trim(),
                        summarize_errors(&errors)
                    );
                    warn!("{msg}");
                    self.load_warnings.push(msg);
                }
            }
        }

        info!(
            path = %self.path.display(),
            count = self.profiles.len(),
            warnings = self.load_warnings.len(),
            "IPv4 配置档案已加载"
        );
    }

    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }

    pub fn len(&self) -> usize {
        self.profiles.len()
    }

    pub fn get(&self, name: &str) -> Option<&Ipv4Profile> {
        self.profiles.iter().find(|p| p.name == name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// 把当前列表写入磁盘（UTF-8 TOML，自动创建父目录）。
    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = ProfilesFile {
            version: PROFILE_STORE_VERSION,
            profiles: self.profiles.clone(),
        };
        let text = toml::to_string_pretty(&file)?;
        std::fs::write(&self.path, text)?;
        info!(
            path = %self.path.display(),
            count = self.profiles.len(),
            "IPv4 配置档案已保存"
        );
        Ok(())
    }

    /// 创建或更新一条档案（按 `name` 匹配），返回 `true` 表示新建、`false` 表示更新。
    ///
    /// 写盘失败时回滚内存列表，避免出现“界面显示已保存但磁盘没有”的不一致。
    pub fn upsert(&mut self, profile: Ipv4Profile) -> Result<bool> {
        // 存储层再次校验并规范化，保证任何调用方都无法把非法档案写入磁盘
        let (profile, _cfg) = validate_profile(&profile).map_err(|errors| {
            AppError::Profile(format!("档案未通过校验：{}", summarize_errors(&errors)))
        })?;
        let snapshot = self.profiles.clone();
        let created = match self.profiles.iter().position(|p| p.name == profile.name) {
            Some(idx) => {
                self.profiles[idx] = profile;
                false
            }
            None => {
                self.profiles.push(profile);
                true
            }
        };
        match self.save() {
            Ok(()) => {
                self.last_saved_clock = Some(Local::now().format("%H:%M:%S").to_string());
                Ok(created)
            }
            Err(err) => {
                self.profiles = snapshot;
                Err(err)
            }
        }
    }

    /// 按名称删除档案；写盘失败时回滚内存列表。返回 `true` 表示确实删除了条目。
    pub fn delete(&mut self, name: &str) -> Result<bool> {
        let snapshot = self.profiles.clone();
        let before = self.profiles.len();
        self.profiles.retain(|p| p.name != name);
        if self.profiles.len() == before {
            return Ok(false);
        }
        match self.save() {
            Ok(()) => {
                self.last_saved_clock = Some(Local::now().format("%H:%M:%S").to_string());
                Ok(true)
            }
            Err(err) => {
                self.profiles = snapshot;
                Err(AppError::Profile(format!("写入档案文件失败：{err}")))
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "netpilot-profile-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample(name: &str, ip: &str) -> Ipv4Profile {
        // 网关取同网段的 .1，保证示例档案本身合法
        let gateway = ip
            .rsplit_once('.')
            .map(|(prefix, _)| format!("{prefix}.1"))
            .unwrap_or_else(|| "192.168.8.1".into());
        Ipv4Profile {
            name: name.into(),
            interface: "WLAN".into(),
            ip: ip.into(),
            subnet_mask: "255.255.255.0".into(),
            gateway,
            dns_servers: vec!["223.5.5.5".into(), "119.29.29.29".into()],
        }
    }

    #[test]
    fn missing_file_starts_empty() {
        let dir = temp_dir("missing");
        let store = ProfileStore::load(dir.join("ipv4_profiles.toml"));
        assert!(store.is_empty());
        assert!(store.load_warnings.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn create_update_delete_roundtrip_and_persistence() {
        let dir = temp_dir("crud");
        let path = dir.join("ipv4_profiles.toml");
        let mut store = ProfileStore::load(path.clone());
        assert!(store.is_empty());

        // 创建
        let created = store.upsert(sample("办公室", "192.168.1.50")).unwrap();
        assert!(created);
        assert_eq!(store.len(), 1);
        assert!(path.exists());

        // 修改（同名更新，规范化 IP / 掩码）
        let modified = sample("办公室", "192.168.1.60");
        let created = store.upsert(modified).unwrap();
        assert!(!created);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("办公室").unwrap().ip, "192.168.1.60");

        // 新增第二条
        assert!(store.upsert(sample("家庭", "10.0.0.20")).unwrap());
        assert_eq!(store.len(), 2);

        // 重新加载（模拟重启）
        let reloaded = ProfileStore::load(path.clone());
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.get("办公室").unwrap().ip, "192.168.1.60");
        assert_eq!(reloaded.get("家庭").unwrap().gateway, "10.0.0.1");

        // 删除
        let mut store = reloaded;
        assert!(store.delete("办公室").unwrap());
        assert!(!store.delete("不存在的档案").unwrap());
        assert_eq!(store.len(), 1);
        let after = ProfileStore::load(path.clone());
        assert_eq!(after.len(), 1);
        assert!(after.get("办公室").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_file_is_backed_up_and_skipped() {
        let dir = temp_dir("corrupt");
        let path = dir.join("ipv4_profiles.toml");
        std::fs::write(&path, "version = 1\nprofiles = [ { name = ").unwrap();
        let store = ProfileStore::load(path.clone());
        assert!(store.is_empty());
        assert_eq!(store.load_warnings.len(), 1);
        assert!(store.load_warnings[0].contains("格式损坏"));
        assert!(!path.exists(), "损坏文件应被改名备份");
        let backups: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("ipv4_profiles.corrupt-"))
            .collect();
        assert_eq!(backups.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_or_duplicate_profiles_are_skipped_with_warnings() {
        let dir = temp_dir("invalid");
        let path = dir.join("ipv4_profiles.toml");
        // 两条合法同名（后者应跳过）、一条网关不在同子网、一条名称非法
        let file = ProfilesFile {
            version: 1,
            profiles: vec![
                sample("办公室", "192.168.8.50"),
                sample("办公室", "192.168.8.60"),
                Ipv4Profile {
                    name: "坏网关".into(),
                    gateway: "10.0.0.1".into(),
                    ..sample("x", "192.168.8.70")
                },
                Ipv4Profile {
                    name: "a/b".into(),
                    ..sample("x", "192.168.8.80")
                },
            ],
        };
        std::fs::write(&path, toml::to_string_pretty(&file).unwrap()).unwrap();
        let store = ProfileStore::load(path.clone());
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("办公室").unwrap().ip, "192.168.8.50");
        assert_eq!(store.load_warnings.len(), 3, "重复 + 坏网关 + 非法名称各一条告警");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn save_failure_rolls_back_memory_state() {
        let dir = temp_dir("rollback");
        // 用一个目录充当“文件”路径，使写入失败
        let fake_file = dir.join("ipv4_profiles.toml");
        std::fs::create_dir_all(&fake_file).unwrap();
        let mut store = ProfileStore {
            path: fake_file,
            profiles: Vec::new(),
            load_warnings: Vec::new(),
            last_saved_clock: None,
        };
        assert!(store.upsert(sample("办公室", "192.168.1.50")).is_err());
        assert!(store.is_empty(), "写盘失败后应回滚新增");
        assert!(store.last_saved_clock.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
