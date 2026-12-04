
pub mod fm;
pub mod command;
pub mod ecs;

mod watch;
mod generator;
mod serve;

use regex::Regex;
pub use serve::serve;

use crate::{config::Config, file_shit, obsidian::{self, open_in_obsidian}, vault::{command::{ModifyFile, ModifyFileKind, OpenInObsidian, Responder, VaultCommand, VaultUpdate}, ecs::{Ecs, EcsFileView, NewFile, components::{self, *}}, fm::{FmProperty::Project, *}}};
use file_id::FileId;
use futures::future::join_all;
use log::{debug, logger};
use std::{borrow::Cow, collections::{HashMap, HashSet}, env, mem, path::{Path, PathBuf}, sync::LazyLock, time::Duration, usize};
use crate::prelude::*;

use tokio::{select, sync::mpsc::{self, Receiver, Sender, channel}, time::{Instant, sleep}};
use walkdir::{DirEntry, WalkDir};

type OpenMessage = (&'static Config, String);

pub struct Index {
    subscribers: Vec<Sender<VaultUpdate>>,
    ecs:         Ecs,
    config:      &'static Config,
    debounce_tx: Sender<OpenMessage>
}

#[derive(Debug, Clone, Eq)]
pub struct FileView {
    pub id:    FileId,
    pub name:  String,
    pub props: Vec<Property>,
}


#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Property {
    Project(String),
    Tag    (String),
    IllegalName,
}



impl Index {
    pub fn build(config: &'static Config) -> (Self, Receiver<OpenMessage>) {
        let ecs = build_ecs(&config);

        let (tx, rx) = mpsc::channel(100);

        (
            Self {
                subscribers: vec![],
                ecs,
                config,
                debounce_tx: tx,
            },
            rx,
        )
    }

    pub fn rebuild_index(&mut self) {
        self.ecs = build_ecs(&self.config);
    }

    pub fn delete_empty_unnamed_files(&mut self) {

        debug!("Deleting empty unnamed files");

        self.ecs.delete_empty_unnamed_files();
    }

    pub fn delete_file(&mut self, id: FileId) {

        let file = self.ecs.get(id).expect("file did not exist");

        warn!("Deleting file: {}", file.file.name);

        let file = self.ecs.remove_file(id);

        file_shit::delete_from_disk(&file.path);
    }

    fn iter_files_with_cmd<P>(&self, mut predicate: P) -> Vec<FileView>
    where
        P: FnMut(&EcsFileView) -> bool,
    {
        self
            .ecs
            .get_all   ()
            .filter    (|f| predicate(f))
            .map       (FileView::from)
            .collect()
    }

    fn get_vault_projects(&self) -> HashMap<String, usize> {

        let mut result = HashMap::new();

        let files = self
            .ecs
            .get_all   ()
            .filter    (|f| f.is_open())
            .filter_map(|f| f.project.map(|p| p.name.clone()))
        ;

        for f in files {
            *result.entry(f).or_insert_with(|| 0) += 1;
        }

        result
    }

    fn get_vault_tags(&self) -> HashMap<String, usize> {

        let mut result = HashMap::new();

        let files = self
            .ecs
            .get_all ()
            .filter  (|f| f.is_open())
            .map     (|f| f.tags)
            .flatten ()
            .map     (|t| t.to_string())
        ;

        for f in files {
            *result.entry(f).or_insert_with(|| 0) += 1;
        }

        result
    }

    pub fn handle_command(&mut self, command: VaultCommand) {

        macro_rules! send {
            ($resp:ident => $expr:expr) => {
                _ = $resp.send($expr)
            };
        }

        match command {
            VaultCommand::IterFilesWith  (opts, resp) => send!(resp => self.iter_files_with_cmd    (opts.filter)),
            VaultCommand::OpenInObsidian (opts, resp) => send!(resp => self.handle_open_in_obsidian(opts)),
            VaultCommand::Register       (_,    resp) => send!(resp => self.handle_register        ()),
            VaultCommand::ModifyFile     (opts, resp) => send!(resp => self.handle_modify_file     (opts)),
            VaultCommand::DeleteFile     (opts, resp) => send!(resp => self.delete_file            (opts.id)),
            VaultCommand::NukeActionables(_,    resp) => send!(resp => self.nuke_action_property   ()),
            VaultCommand::GetVaultStats  (_,    resp) => send!(resp => self.calc_vault_stats_ecs   ()),
            VaultCommand::GetProjects    (_,    resp) => send!(resp => self.get_vault_projects     ()),
            VaultCommand::GetTags        (_,    resp) => send!(resp => self.get_vault_tags         ()),
        }
    }

    fn handle_open_in_obsidian(&self, opts: OpenInObsidian) {
        let file = self.ecs.get(opts.id).unwrap();

        let config = self.config;
        // TODO: revenge of the clones
        let name   = file.file.name.clone();
        let tx     = self.debounce_tx.clone();

        tokio::spawn(async move {
            _ = tx.send((config, name)).await;
        });
    }

    fn handle_register(&mut self) -> Receiver<VaultUpdate> {
        let (tx, rx) = channel(1000);

        self.subscribers.push(tx);

        rx
    }

    fn handle_modify_file(&mut self, opts: ModifyFile) -> Result<(), String> {

        self.validate_modify_commands(&opts.changes)?;

        for change in opts.changes {
            match change {
                ModifyFileKind::SetTypeInfo   => self.ecs.set_info        (opts.id),
                ModifyFileKind::SetAction (a) => self.ecs.set_action      (opts.id, a),
                ModifyFileKind::SetStatus (s) => self.ecs.set_status      (opts.id, s),
                ModifyFileKind::SetProject(p) => self.ecs.set_project_name(opts.id, p),
                ModifyFileKind::AddTag    (t) => self.ecs.add_tag         (opts.id, t),
            }
        }


        self.ecs.write_to_disk(opts.id);

        Ok(())
    }

    fn validate_modify_commands(&self, changes: &[ModifyFileKind]) -> Result<(), String> {

        let mut info       = vec![];
        let mut action     = vec![];
        let mut status     = vec![];
        let mut projects   = vec![];

        for cmd in changes.iter() {
            match cmd {
                ModifyFileKind::SetTypeInfo   => info    .push(cmd),
                ModifyFileKind::SetAction (_) => action  .push(cmd),
                ModifyFileKind::SetStatus (_) => status  .push(cmd),
                ModifyFileKind::SetProject(_) => projects.push(cmd),
                ModifyFileKind::AddTag    (_) => {},
            }
        }

        macro_rules! check {
            ($first:expr, $second:expr, $err:expr) => {
                if !$first.is_empty() && !$second.is_empty() {
                    Err($err)?
                }
            };
            ($list:expr, $err:expr) => {
                if $list.len() > 1 {
                    Err($err)?
                }
            };
        }

        check!(info, action, format!("Incompatible commands, Set Info and {:?}", action));

        check!(action,   format!("Only 1 Set Action command allowed: {:?}", action));
        check!(status,   format!("Only 1 Set Status command allowed: {:?}", status));
        check!(projects, format!("Only 1 Set Project command allowed: {:?}", projects));

        Ok(())
    }

    fn nuke_action_property(&mut self) {
        debug!("Nuking action property");

        todo!()
        // self
        //     .iter_files_mut()
        //     .filter        (|f| f.is_type_action())
        //     .for_each      (|f| {
        //         f.remove_property(FmProperty::Action);
        //         f.remove_property(FmProperty::Status);

        //         f.write_file();
        //     })
        // ;
    }
}

macro_rules! get_fm_value_or_bail {
    ($components:expr, $ident:ident, $id:expr) => {{
        let prop = $components.get_component::<$ident>($id);

        let Ok(prop) = prop else {
            return;
        };

        let value = &prop.0.value;

        let Some(prop) = value.as_ref().ok() else {
            return;
        };

        prop
    }};
}

impl Index {

    #[allow(dead_code)]
    fn move_project_to_tags(&mut self) {
        debug!("move_project_to_tags");

        self.ecs.iter_files_mut(|id, file, components| {
            let project = get_fm_value_or_bail!(components, FmProjectComponent, id);

            if project.name.is_empty() {
                return;
            }

            let name = project.name.clone();

            components.add_tag                (id, name);
            components.remove_project         (id);
            components.replicate_changes_to_fm(id);
            components.write_to_disk          (id, file);
        });
    }

    #[allow(dead_code)]
    fn tag_all_actionables_containing(&mut self, re: &Regex, tag: &str) {
        debug!("tag_all_actionables_containing: {}", re.as_str());

        self.ecs.iter_files_mut(|id, file, components| {

            _ = get_fm_value_or_bail!(components, FmActionComponent, id);

            let Ok(text) = components.get_component::<MdTextComponent>(id) else {
                return;
            };

            let Some(_) = re.find(&text.text) else {
                return;
            };

            components.add_tag                (id, tag.to_owned());
            components.replicate_changes_to_fm(id);
            components.write_to_disk          (id, file);

        });
    }

    #[allow(dead_code)]
    fn convert_action_into_tag(&mut self, tag: &str, new_action: FmAction) {
        debug!("convert_action_into_tag: {tag}");

        self.ecs.iter_files_mut(|id, file, components| {

            let Ok(prop) = components.get_component::<FmActionComponent>(id) else {
                return;
            };

            let action = match &prop.0.value {
                FmPropState::Unparsed(x) => x,
                FmPropState::Parsed  (x) => &x.get_key(),
                FmPropState::None        => return,
            };

            if action != tag {
                return;
            }

            components.add_tag                (id, tag.to_owned());
            components.set_action             (id, new_action);
            components.replicate_changes_to_fm(id);
            components.write_to_disk          (id, file);
        });
    }


}

fn scan_vault(config: &Config) -> impl Iterator<Item = DirEntry> {
    WalkDir::new(&config.vault_path)
        .into_iter   ()
        .filter_entry(|e| !is_hidden(e) && !is_excluded(e.path(), config))
        .filter_map  (|e| e.ok())
}

fn is_hidden(entry: &DirEntry) -> bool {
    entry
        .file_name()
        .to_str   ()
        .map      (|f| f.starts_with("."))
        .unwrap_or(false)
}

fn ends_with(entry: &DirEntry, ext: &str) -> bool {
    entry
        .file_name()
        .to_str   ()
        .map      (|f| f.ends_with(ext))
        .unwrap_or(false)
}


fn is_excluded(path: &Path, config: &Config) -> bool {
    path
        .ancestors()
        .any      (|path| config
            .folder_excludes
            .iter()
            .any(|exclude| {
                path.ends_with(exclude)
            })
        )
}


pub fn generate_vault() {
    generator::generate_sample_vault();
}

fn build_ecs(config: &Config) -> Ecs {
    let start = Instant::now();

    let mut ecs = Ecs::new();

    let files = scan_vault(&config)
        .filter   (|f| ends_with(f, ".md"))
    ;

    for file in files {
        let path = file.path().to_path_buf();
        let id   = file_id::get_file_id(&path).unwrap();

        ecs.new_file(NewFile {
            id,
            path:     path.clone(),
            raw_text: file_shit::get_file_text(&path),
            name:     file_shit::get_file_name(&path),
        });
    }

    let duration = Instant::now() - start;
    debug!("ECS Build time: {}ms", duration.as_millis());

    ecs
}




#[derive(Debug, Default)]
pub struct VaultStats {
    pub info_total:             usize,

    pub info_archived:          usize,
    pub info_complete:          usize,


    pub actionables_total:      usize,

    /// Actionables that aren't complete or archived
    pub actionables_open:       usize,

    pub actionables_complete:   usize,
    pub actionables_archived:   usize,

    pub needs_action:           usize,
    pub needs_sorted:           usize,

    pub open_todo:              usize,
    pub open_backlog:           usize,
    pub open_entertainment:     usize,
    pub open_maybe_someday:     usize,
    pub open_waiting_for:       usize,

    pub project_files:          usize,
    // pub unqiue_projects:        usize,

    pub illegal_names:          usize,
}

impl Index {

    pub fn calc_vault_stats_ecs(&self) -> VaultStats {


        // TODO: this is slow
        // probably because this (to_file_view()) isn't how you're supposed to do ecs lol
        //
        // could also cache the stats "server side", and only reupdate on file event
        VaultStats {
            info_total:           self.ecs.get_all().filter(|x| x.is_info())                                           .count(),
            info_archived:        self.ecs.get_all().filter(|x| x.is_info() && x.status_eq(FmStatus::Archived ))       .count(),
            info_complete:        self.ecs.get_all().filter(|x| x.is_info() && x.status_eq(FmStatus::Completed))       .count(),
            actionables_total:    self.ecs.get_all().filter(|x| x.is_actionable())                                     .count(),
            actionables_open:     self.ecs.get_all().filter(|x| x.is_actionable() && x.is_open())                      .count(),
            actionables_complete: self.ecs.get_all().filter(|x| x.is_actionable() && x.status_eq(FmStatus::Completed)) .count(),
            actionables_archived: self.ecs.get_all().filter(|x| x.is_actionable() && x.status_eq(FmStatus::Archived))  .count(),


            needs_action:         self.ecs.get_all().filter(|x| x.needs_action_assigned())                             .count(),
            needs_sorted:         self.ecs.get_all().filter(|x| x.needs_sorting())                                     .count(),

            open_todo:            self.ecs.get_all().filter(|x| x.is_open() && x.action_eq(FmAction::Todo))            .count(),
            open_backlog:         self.ecs.get_all().filter(|x| x.is_open() && x.action_eq(FmAction::Backlog))         .count(),
            open_entertainment:   0,
            // open_entertainment:   self.ecs.get_all().filter(|x| x.is_open() && x.action_eq(FmAction::Entertainment))   .count(),
            open_maybe_someday:   self.ecs.get_all().filter(|x| x.is_open() && x.action_eq(FmAction::MaybeSomeday))    .count(),
            open_waiting_for:     self.ecs.get_all().filter(|x| x.is_open() && x.action_eq(FmAction::WaitingFor))      .count(),

            project_files:        0,

            illegal_names:        self.ecs.get_component_counts::<IllegalNameComponent>()

        }

    }
}



impl PartialEq for FileView {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}


impl<'a> From<EcsFileView<'a>> for FileView {
    fn from(value: EcsFileView) -> Self {

        let mut props = vec![];

        if value.illegal_name {
            props.push(Property::IllegalName);
        }

        if let Some(proj) = value.project {
            props.push(Property::Project(proj.name.clone()));
        }

        for tag in value.tags {
            props.push(Property::Tag(tag.to_owned()));
        }

        FileView {
            id:   value.id,
            name: value.file.name.clone(),
            props,
        }
    }
}




#[cfg(test)]
mod tests {
    use super::*;

    impl Config {
        pub fn with_excludes(excludes: Vec<String>) -> Self {
            let mut x = Self::default();
            x.folder_excludes = excludes;

            x
        }
    }

    #[test]
    fn test_is_excluded() {
        let config = Config::with_excludes(vec![
            "exclude"     .to_string(),
            "also exclude".to_string(),
        ]);

        let test = |name| is_excluded(&PathBuf::from(name), &config);


        assert_eq!(test("should/exclude/file.md"),      true);
        assert_eq!(test("should/exclude"),              true);
        assert_eq!(test("should/also exclude/file.md"), true);
        assert_eq!(test("should/not exclude/file.md"),  false);
        assert_eq!(test("should/not/exclude.md"),       false);



        let config = Config::with_excludes(vec![
            "exclude.md".to_string(),
        ]);

        let test = |name| is_excluded(&PathBuf::from(name), &config);

        assert_eq!(test("should/exclude.md"), true);

    }
}
