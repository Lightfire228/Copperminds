use std::process::Command;

use crate::prelude::*;

use crate::config::Config;


pub fn open_in_obsidian<'a>(config: &'static Config, file_name: &str) {

    trace!("open file in obsidian: {file_name}");

    // TODO: should probably COW these
    let file_name = file_name.to_owned();
    let vault     = &config.vault_name;

    let uri = format!("obsidian://open?vault={vault}&file={}", urlencoding::encode(&file_name));

    tokio::spawn(async move {
        // Command::new("xdg-open")
        //     .arg   (uri)
        //     .output()
        //     .unwrap()
        //;

        // TODO: obsidian doesn't return an error code
        // it prints errors to stdout
        Command::new("obsidian")
            .arg("open")
            .arg(format!("file={}", &file_name))
            .output()
            .unwrap()
        ;
    });
}
