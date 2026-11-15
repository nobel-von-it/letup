mod recipe;

use anyhow::{Result, anyhow};
use inquirers::{
    prompt::Prompt,
    prompts::{checkbox::Checkbox, input::Input, select::Select},
};
use std::{
    env::{self, current_dir, var},
    fs::{self, read_dir},
    path::{Path, PathBuf},
};

use crate::recipe::{
    PathContext, collect_configs_meta_info, load_configs_to_recipes, resolve_loaded_recipes,
};

struct ConfigurerPaths {
    src_path: PathBuf,
    dest_path: PathBuf,
}
fn request_path_context() -> Result<PathContext> {
    let home = PathBuf::from(env::var("HOME")?);
    let default_config_src_path = current_dir()?
        .parent()
        .ok_or(anyhow!("No parent"))?
        .join("configs");
    let default_config_dest_path = home.join(".configs");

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

    Ok(PathContext {
        src_root: config_src_path,
        dest: config_dest_path,
        home,
    })
}

fn get_test_dest_path() -> Result<PathBuf> {
    let test_dest_path = current_dir()?.join("sandbox").join(".config");
    if !test_dest_path.exists() {
        fs::create_dir_all(&test_dest_path)?;
    }
    Ok(test_dest_path)
}

#[derive(Default, Clone, Copy, Debug)]
enum MainAction {
    #[default]
    Up,
    Down,
    Move,
}

impl<S: AsRef<str>> From<S> for MainAction {
    fn from(s: S) -> Self {
        use MainAction::*;
        match s.as_ref() {
            "up" => Up,
            "down" => Down,
            "move" => Move,
            str => panic!("No command with label {str} is supported"),
        }
    }
}

fn parse_args() -> MainAction {
    let mut args = std::env::args().skip(1);
    if let Some(action) = args.next() {
        MainAction::from(action)
    } else {
        MainAction::default()
    }
}

fn link_action() -> Result<()> {
    let ctx = request_path_context()?;

    let config_infos = collect_configs_meta_info(&ctx.src_root)?;
    let loaded_recipes = load_configs_to_recipes(config_infos)?;
    let resolved_packages = resolve_loaded_recipes(loaded_recipes, &ctx)?;
    let configs_to_link = Checkbox::new("Select configs:", resolved_packages).run()?;

    let test = true;

    if test {
        for (i, cl) in configs_to_link.iter().enumerate() {
            println!("{}, {:#?}", i, cl);
        }
        return Ok(());
    }

    Ok(())
}

fn main() -> Result<()> {
    let action = parse_args();
    match action {
        MainAction::Up => link_action()?,
        _ => (),
    }

    Ok(())
}
