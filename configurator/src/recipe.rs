use std::{
    collections::HashMap,
    fs::read_to_string,
    path::{Path, PathBuf},
};

use anyhow::Result;
use serde::Deserialize;

#[derive(Deserialize, Debug, Clone)]
pub struct PackageMeta {
    target: String,
    variant: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Hooks {
    pre_link: Option<Vec<String>>,
    post_link: Option<Vec<String>>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Recipe {
    pub package: Option<PackageMeta>,
    pub mappings: Option<HashMap<PathBuf, PathBuf>>,
    pub hooks: Option<Hooks>,
}

impl Recipe {
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let content = read_to_string(path)?;
        Ok(toml::from_str::<Recipe>(&content)?)
    }

    fn pre_link_hooks(&self) -> Result<()> {
        if let Some(hooks) = &self.hooks
            && let Some(pre_link) = &hooks.pre_link
        {
            let sh = xshell::Shell::new()?;
            for cmd in pre_link {
                let mut parts = cmd.split_whitespace();
                if let Some(name) = parts.next() {
                    sh.cmd(name).args(parts).run()?;
                }
            }
        }
        Ok(())
    }
    fn post_link_hooks(&self) -> Result<()> {
        if let Some(hooks) = &self.hooks
            && let Some(post_link) = &hooks.post_link
        {
            let sh = xshell::Shell::new()?;
            for cmd in post_link {
                let mut parts = cmd.split_whitespace();
                if let Some(name) = parts.next() {
                    sh.cmd(name).args(parts).run()?;
                }
            }
        }
        Ok(())
    }
    fn target_variant(&self) -> (String, String) {
        let mut target = String::new();
        let mut variant = String::new();

        if let Some(package) = &self.package {
            target = package.target.clone();
            if let Some(pvariant) = &package.variant {
                variant = pvariant.clone();
            }
        }

        (target, variant)
    }
    fn get_paths(
        &self,
        src_path: impl AsRef<Path>,
        dest_path: impl AsRef<Path>,
    ) -> (PathBuf, PathBuf) {
        (
            src_path.as_ref().to_path_buf(),
            if let Some(package) = &self.package {
                dest_path.as_ref().parent().unwrap().join(&package.target)
            } else {
                dest_path.as_ref().to_path_buf()
            },
        )
    }

    pub fn resolve(&self, src_path: impl AsRef<Path>, dest_path: impl AsRef<Path>) -> Result<()> {
        // self.pre_link_hooks()?;

        let (from, to) = self.get_paths(src_path, dest_path);
        println!("from {:?} -> to {:?}", from, to);

        // self.post_link_hooks()?;
        Ok(())
    }
}
