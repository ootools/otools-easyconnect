use crate::model::{Profile, Settings};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Saved {
    #[serde(default)]
    profiles: Vec<Profile>,
    #[serde(default)]
    settings: Settings,
}
pub struct Store {
    path: PathBuf,
    saved: Saved,
}
impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        }
        let path = root.join("profiles.json");
        if path.exists() {
            ensure!(
                !fs::symlink_metadata(&path)?.file_type().is_symlink(),
                "配置文件不能是符号链接"
            );
        }
        let saved: Saved = if path.exists() {
            serde_json::from_slice(&fs::read(&path)?).context("配置文件无效")?
        } else {
            Saved::default()
        };
        let mut ids = HashSet::new();
        for p in &saved.profiles {
            p.validate()?;
            ensure!(ids.insert(p.id.clone()), "配置含重复连接 ID");
        }
        saved.settings.validate()?;
        Ok(Self { path, saved })
    }
    pub fn profiles(&self) -> &[Profile] {
        &self.saved.profiles
    }
    pub fn settings(&self) -> &Settings {
        &self.saved.settings
    }
    pub fn upsert(&mut self, profile: Profile) -> Result<()> {
        profile.validate()?;
        if let Some(index) = self.saved.profiles.iter().position(|p| p.id == profile.id) {
            self.saved.profiles[index] = profile;
        } else {
            ensure!(self.saved.profiles.len() < 128, "最多保存 128 条连接");
            self.saved.profiles.push(profile);
        }
        self.save()
    }
    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.saved.profiles.retain(|p| p.id != id);
        self.save()
    }
    pub fn set_settings(&mut self, settings: Settings) -> Result<()> {
        settings.validate()?;
        self.saved.settings = settings;
        self.save()
    }
    fn save(&self) -> Result<()> {
        let tmp = self
            .path
            .with_file_name(format!(".profiles-{}.tmp", uuid::Uuid::new_v4()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        let bytes = serde_json::to_vec_pretty(&self.saved)?;
        let outcome = (|| -> Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            fs::rename(&tmp, &self.path)?;
            Ok(())
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        outcome
    }
}
