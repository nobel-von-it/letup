mod recipe;

use anyhow::{Result, anyhow};
use inquirers::{
    prompt::Prompt,
    prompts::{checkbox::Checkbox, path_input::PathInput},
};
use std::{
    env::{self, current_dir},
    path::PathBuf,
};

use crate::recipe::{
    PathContext, apply_resolved_packages, collect_configs_meta_info, load_configs_to_recipes,
    resolve_loaded_recipes,
};

fn request_path_context() -> Result<PathContext> {
    let home = PathBuf::from(env::var("HOME")?);
    let default_config_src_path = current_dir()?
        .parent()
        .ok_or(anyhow!("No parent"))?
        .join("configs");
    let default_config_dest_path = home.join(".configs");

    let config_src_path = PathBuf::from(
        PathInput::new(
            "Enter source directory:",
            Some(&default_config_src_path.to_string_lossy()),
        )
        .run()?,
    );
    let config_dest_path = PathBuf::from(
        PathInput::new(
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

    let errors = apply_resolved_packages(configs_to_link, &ctx);
    for error in errors {
        println!("{error:?}")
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_main_action_from_valid_strings() {
        assert!(matches!(MainAction::from("up"), MainAction::Up));
        assert!(matches!(MainAction::from("down"), MainAction::Down));
        assert!(matches!(MainAction::from("move"), MainAction::Move));
    }

    #[test]
    #[should_panic(expected = "No command with label invalid_cmd is supported")]
    fn test_main_action_from_invalid_string_panics() {
        let _ = MainAction::from("invalid_cmd");
    }

    #[test]
    fn test_default_config_src_path_root_directory_has_no_parent() {
        let root = Path::new("/");
        assert!(
            root.parent().is_none(),
            "Precondition: '/' has no parent directory"
        );
        let res = root.parent().ok_or(anyhow!("No parent"));
        assert!(
            res.is_err(),
            "Expected 'No parent' error when path is root '/' without parent"
        );
    }
}
