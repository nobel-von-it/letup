use std::{
    collections::HashMap,
    fs::{self, read_to_string},
    path::{Path, PathBuf},
};

use anyhow::Result;
use serde::Deserialize;

#[derive(Deserialize, Debug, Copy, Clone, Default)]
pub enum LinkingType {
    #[default]
    Symlink,
    Hardlink,
}

#[derive(Deserialize, Debug, Clone)]
pub struct PackageMeta {
    target: String,
    variant: Option<String>,
    linking_type: Option<LinkingType>,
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

    fn get_paths(
        &self,
        name: impl AsRef<str>,
        src_path: impl AsRef<Path>,
        dest_path: impl AsRef<Path>,
    ) -> (PathBuf, PathBuf) {
        (
            src_path.as_ref().join(name.as_ref()),
            if let Some(package) = &self.package {
                dest_path.as_ref().join(&package.target)
            } else {
                dest_path.as_ref().join(name.as_ref())
            },
        )
    }
    fn symlink(&self, from: PathBuf, to: PathBuf) -> Result<()> {
        create_unix_symlink(from, to, true)
    }
    fn hardlink(&self, from: PathBuf, to: PathBuf) -> Result<()> {
        unimplemented!("HARDLINK")
    }
    fn link(&self, from: PathBuf, to: PathBuf) -> Result<()> {
        match self
            .package
            .as_ref()
            .and_then(|p| p.linking_type)
            .unwrap_or_default()
        {
            LinkingType::Symlink => self.symlink(from, to)?,
            LinkingType::Hardlink => self.hardlink(from, to)?,
        }

        Ok(())
    }
}

pub fn run_hooks(hooks: &Option<Vec<String>>) -> Result<()> {
    if let Some(hooks) = hooks {
        let sh = xshell::Shell::new()?;
        for cmd in hooks {
            sh.cmd("bash").arg("-c").arg(cmd).run()?;
        }
    }
    Ok(())
}

pub fn resolve_recipe(
    recipe: &Recipe,
    name: impl AsRef<str>,
    src_path: impl AsRef<Path>,
    dest_path: impl AsRef<Path>,
) -> Result<()> {
    if let Some(hooks) = &recipe.hooks {
        run_hooks(&hooks.pre_link)?;
    }

    let (from, to) = recipe.get_paths(name, src_path, dest_path);
    // TODO: log
    println!("from {:?} -> to {:?}", from, to);

    recipe.link(from, to)?;

    if let Some(hooks) = &recipe.hooks {
        run_hooks(&hooks.post_link)?;
    }
    Ok(())
}

fn create_unix_symlink(from: PathBuf, to: PathBuf, overwrite_link: bool) -> Result<()> {
    if !from.exists() {
        return Err(anyhow::anyhow!(
            "Source path doesn't exist. Path {}",
            from.display()
        ));
    }

    if let Some(parent) = to.parent()
        && !parent.exists()
    {
        fs::create_dir_all(parent)?;
    }

    if to.exists() || to.is_symlink() {
        if overwrite_link {
            fs::remove_file(&to)?;
        } else {
            return Err(anyhow::anyhow!(
                "Dest path already exists. Path {}",
                to.display()
            ));
        }
    }

    std::os::unix::fs::symlink(from, to)?;

    Ok(())
}
