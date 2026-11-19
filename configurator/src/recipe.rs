use std::{
    collections::HashMap,
    fs::{self},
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
    linking_type: Option<LinkingType>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct RawHooks {
    pre_link: Option<Vec<String>>,
    post_link: Option<Vec<String>>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct RawRecipe {
    pub package: Option<PackageMeta>,
    pub mappings: Option<HashMap<PathBuf, PathBuf>>,
    pub hooks: Option<RawHooks>,
}

#[derive(Debug, Clone)]
pub struct ConfigMeta {
    pub name: String,
    pub recipe_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LoadedRecipe {
    pub config_meta: ConfigMeta,
    pub raw_recipe: RawRecipe,
}

pub fn collect_configs_meta_info(dir: impl AsRef<Path>) -> Result<Vec<ConfigMeta>> {
    let dir = fs::read_dir(dir.as_ref())?;
    let mut result = Vec::with_capacity(16);
    for e in dir {
        let e = e?;
        let path = e.path();

        let name = e
            .file_name()
            .to_str()
            .ok_or(anyhow::anyhow!("Invalid UTF-8"))?
            .to_string();
        let recipe_path = path.join(".recipe.toml");
        if let Ok(ft) = e.file_type()
            && ft.is_dir()
            && recipe_path.exists()
        {
            result.push(ConfigMeta { name, recipe_path });
        }
    }
    Ok(result)
}

pub fn load_configs_to_recipes(config_infos: Vec<ConfigMeta>) -> Result<Vec<LoadedRecipe>> {
    let mut result = Vec::with_capacity(config_infos.len());
    for ci in config_infos {
        let recipe_content = fs::read_to_string(&ci.recipe_path)?;
        let raw_recipe: RawRecipe = toml::from_str(&recipe_content)?;
        result.push(LoadedRecipe {
            config_meta: ci,
            raw_recipe,
        });
    }
    Ok(result)
}

pub fn resolve_loaded_recipes(
    loaded_recipes: Vec<LoadedRecipe>,
    ctx: &PathContext,
) -> Result<Vec<ResolvedPackage>> {
    let mut results = Vec::with_capacity(loaded_recipes.len());
    for loaded_recipe in loaded_recipes {
        let LoadedRecipe {
            config_meta,
            raw_recipe,
        } = loaded_recipe;
        let ConfigMeta {
            name: config_name,
            recipe_path,
        } = config_meta;

        let (name, linking_type) = match raw_recipe.package {
            Some(package) => (package.target, package.linking_type.unwrap_or_default()),
            None => (config_name, LinkingType::default()),
        };
        let (pre_hooks, post_hooks) = match raw_recipe.hooks {
            Some(hooks) => (
                hooks.pre_link.unwrap_or_default(),
                hooks.post_link.unwrap_or_default(),
            ),
            None => (Vec::new(), Vec::new()),
        };
        let config_path = ctx.src_root.join(&name);
        let links = match raw_recipe.mappings {
            Some(mappings) => mappings
                .into_iter()
                .map(|(raw_from, raw_to)| resolve_mapping_pair(&config_path, raw_from, raw_to, ctx))
                .collect::<Result<Vec<Link>>>()?,
            None => {
                vec![Link {
                    from: config_path,
                    to: ctx.dest.join(&name),
                }]
            }
        };

        results.push(ResolvedPackage {
            name,
            recipe_path,
            linking_type,
            pre_hooks,
            post_hooks,
            links,
        });
    }

    Ok(results)
}

fn resolve_mapping_pair(
    config_path: &Path,
    raw_from: PathBuf,
    raw_to: PathBuf,
    ctx: &PathContext,
) -> Result<Link> {
    let from = config_path.join(raw_from);
    let to = evaluate_env(raw_to, ctx);
    Ok(Link { from, to })
}

fn evaluate_env(raw_to: PathBuf, ctx: &PathContext) -> PathBuf {
    if let Ok(stripped) = raw_to.strip_prefix("~") {
        return ctx.home.join(stripped);
    }
    if let Ok(stripped) = raw_to.strip_prefix("$HOME") {
        return ctx.home.join(stripped);
    }
    if raw_to.is_absolute() {
        raw_to
    } else {
        ctx.dest.join(raw_to)
    }
}

pub struct PathContext {
    pub src_root: PathBuf,
    pub dest: PathBuf,
    pub home: PathBuf,
}
pub fn run_hooks(sh: &xshell::Shell, hooks: &[String]) -> Result<()> {
    for cmd in hooks {
        sh.cmd("bash")
            .arg("-c")
            .arg(cmd)
            .run()
            .map_err(|e| anyhow::anyhow!("Run command {} failed with error {}", cmd, e))?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct ResolvedPackage {
    pub name: String,
    pub recipe_path: PathBuf,
    pub linking_type: LinkingType,
    pub pre_hooks: Vec<String>,
    pub post_hooks: Vec<String>,
    pub links: Vec<Link>,
}

impl std::fmt::Display for ResolvedPackage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use LinkingType::*;
        write!(
            f,
            "{}:{} ({} links)",
            match self.linking_type {
                Symlink => "s",
                Hardlink => "h",
            },
            self.name,
            self.links.len()
        )
    }
}

fn apply_resolved_package(resolved_package: ResolvedPackage, ctx: &PathContext) -> Result<()> {
    let sh = xshell::Shell::new()?;
    let _guard1 = sh.push_env("SRC", &ctx.src_root);
    let _guard2 = sh.push_env("DEST", &ctx.dest);

    let ResolvedPackage {
        name,
        recipe_path,
        linking_type,
        pre_hooks,
        post_hooks,
        links,
    } = resolved_package;
    run_hooks(&sh, &pre_hooks)?;
    match linking_type {
        LinkingType::Symlink => {
            for l in links {
                create_unix_symlink(l.from, l.to, true)?;
            }
        }
        LinkingType::Hardlink => {}
    }
    run_hooks(&sh, &post_hooks)?;
    Ok(())
}

pub fn apply_resolved_packages(
    resolved_packages: Vec<ResolvedPackage>,
    ctx: &PathContext,
) -> Vec<Result<()>> {
    resolved_packages
        .into_iter()
        .map(|rp| apply_resolved_package(rp, ctx))
        .collect()
}

#[derive(Debug, Clone)]
pub struct Link {
    from: PathBuf,
    to: PathBuf,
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
