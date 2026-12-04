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
    pub target: String,
    pub linking_type: Option<LinkingType>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct RawHooks {
    pub pre_link: Option<Vec<String>>,
    pub post_link: Option<Vec<String>>,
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
    pub from: PathBuf,
    pub to: PathBuf,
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::{self, File},
        io::Write,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct TestEnv {
        path: PathBuf,
    }

    impl TestEnv {
        fn new(prefix: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "configurator_test_{}_{}_{}",
                prefix,
                std::process::id(),
                id
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("failed to create temp dir");
            TestEnv { path }
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn test_collect_configs_meta_info_empty_directory() -> Result<()> {
        let env = TestEnv::new("collect_empty");
        let results = collect_configs_meta_info(&env.path)?;
        assert!(
            results.is_empty(),
            "Expected empty result for empty directory"
        );
        Ok(())
    }

    #[test]
    fn test_collect_configs_meta_info_dir_without_recipe() -> Result<()> {
        let env = TestEnv::new("collect_no_recipe");
        let sub_dir = env.path.join("no_recipe_dir");
        fs::create_dir_all(&sub_dir)?;
        File::create(env.path.join("some_file.txt"))?;

        let results = collect_configs_meta_info(&env.path)?;
        assert!(
            results.is_empty(),
            "Expected empty result when no .recipe.toml exists"
        );
        Ok(())
    }

    #[test]
    fn test_collect_configs_meta_info_symlink_to_directory() -> Result<()> {
        let env = TestEnv::new("collect_symlink_dir");
        let real_dir = env.path.join("real_config");
        fs::create_dir_all(&real_dir)?;
        File::create(real_dir.join(".recipe.toml"))?;

        let symlink_dir = env.path.join("symlink_config");
        std::os::unix::fs::symlink(&real_dir, &symlink_dir)?;

        let results = collect_configs_meta_info(&env.path)?;
        let names: Vec<String> = results.into_iter().map(|r| r.name).collect();

        assert!(
            names.contains(&"symlink_config".to_string()),
            "Expected collect_configs_meta_info to follow/include directory symlinks, got: {:?}",
            names
        );
        Ok(())
    }

    #[test]
    fn test_collect_configs_meta_info_non_utf8_filename() -> Result<()> {
        use std::os::unix::ffi::OsStringExt;
        let env = TestEnv::new("collect_non_utf8");
        let non_utf8_name = std::ffi::OsString::from_vec(vec![0x66, 0x6f, 0x80, 0x6f]);
        let invalid_dir = env.path.join(&non_utf8_name);
        fs::create_dir_all(&invalid_dir)?;

        let result = collect_configs_meta_info(&env.path);
        assert!(
            result.is_err(),
            "Expected error when encountering non-UTF8 filename"
        );
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("Invalid UTF-8"),
            "Expected 'Invalid UTF-8' error message, got: {err_msg}"
        );
        Ok(())
    }

    #[test]
    fn test_load_configs_to_recipes_valid_toml() -> Result<()> {
        let env = TestEnv::new("load_valid_toml");
        let config_dir = env.path.join("zsh");
        fs::create_dir_all(&config_dir)?;
        let recipe_path = config_dir.join(".recipe.toml");
        let mut f = File::create(&recipe_path)?;
        writeln!(
            f,
            r#"
[package]
target = "my_zsh"
linking_type = "Symlink"

[hooks]
pre_link = ["echo pre"]
post_link = ["echo post"]
"#
        )?;

        let meta = ConfigMeta {
            name: "zsh".to_string(),
            recipe_path,
        };
        let loaded = load_configs_to_recipes(vec![meta])?;
        assert_eq!(loaded.len(), 1);
        let recipe = &loaded[0].raw_recipe;
        assert_eq!(recipe.package.as_ref().unwrap().target, "my_zsh");
        assert_eq!(
            recipe.hooks.as_ref().unwrap().pre_link.as_ref().unwrap()[0],
            "echo pre"
        );
        Ok(())
    }

    #[test]
    fn test_load_configs_to_recipes_empty_file() -> Result<()> {
        let env = TestEnv::new("load_empty_toml");
        let config_dir = env.path.join("empty_app");
        fs::create_dir_all(&config_dir)?;
        let recipe_path = config_dir.join(".recipe.toml");
        File::create(&recipe_path)?;

        let meta = ConfigMeta {
            name: "empty_app".to_string(),
            recipe_path,
        };
        let loaded = load_configs_to_recipes(vec![meta])?;
        assert_eq!(loaded.len(), 1);
        let recipe = &loaded[0].raw_recipe;
        assert!(recipe.package.is_none());
        assert!(recipe.mappings.is_none());
        assert!(recipe.hooks.is_none());
        Ok(())
    }

    #[test]
    fn test_load_configs_to_recipes_invalid_toml() -> Result<()> {
        let env = TestEnv::new("load_invalid_toml");
        let config_dir = env.path.join("bad_app");
        fs::create_dir_all(&config_dir)?;
        let recipe_path = config_dir.join(".recipe.toml");
        let mut f = File::create(&recipe_path)?;
        writeln!(f, "invalid toml === syntax [[[")?;

        let meta = ConfigMeta {
            name: "bad_app".to_string(),
            recipe_path,
        };
        let result = load_configs_to_recipes(vec![meta]);
        assert!(result.is_err(), "Expected error for invalid TOML syntax");
        Ok(())
    }

    #[test]
    fn test_resolve_loaded_recipes_default_fallback() -> Result<()> {
        let env = TestEnv::new("resolve_default");
        let ctx = PathContext {
            src_root: env.path.join("src_root"),
            dest: env.path.join("dest"),
            home: env.path.join("home"),
        };
        let loaded = LoadedRecipe {
            config_meta: ConfigMeta {
                name: "vim".to_string(),
                recipe_path: env.path.join("vim/.recipe.toml"),
            },
            raw_recipe: RawRecipe {
                package: None,
                mappings: None,
                hooks: None,
            },
        };

        let resolved = resolve_loaded_recipes(vec![loaded], &ctx)?;
        assert_eq!(resolved.len(), 1);
        let pkg = &resolved[0];
        assert_eq!(pkg.name, "vim");
        assert!(matches!(pkg.linking_type, LinkingType::Symlink));
        assert_eq!(pkg.links.len(), 1);
        assert_eq!(pkg.links[0].from, ctx.src_root.join("vim"));
        assert_eq!(pkg.links[0].to, ctx.dest.join("vim"));
        Ok(())
    }

    #[test]
    fn test_resolve_loaded_recipes_custom_package_target_source_path_mismatch() -> Result<()> {
        let env = TestEnv::new("resolve_target_mismatch");
        let ctx = PathContext {
            src_root: env.path.join("src_root"),
            dest: env.path.join("dest"),
            home: env.path.join("home"),
        };
        let loaded = LoadedRecipe {
            config_meta: ConfigMeta {
                name: "shell_configs".to_string(),
                recipe_path: env.path.join("shell_configs/.recipe.toml"),
            },
            raw_recipe: RawRecipe {
                package: Some(PackageMeta {
                    target: "zsh".to_string(),
                    linking_type: None,
                }),
                mappings: None,
                hooks: None,
            },
        };

        let resolved = resolve_loaded_recipes(vec![loaded], &ctx)?;
        assert_eq!(resolved.len(), 1);
        let pkg = &resolved[0];
        assert_eq!(pkg.name, "zsh");
        assert_eq!(
            pkg.links[0].from,
            ctx.src_root.join("shell_configs"),
            "Expected 'from' to point to source folder 'shell_configs', not target name 'zsh'"
        );
        assert_eq!(pkg.links[0].to, ctx.dest.join("zsh"));
        Ok(())
    }

    #[test]
    fn test_evaluate_env_tilde_expansion() {
        let ctx = PathContext {
            src_root: PathBuf::from("/src"),
            dest: PathBuf::from("/dest"),
            home: PathBuf::from("/home/user"),
        };

        let res1 = evaluate_env(PathBuf::from("~/config/app"), &ctx);
        assert_eq!(res1, PathBuf::from("/home/user/config/app"));

        let res2 = evaluate_env(PathBuf::from("~"), &ctx);
        assert_eq!(res2, PathBuf::from("/home/user"));
    }

    #[test]
    fn test_evaluate_env_dollar_home_expansion() {
        let ctx = PathContext {
            src_root: PathBuf::from("/src"),
            dest: PathBuf::from("/dest"),
            home: PathBuf::from("/home/user"),
        };

        let res = evaluate_env(PathBuf::from("$HOME/.zshrc"), &ctx);
        assert_eq!(res, PathBuf::from("/home/user/.zshrc"));
    }

    #[test]
    fn test_evaluate_env_dollar_home_prefix_edge_cases() {
        let ctx = PathContext {
            src_root: PathBuf::from("/src"),
            dest: PathBuf::from("/dest"),
            home: PathBuf::from("/home/user"),
        };

        let res1 = evaluate_env(PathBuf::from("$HOME_DIR/file"), &ctx);
        assert_eq!(res1, PathBuf::from("/dest/$HOME_DIR/file"));

        let res2 = evaluate_env(PathBuf::from("~$USER/file"), &ctx);
        assert_eq!(res2, PathBuf::from("/dest/~$USER/file"));
    }

    #[test]
    fn test_evaluate_env_relative_and_absolute_paths() {
        let ctx = PathContext {
            src_root: PathBuf::from("/src"),
            dest: PathBuf::from("/dest"),
            home: PathBuf::from("/home/user"),
        };

        let rel = evaluate_env(PathBuf::from("relative/path"), &ctx);
        assert_eq!(rel, PathBuf::from("/dest/relative/path"));

        let abs = evaluate_env(PathBuf::from("/etc/systemd/system"), &ctx);
        assert_eq!(abs, PathBuf::from("/etc/systemd/system"));
    }

    #[test]
    fn test_create_unix_symlink_source_does_not_exist() {
        let env = TestEnv::new("symlink_no_src");
        let non_existent = env.path.join("non_existent_file.txt");
        let dest = env.path.join("link_to_file");

        let res = create_unix_symlink(non_existent, dest, true);
        assert!(res.is_err());
        assert!(
            res.unwrap_err()
                .to_string()
                .contains("Source path doesn't exist")
        );
    }

    #[test]
    fn test_create_unix_symlink_source_is_broken_symlink() -> Result<()> {
        let env = TestEnv::new("symlink_broken_src");
        let temp_target = env.path.join("temp_target.txt");
        File::create(&temp_target)?;

        let broken_src = env.path.join("broken_src");
        std::os::unix::fs::symlink(&temp_target, &broken_src)?;
        fs::remove_file(&temp_target)?;

        assert!(
            broken_src.is_symlink(),
            "Precondition: broken_src must be a symlink"
        );
        assert!(
            !broken_src.exists(),
            "Precondition: broken_src target does not exist"
        );

        let dest_link = env.path.join("dest_link");
        let res = create_unix_symlink(broken_src.clone(), dest_link.clone(), true);
        assert!(
            res.is_ok(),
            "Expected create_unix_symlink to succeed when source is a broken symlink, but got: {:?}",
            res
        );
        assert!(dest_link.is_symlink());
        Ok(())
    }

    #[test]
    fn test_create_unix_symlink_overwrite_existing_file() -> Result<()> {
        let env = TestEnv::new("symlink_overwrite_file");
        let src_file = env.path.join("source.txt");
        File::create(&src_file)?;

        let dest_file = env.path.join("dest.txt");
        {
            let mut f = File::create(&dest_file)?;
            writeln!(f, "old content")?;
        }

        create_unix_symlink(src_file.clone(), dest_file.clone(), true)?;
        assert!(dest_file.is_symlink());
        assert_eq!(fs::read_link(&dest_file)?, src_file);
        Ok(())
    }

    #[test]
    fn test_create_unix_symlink_overwrite_existing_directory() -> Result<()> {
        let env = TestEnv::new("symlink_overwrite_dir");
        let src_file = env.path.join("source.txt");
        File::create(&src_file)?;

        let dest_dir = env.path.join("dest_dir");
        fs::create_dir_all(&dest_dir)?;
        File::create(dest_dir.join("inner_file.txt"))?;

        let res = create_unix_symlink(src_file.clone(), dest_dir.clone(), true);
        assert!(
            res.is_ok(),
            "Expected overwrite_link=true to remove/replace existing destination directory, but got: {:?}",
            res
        );
        assert!(dest_dir.is_symlink());
        Ok(())
    }

    #[test]
    #[ignore = "Hardlink not implemented yet"]
    fn test_apply_resolved_package_hardlink_type_silent_failure() -> Result<()> {
        let env = TestEnv::new("hardlink_test");
        let ctx = PathContext {
            src_root: env.path.join("src"),
            dest: env.path.join("dest"),
            home: env.path.join("home"),
        };
        fs::create_dir_all(&ctx.src_root)?;
        fs::create_dir_all(&ctx.dest)?;

        let src_file = ctx.src_root.join("file.txt");
        File::create(&src_file)?;
        let dest_file = ctx.dest.join("file.txt");

        let pkg = ResolvedPackage {
            name: "hardlink_pkg".to_string(),
            recipe_path: ctx.src_root.join(".recipe.toml"),
            linking_type: LinkingType::Hardlink,
            pre_hooks: vec![],
            post_hooks: vec![],
            links: vec![Link {
                from: src_file,
                to: dest_file.clone(),
            }],
        };

        let results = apply_resolved_packages(vec![pkg], &ctx);
        assert_eq!(results.len(), 1);
        results[0].as_ref().expect("apply_resolved_package failed");

        assert!(
            dest_file.exists(),
            "Expected hardlink to be created at destination"
        );
        Ok(())
    }

    #[test]
    fn test_run_hooks_failing_command() {
        let sh = xshell::Shell::new().expect("failed to create shell");
        let hooks = vec!["exit 1".to_string()];
        let res = run_hooks(&sh, &hooks);
        assert!(res.is_err());
        assert!(
            res.unwrap_err()
                .to_string()
                .contains("Run command exit 1 failed")
        );
    }

    #[test]
    fn test_run_hooks_environment_variables_passed() -> Result<()> {
        let env = TestEnv::new("env_passed");
        let ctx = PathContext {
            src_root: env.path.join("src_dir"),
            dest: env.path.join("dest_dir"),
            home: env.path.join("home_dir"),
        };

        let pkg = ResolvedPackage {
            name: "env_pkg".to_string(),
            recipe_path: env.path.join("recipe.toml"),
            linking_type: LinkingType::Symlink,
            pre_hooks: vec![format!(
                "test \"$SRC\" = \"{}\" && test \"$DEST\" = \"{}\"",
                ctx.src_root.display(),
                ctx.dest.display()
            )],
            post_hooks: vec![],
            links: vec![],
        };

        let results = apply_resolved_packages(vec![pkg], &ctx);
        assert_eq!(results.len(), 1);
        assert!(
            results[0].is_ok(),
            "Expected hook environment variables SRC and DEST to match"
        );
        Ok(())
    }
}
