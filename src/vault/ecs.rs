mod delete_empty_unnamed;
mod parse;
mod mut_props;
mod to_text;

pub mod file_view;
pub mod components;

use std::{any::{Any, TypeId}, collections::{HashMap, hash_map}, path::{Path, PathBuf}};
use yaml_serde::Mapping;


type FileId = file_id::FileId;

pub use file_view::EcsFileView;
pub use parse    ::NewFile;

use crate::{config::Config, vault::{ecs::components::*, fm::{FmAction, FmStatus, FmType}}};
use super::build_regex;

static CAST_ERR: &str = "the types done got all fucked up";

#[derive(Default)]
pub struct Ecs {

    file:       HashMap<FileId, File>,

    components: Components,
}

#[derive(Default)]
pub struct Components {
    components: HashMap<TypeId, Box<dyn ComponentList>>,
}

#[derive(Debug)]
pub struct File {
    pub name:     String,
    pub unnamed:  bool,

    /// is the absolute file path to the file
    pub path:     PathBuf,

    /// this is for debugging purposes
    /// mainly to confirm there haven't been any untracked changes since the last vault scan
    pub raw_text: String,
}

#[allow(dead_code)]
trait ComponentList: Any + Send + 'static {
    fn remove(&mut self, id: &FileId);

    fn is_fm_component(&self) -> bool;

    fn get_component_mut(&mut self, id: &FileId) -> Option<&mut dyn Component>;

    fn iter_mut(&mut self) -> Vec<&mut dyn Component>;
}


impl<T> ComponentList for HashMap<FileId, T>
where
    T: Component,
{
    fn remove(&mut self, id: &FileId) {
        self.remove(id);
    }

    fn is_fm_component(&self) -> bool {
        self.iter().next().is_some_and(|x| x.1.fm_component().is_some())
    }

    fn get_component_mut(&mut self, id: &FileId) -> Option<&mut dyn Component> {
        self.get_mut(id).map(|x| x as &mut dyn Component)
    }

    fn iter_mut(&mut self) -> Vec<&mut dyn Component> {
        self.values_mut().map(|x| x as &mut dyn Component).collect()
    }

}

type ComponentMap<T> = HashMap<FileId, T>;



impl Ecs {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn add_component<T: Component>(&mut self, comp_id: FileId, value: T) {
        let list = self.components.get_comp_list_or_insert();

        list.insert(comp_id, value);
    }

    // --- queries

    pub fn get_all(&self) -> impl Iterator<Item = EcsFileView<'_>> {
        self.file.iter().map(|x| self.components.to_file_view(*x.0, x.1))
    }

    pub fn get(&self, id: FileId) -> Option<EcsFileView<'_>> {
        self.file.get(&id).map(|x| self.components.to_file_view(id, x))
    }

    pub fn _to_file_view<'a>(&'a self, id: FileId) -> Option<EcsFileView<'a>> {
        let file = self.file.get(&id)?;

        Some(self.components.to_file_view(id, file))
    }

    pub fn get_component_counts<'a, T: Component>(&'a self) -> usize {
        self.components.get_component_counts::<T>()
    }

    pub fn _iter_files(&self) -> impl Iterator<Item = (&FileId, &File)> {
        self.file.iter()
    }

    pub fn iter_files_mut<F>(&mut self, f: F)
    where
        F: Fn(FileId, &mut File, &mut Components) -> ()
    {
        for (id, file) in self.file.iter_mut() {
            f(*id, file, &mut self.components);
        }
    }

    /// Removes file from all components.
    /// NOTE: does not delete file from disk
    pub fn remove_file(&mut self, id: FileId) -> File {
        self
            .components
            .components
            .iter_mut()
            .for_each(|x| {
                x.1.remove(&id);
            })
        ;

        self.file.remove(&id).unwrap()
    }

}

impl Components {
    pub fn _iter_components<T: Component>(&self) -> impl Iterator<Item = (&FileId, &T)> {
        self.get_comp_list().unwrap().iter()
    }

    pub fn _iter_components_mut<T: Component>(&mut self) -> impl Iterator<Item = (&FileId, &mut T)> {
        self.get_comp_list_mut().unwrap().iter_mut()
    }


    fn to_file_view<'a>(&'a self, id: FileId, file: &'a File) -> EcsFileView<'a> {
        let fm: Option<&FmYamlComponent> = self.get_component(id).ok();

        macro_rules! get_fm_prop {
            ($ty:ty) => {
                self.get_component::<$ty>(id).ok().and_then(|p| p.0.value.as_ref().ok())
            };
        }

        EcsFileView {
            id,
            file,
            md_text:      self.get_component(id).ok(),
            empty:        self.get_component::<EmptyFileComponent>  (id).is_ok(),
            illegal_name: self.get_component::<IllegalNameComponent>(id).is_ok(),

            type_:        get_fm_prop!(FmTypeComponent),
            action:       get_fm_prop!(FmActionComponent),
            status:       get_fm_prop!(FmStatusComponent),
            project:      get_fm_prop!(FmProjectComponent),
            tags:         get_fm_prop!(FmTagsComponent)
                .map_or_default(|x| x.tags.iter().map(|x| x.as_str()).collect())
            ,
            fm,
        }
    }

    pub fn get_component_counts<'a, T: Component>(&'a self) -> usize {
        self.get_comp_list::<T>().map_or_else(|| 0, |x| x.len())
    }

}

impl Components {

    pub fn get_component<T: Component>(&self, comp_id: FileId) -> Result<&T, ComponentError> {
        type Er = ComponentError;

        let list = self
            .get_comp_list()
            .ok_or(Er::NoComponentsOfThatType)?;

        Ok(list
            .get(&comp_id)
            .ok_or(Er::ComponentNotFound)?
        )
    }

    pub fn get_component_mut<T: Component>(&mut self, comp_id: FileId) -> Result<&mut T, ComponentError> {
        type Er = ComponentError;

        let list = self
            .get_comp_list_mut()
            .ok_or(Er::NoComponentsOfThatType)?;

        Ok(list
            .get_mut(&comp_id)
            .ok_or(Er::ComponentNotFound)?
        )
    }

    pub fn get_component_or_insert<T, F>(&mut self, comp_id: FileId, func: F) -> &mut T
    where
        T: Component,
        F: Fn() -> T
    {

        self
            .get_comp_list_or_insert()

            .entry         (comp_id)
            .or_insert_with(func)
    }

    pub fn set_component<T>(&mut self, comp_id: FileId, value: T)
    where
        T: Component
    {

        self
            .get_comp_list_or_insert()

            .entry       (comp_id)
            .insert_entry(value)
        ;
    }

    pub fn remove_component<T: Component>(&mut self, comp_id: FileId) -> Result<T, ComponentError> {
        let list = self.get_comp_list_mut().ok_or(ComponentError::NoComponentsOfThatType)?;

        list.remove(&comp_id).ok_or(ComponentError::ComponentNotFound)
    }


    // utils
    fn get_comp_list<T: Component>(&self) -> Option<&ComponentMap<T>> {
        let type_id = map_id::<T>();

        let list = self.components.get(&type_id)?.as_ref() as &dyn Any;

        Some(list
            .downcast_ref()
            .expect(CAST_ERR)
        )
    }

    fn get_comp_list_mut<T: Component>(&mut self) -> Option<&mut ComponentMap<T>> {
        let type_id = map_id::<T>();

        let list = self.components.get_mut(&type_id)?.as_mut() as &mut dyn Any;

        Some(list
            .downcast_mut()
            .expect(CAST_ERR)
        )
    }

    fn get_comp_list_or_insert<T: Component>(&mut self) -> &mut HashMap<FileId, T> {
        let type_id = map_id::<T>();

        let list = self
            .components
            .entry(type_id)
            .or_insert_with(|| Box::new(HashMap::<FileId, T>::new()))
            .as_mut()
        ;


        (list as &mut dyn Any)
            .downcast_mut::<HashMap<FileId, T>>()
            .expect(CAST_ERR)
    }

}

#[inline(always)]
fn map_id<T: Component>() -> TypeId {
    TypeId::of::<HashMap<FileId, T>>()
}



// impl ComponentKind {
//     fn all() -> Vec<Self> {
//         all::<ComponentKind>().collect()
//     }
// }

#[derive(Debug)]
pub enum ComponentError {
    NoComponentsOfThatType,
    ComponentNotFound,
}


#[cfg(test)]
mod tests {

    use yaml_serde::{Mapping, Value};

    use crate::{test_utils::{self, fm, id, mapping_to_str}, vault::fm::{FmAction, FmProperty, FmStatus, FmType, GetKey}};
    use super::parse::*;

    use super::*;


    fn s<T: GetKey>(value: T) -> String {
        value.get_key()
    }

    #[test]
    fn test_type_sorting() {

        let mut ecs = Ecs::default();

        let untyped = fm!(ecs, );
        let info    = fm!(ecs, FmProperty::Type => s(FmType::Info));
        let action  = fm!(ecs, FmProperty::Type => s(FmType::Action));


        let untyped = ecs.get(untyped).unwrap();
        let info    = ecs.get(info)   .unwrap();
        let action  = ecs.get(action) .unwrap();

        assert_eq!(untyped.needs_type(), true , "untyped");
        assert_eq!(info   .needs_type(), false, "info");
        assert_eq!(action .needs_type(), false, "action");

        assert!(info  .is_info());
        assert!(info  .type_eq(FmType::Info));
        assert!(action.type_eq(FmType::Action));
    }

    #[test]
    fn test_action_sorting() {

        let mut ecs = Ecs::default();

        let no_action_info     = fm!(ecs, FmProperty::Type => s(FmType::Info));
        let no_action          = fm!(ecs,                                        FmProperty::Action => s(FmAction::Todo));
        let needs_action       = fm!(ecs, FmProperty::Type => s(FmType::Action));
        let action_todo        = fm!(ecs, FmProperty::Type => s(FmType::Action), FmProperty::Action => s(FmAction::Todo));
        let action_waiting_for = fm!(ecs, FmProperty::Type => s(FmType::Action), FmProperty::Action => s(FmAction::WaitingFor));


        let no_action_info     = ecs.get(no_action_info)    .unwrap();
        let no_action          = ecs.get(no_action)         .unwrap();
        let needs_action       = ecs.get(needs_action)      .unwrap();
        let action_todo        = ecs.get(action_todo)       .unwrap();
        let action_waiting_for = ecs.get(action_waiting_for).unwrap();

        assert_eq!(no_action_info    .needs_action_assigned(), false, "no_action_info     needs_action_assigned");
        assert_eq!(no_action         .needs_action_assigned(), false, "no_action          needs_action_assigned");
        assert_eq!(needs_action      .needs_action_assigned(), true,  "needs_action       needs_action_assigned");
        assert_eq!(action_todo       .needs_action_assigned(), false, "action_todo        needs_action_assigned");
        assert_eq!(action_waiting_for.needs_action_assigned(), false, "action_waiting_for needs_action_assigned");

        assert_eq!(no_action_info    .is_actionable(),         false, "no_action_info     is_actionable");
        assert_eq!(no_action         .is_actionable(),         false, "no_action          is_actionable");
        assert_eq!(needs_action      .is_actionable(),         false, "needs_action       is_actionable");
        assert_eq!(action_todo       .is_actionable(),         true,  "action_todo        is_actionable");
        assert_eq!(action_waiting_for.is_actionable(),         true,  "action_waiting_for is_actionable");
    }

    #[test]
    fn test_status_sorting() {
        let mut ecs = Ecs::default();

        let archive   = fm!(ecs, FmProperty::Status => "archive");
        let archived  = fm!(ecs, FmProperty::Status => s(FmStatus::Archived));
        let complete  = fm!(ecs, FmProperty::Status => "complete");
        let completed = fm!(ecs, FmProperty::Status => s(FmStatus::Completed));

        let archive   = ecs.get(archive  ).unwrap();
        let archived  = ecs.get(archived ).unwrap();
        let complete  = ecs.get(complete ).unwrap();
        let completed = ecs.get(completed).unwrap();

        assert_eq!(archive  .is_archived(),  true,  "archive   is_archived");
        assert_eq!(archived .is_archived(),  true,  "archived  is_archived");
        assert_eq!(complete .is_archived(),  false, "complete  is_archived");
        assert_eq!(completed.is_archived(),  false, "completed is_archived");

        assert_eq!(archive  .is_completed(), false, "archive   is_completed");
        assert_eq!(archived .is_completed(), false, "archived  is_completed");
        assert_eq!(complete .is_completed(), true,  "complete  is_completed");
        assert_eq!(completed.is_completed(), true,  "completed is_completed");
    }

    #[test]
    #[ignore = "TODO"]
    fn test_project_sorting() {
        todo!()
    }
}
