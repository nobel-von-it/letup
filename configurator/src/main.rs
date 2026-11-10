mod recipe;

use anyhow::{Result, anyhow};
use inquirers::{
    prompt::{Prompt, run_prompt},
    prompts::input::Input,
};
use std::{
    env::{current_dir, var},
    fs::read_dir,
    path::{Path, PathBuf},
};

use crate::recipe::Recipe;

#[derive(Debug, Clone)]
struct Config {
    name: String,
    recipe_path: PathBuf,

    recipe_content: Recipe,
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

fn main() -> Result<()> {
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

    let configs = get_all_recipes(&default_config_src_path)?;

    for config in configs {
        config.recipe_content.resolve(
            config_src_path.join(&config.name),
            config_dest_path.join(&config.name),
        )?;
    }

    Ok(())
}
