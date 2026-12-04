use std::mem;

use yaml_serde::{Mapping, Value, to_value};

use crate::vault::{ecs::{Components, Ecs, FileId, components::*}, fm::{FmAction, FmProject, FmProperty, FmStatus, FmTags, FmType, GetKey}};


#[allow(dead_code)]
impl Components {

    pub fn replicate_changes_to_fm(&mut self, id: FileId) {

        let fm = self.get_component_or_insert::<FmYamlComponent, _>(id, || FmYamlComponent(FmProp::new_modified(Mapping::new())));
        let fm = fm.0.value.get_or_insert_with(|| Mapping::new());

        let mut fm = mem::take(fm);

        let fm_components = self
            .components
            .iter_mut  ()
            .filter_map(|x| x
                .1
                .get_component_mut(&id)
                .map              (|x| x.fm_component_mut())
                .flatten          ()
            )
        ;

        for comp in fm_components {
            comp.replicate_changes(&mut fm);
            comp.set_modified     (false);
        }

        self.set_component(id, FmYamlComponent(FmProp::new_modified(fm)));
    }

    pub fn set_info(&mut self, id: FileId) {
        self.remove_empty_flag(id);

        self.set_type(id, FmType::Info);
    }

    pub fn set_action(&mut self, id: FileId, action: FmAction) {
        self.remove_empty_flag(id);

        self.set_type     (id, FmType::Action);
        self.set_component(id, FmActionComponent(FmProp::new_modified(action)));
    }

    pub fn remove_action(&mut self, id: FileId) {
        _ = self
            .get_component_mut::<FmActionComponent>(id)
            .map(|x| x.0.clear())
        ;
    }

    pub fn set_status(&mut self, id: FileId, status: FmStatus) {
        self.remove_empty_flag(id);

        self.set_component(id, FmStatusComponent(FmProp::new_modified(status)));
    }

    pub fn remove_status(&mut self, id: FileId) {
        _ = self
            .get_component_mut::<FmStatusComponent>(id)
            .map(|x| x.0.clear())
        ;
    }

    pub fn set_project_name(&mut self, id: FileId, name: String) {
        self.remove_empty_flag(id);

        let is_workspace = self
            .get_component::<FmProjectComponent>(id)

            .map      (|x| x.0.value.as_ref().is_some_and(|x| x.is_workspace))
            .unwrap_or(false)
        ;

        self.set_project(id, FmProject{
            name,
            is_workspace,
        });

    }

    pub fn set_project(&mut self, id: FileId, project: FmProject) {
        self.remove_empty_flag(id);

        self.set_component(id, FmProjectComponent(FmProp::new_modified(project)));
    }

    pub fn remove_project(&mut self, id: FileId) {
        _ = self
            .get_component_mut::<FmProjectComponent>(id)
            .map(|x| x.0.clear())
        ;
    }

    fn set_type(&mut self, id: FileId, type_: FmType) {
        self.remove_empty_flag(id);

        self.set_component(id, FmTypeComponent(FmProp::new_modified(type_)));
    }

    pub fn remove_type(&mut self, id: FileId)  {
        _ = self
            .get_component_mut::<FmTypeComponent>(id)
            .map(|x| x.0.clear())
        ;
    }

    pub fn add_tag(&mut self, id: FileId, tag: String) {
        self.remove_empty_flag(id);

        // TODO: need some convenience functions for constructing components
        let prop = &mut self.get_component_or_insert(id, || FmTagsComponent(FmProp::new_modified(Default::default()))).0;
        let tags = &mut prop.value.get_or_insert_default().tags;

        let exists = tags
            .iter   ()
            .find   (|x| eq_tags(x, &tag))
            .is_some()
        ;

        if exists {
            return;
        }

        prop.modified = true;
        tags.push(tag);
    }

    pub fn remove_tag(&mut self, id: FileId, tag: &str)  {
        let Ok(prop) = self.get_component_mut::<FmTagsComponent>(id) else {
            return;
        };

        let prop = &mut prop.0;

        let Some(tags) = &mut prop.value.as_mut().ok() else {
            return;
        };

        let tags = &mut tags.tags;

        let found = tags
            .iter      ()
            .enumerate ()
            .rfind     (|(_, x)| eq_tags(x, tag))
        ;

        let Some(found) = found else {
            return;
        };

        prop.modified = true;
        tags.remove(found.0);


        if tags.is_empty() {
            prop.value = Default::default();
        }
    }

    pub fn clear_tags(&mut self, id: FileId) {
        _ = self
            .get_component_mut::<FmTagsComponent>(id)
            .map(|x| x.0.clear())
        ;
    }


    fn remove_empty_flag(&mut self, id: FileId) {
        _ = self.remove_component::<EmptyFileComponent>(id);
    }

}

macro_rules! impl_api {
    ($name:ident($($args:tt: $ty:ty),* $(,)?)) => {
        impl Ecs {

            #[allow(dead_code)]
            pub fn $name(&mut self, $($args: $ty),*) {
                self.components.$name($($args),*)
            }
        }
    };
}

impl_api!(replicate_changes_to_fm(id: FileId));
impl_api!(set_info               (id: FileId));
impl_api!(set_action             (id: FileId, action:  FmAction));
impl_api!(remove_action          (id: FileId));
impl_api!(set_status             (id: FileId, status:  FmStatus));
impl_api!(remove_status          (id: FileId));
impl_api!(set_project_name       (id: FileId, name:    String));
impl_api!(set_project            (id: FileId, project: FmProject));
impl_api!(remove_project         (id: FileId));
impl_api!(remove_type            (id: FileId));
impl_api!(add_tag                (id: FileId, tag:     String));
impl_api!(remove_tag             (id: FileId, tag:     &str));
impl_api!(clear_tags             (id: FileId));

fn eq_tags(a: &str, b: &str) -> bool {
    // TODO: case?
    a == b
}




/// The main concern here is avoiding data loss.
/// Nothing should change the file in any way other than the intended effect
#[cfg(test)]
mod tests {
    use yaml_serde::Number;

    use crate::{test_utils::fm, vault::fm::{FmAction, FmStatus, FmType}};

    use super::*;


    fn get_fm(ecs: &Ecs, id: FileId) -> &Mapping {
        &ecs
            .components
            .get_component::<FmYamlComponent>(id)
            .expect("missing fm yaml component")
            .0
            .value
            .as_ref()
            .ok    ()
            .expect("missing fm yaml value")
    }

    #[test]
    fn test_mutations() {

        let mut ecs = Ecs::default();

        let id = fm!(ecs, );

        macro_rules! and_test {
            ($test:expr) => {
                ecs.replicate_changes_to_fm(id);

                assert_eq!(get_fm(&ecs, id), &$test);
            };
        }

        // Add props
        ecs.set_info(id);
        and_test!(fm!(FmProperty::Type => FmType::Info));

        ecs.set_status(id, FmStatus::Archived);
        and_test!(fm!(
            FmProperty::Type   => FmType  ::Info,
            FmProperty::Status => FmStatus::Archived,
        ));

        ecs.set_action(id, FmAction::Backlog);
        and_test!(fm!(
            FmProperty::Type   => FmType  ::Action,
            FmProperty::Status => FmStatus::Archived,
            FmProperty::Action => FmAction::Backlog,
        ));

        ecs.set_project_name(id, "proj".to_string());
        and_test!(fm!(
            FmProperty::Type    => FmType  ::Action,
            FmProperty::Status  => FmStatus::Archived,
            FmProperty::Action  => FmAction::Backlog,
            FmProperty::Project => "proj",
        ));

        ecs.set_project(id, FmProject {
            name:         "proj".to_string(),
            is_workspace: true,
        });
        and_test!(fm!(
            FmProperty::Type    => FmType  ::Action,
            FmProperty::Status  => FmStatus::Archived,
            FmProperty::Action  => FmAction::Backlog,
            FmProperty::Project => fm!(
                "name"         => "proj",
                "is_workspace" => true,
            ),
        ));

        ecs.add_tag(id, "tag1".to_owned());
        and_test!(fm!(
            FmProperty::Type    => FmType  ::Action,
            FmProperty::Status  => FmStatus::Archived,
            FmProperty::Action  => FmAction::Backlog,
            FmProperty::Project => fm!(
                "name"         => "proj",
                "is_workspace" => true,
            ),
            FmProperty::Tags    => FmTags {
                tags: vec!["tag1".to_owned()]
            },
        ));

        ecs.add_tag(id, "tag2".to_owned());
        and_test!(fm!(
            FmProperty::Type    => FmType  ::Action,
            FmProperty::Status  => FmStatus::Archived,
            FmProperty::Action  => FmAction::Backlog,
            FmProperty::Project => fm!(
                "name"         => "proj",
                "is_workspace" => true,
            ),
            FmProperty::Tags    => FmTags {
                tags: vec![
                    "tag1".to_owned(),
                    "tag2".to_owned(),
                ]
            },
        ));



        // Remove props
        ecs.remove_tag(id, "tag1");
        and_test!(fm!(
            FmProperty::Type    => FmType  ::Action,
            FmProperty::Status  => FmStatus::Archived,
            FmProperty::Action  => FmAction::Backlog,
            FmProperty::Project => fm!(
                "name"         => "proj",
                "is_workspace" => true,
            ),
            FmProperty::Tags    => FmTags {
                tags: vec![
                    "tag2".to_owned(),
                ]
            },
        ));

        ecs.remove_tag(id, "tag2");
        and_test!(fm!(
            FmProperty::Type    => FmType  ::Action,
            FmProperty::Status  => FmStatus::Archived,
            FmProperty::Action  => FmAction::Backlog,
            FmProperty::Project => fm!(
                "name"         => "proj",
                "is_workspace" => true,
            ),
        ));

        ecs.remove_project(id);
        and_test!(fm!(
            FmProperty::Type   => FmType  ::Action,
            FmProperty::Status => FmStatus::Archived,
            FmProperty::Action => FmAction::Backlog,
        ));

        ecs.remove_type(id);
        and_test!(fm!(
            FmProperty::Status => FmStatus::Archived,
            FmProperty::Action => FmAction::Backlog,
        ));

        ecs.remove_action(id);
        and_test!(fm!(
            FmProperty::Status => FmStatus::Archived,
        ));

        ecs.remove_status(id);
        and_test!(fm!());
    }

    #[test]
    fn test_unrelated_props() {
        use crate::vault::ecs::mut_props::*;

        let mut ecs = Ecs::default();

        let og_fm = fm!(
            "foo"         => true,
            "bar"         => "2000-01-01",
            "none"        => Value::Null,
            "lorem ipsum" => "dolor salut",

            "baz" => fm!(
                "nested" => true,
                "ooga"   => 10,
                "booga"  => 10.0,
            ),
        );

        let id = ecs.load_fm_test(og_fm.clone());

        // make a bunch of changes
        ecs.set_info               (id);
        ecs.replicate_changes_to_fm(id);

        ecs.set_status             (id, FmStatus::Completed);
        ecs.replicate_changes_to_fm(id);

        ecs.set_action             (id, FmAction::Backlog);
        ecs.replicate_changes_to_fm(id);


        let modified_fm = get_fm(&ecs, id);

        for key in og_fm.keys() {
            let expected = og_fm      .get(key).unwrap();
            let modified = modified_fm.get(key).unwrap();

            assert_eq!(expected, modified);
        }

        // remove those changes
        ecs.remove_type            (id);
        ecs.replicate_changes_to_fm(id);

        ecs.remove_status          (id);
        ecs.replicate_changes_to_fm(id);

        ecs.remove_action          (id);
        ecs.replicate_changes_to_fm(id);


        let modified_fm = get_fm(&ecs, id);
        assert_eq!(&og_fm, modified_fm);
    }

    #[test]
    fn test_name_collision() {
        use crate::vault::ecs::mut_props::*;

        let mut ecs = Ecs::default();

        let og_fm = fm!(
            "foo"         => true,
            "bar"         => "2000-01-01",
            "none"        => Value::Null,
            "lorem ipsum" => "dolor salut",

            // Make sure this stays intact
            "action" => fm!(
                "nested" => true,
                "ooga"   => 10,
                "booga"  => 10.0,
            ),
        );

        let id = ecs.load_fm_test(og_fm.clone());

        // make a bunch of changes
        ecs.set_info               (id);
        ecs.replicate_changes_to_fm(id);

        ecs.set_status             (id, FmStatus::Completed);
        ecs.replicate_changes_to_fm(id);

        let modified_fm = get_fm(&ecs, id);

        for key in og_fm.keys() {
            let expected = og_fm      .get(key).unwrap();
            let modified = modified_fm.get(key).unwrap();

            assert_eq!(expected, modified);
        }

        // remove those changes
        ecs.remove_type            (id);
        ecs.replicate_changes_to_fm(id);

        ecs.remove_status          (id);
        ecs.replicate_changes_to_fm(id);

        let modified_fm = get_fm(&ecs, id);
        assert_eq!(&og_fm, modified_fm);
    }
}
