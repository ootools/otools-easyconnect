use crate::model::{Profile, Settings};
use anyhow::{Result, ensure};
use std::collections::HashSet;

#[derive(Default)]
pub struct Store {
    profiles: Vec<Profile>,
    settings: Settings,
}

impl Store {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn matches(&self, profiles: &[Profile], settings: &Settings) -> bool {
        self.settings == *settings
            && self.profiles.len() == profiles.len()
            && self.profiles.iter().all(|profile| {
                profiles.iter().find(|other| other.id == profile.id) == Some(profile)
            })
    }

    pub fn replace(&mut self, profiles: Vec<Profile>, settings: Settings) -> Result<()> {
        Self::validate(&profiles, &settings)?;
        self.profiles = profiles;
        self.settings = settings;
        Ok(())
    }

    pub fn upsert(&mut self, profile: Profile) -> Result<()> {
        profile.validate()?;
        ensure!(
            profile.socks_port != Some(self.settings.proxy_port),
            "连接端口不能与统一入口相同"
        );
        if let Some(index) = self.profiles.iter().position(|p| p.id == profile.id) {
            self.profiles[index] = profile;
        } else {
            ensure!(self.profiles.len() < 128, "最多保存 128 条连接");
            self.profiles.push(profile);
        }
        Ok(())
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.profiles.retain(|p| p.id != id);
        Ok(())
    }

    pub fn set_settings(&mut self, settings: Settings) -> Result<()> {
        Self::validate(&self.profiles, &settings)?;
        self.settings = settings;
        Ok(())
    }

    fn validate(profiles: &[Profile], settings: &Settings) -> Result<()> {
        ensure!(profiles.len() <= 128, "最多保存 128 条连接");
        let mut ids = HashSet::with_capacity(profiles.len());
        for profile in profiles {
            profile.validate()?;
            ensure!(ids.insert(profile.id.clone()), "配置含重复连接 ID");
            ensure!(
                profile.socks_port != Some(settings.proxy_port),
                "连接端口不能与统一入口相同"
            );
        }
        settings.validate()
    }
}
