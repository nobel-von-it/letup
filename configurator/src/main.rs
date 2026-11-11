mod recipe;

use anyhow::{Result, anyhow};
use inquirers::{
    prompt::Prompt,
    prompts::{checkbox::Checkbox, input::Input, select::Select},
};
use std::{
    env::{current_dir, var},
    fs::{self, read_dir},
    path::{Path, PathBuf},
};

use crate::recipe::{Recipe, resolve_recipe};

#[derive(Debug, Clone)]
struct Config {
    name: String,
    recipe_path: PathBuf,

    recipe_content: Recipe,
}

impl std::fmt::Display for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}

fn get_all_recipes(src_path: impl AsRef<Path>) -> Result<Vec<Config>> {
    Ok(read_dir(src_path.as_ref())?
        .flatten()
        .filter_map(|e| {
            if let Ok(ft) = e.file_type()
                && ft.is_dir()
            {
                Some(e.path())
            } else {
                None
            }
        })
        .filter_map(|p| {
            let recipe_path = p.join(".recipe.toml");
            if !recipe_path.exists() {
                return None;
            }
            let name = p.file_name()?.to_str()?.to_string();
            let recipe = Recipe::read(&recipe_path).ok()?;
            Some(Config {
                name,
                recipe_path,
                recipe_content: recipe,
            })
        })
        .collect())
}
struct ConfigurerPaths {
    src_path: PathBuf,
    dest_path: PathBuf,
}
fn request_config_paths() -> Result<ConfigurerPaths> {
    let default_config_src_path = current_dir()?
        .parent()
        .ok_or(anyhow!("No parent"))?
        .join("configs");
    let default_config_dest_path = PathBuf::from(var("HOME")?).join(".configs");

    let config_src_path = PathBuf::from(
        Input::new(
            "Enter source directory:",
            Some(&default_config_src_path.to_string_lossy()),
        )
        .run()?,
    );
    let config_dest_path = PathBuf::from(
        Input::new(
            "Enter destination directory:",
            Some(&default_config_dest_path.to_string_lossy()),
        )
        .run()?,
    );

    Ok(ConfigurerPaths {
        src_path: config_src_path,
        dest_path: config_dest_path,
    })
}

fn get_test_dest_path() -> Result<PathBuf> {
    let test_dest_path = current_dir()?.join("sandbox").join(".config");
    if !test_dest_path.exists() {
        fs::create_dir_all(&test_dest_path)?;
    }
    Ok(test_dest_path)
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let configurer_paths = request_config_paths()?;

    let configs = get_all_recipes(&configurer_paths.src_path)?;
    let configs_to_link = Checkbox::new("Select configs:", configs).run()?;

    let test_dest_path = get_test_dest_path()?;
    for config in configs_to_link {
        resolve_recipe(
            &config.recipe_content,
            &config.name,
            &configurer_paths.src_path,
            if args.next().is_some() {
                &test_dest_path
            } else {
                &configurer_paths.dest_path
            },
        )?;
    }

    Ok(())
}
