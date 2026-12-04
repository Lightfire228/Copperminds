
use yaml_serde::{Mapping, Value, from_value, to_value};

use crate::{prelude::*, vault::{ecs::components::FmPropState, fm::{FmAction, FmProject, FmProperty, FmStatus, FmTags, FmType, GetKey}}};


pub struct FrontmatterYaml {
    pub type_:   FmPropState<FmType>,
    pub action:  FmPropState<FmAction>,
    pub status:  FmPropState<FmStatus>,
    pub project: FmPropState<FmProject>,
    pub tags:    FmPropState<FmTags>,
}


pub struct Parsed {
    pub fm: Option<Mapping>,
    pub md: String,
}


struct Extract {
    pub fm: Option<String>,
    pub md: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyError {
    PropertyNotFound,
    ValueNotFound,
    PropertyIsList,
    PropertyIsMapping,
    PropertyIsTagged,
}

pub enum _PropertyListError {
    PropertyNotFound,
}


pub fn parse_md_file(text: &str) -> Parsed {

    let blank = || {
        return Parsed {
            fm:      None,
            md:      text.to_string(),
        }
    };

    let extract = extract_frontmatter_text(text);

    let Some(fm) = extract.fm else {
        return blank();
    };

    let Some(fm)   = yaml_serde::from_str::<Mapping>(&fm).ok() else {
        return blank();
    };

    Parsed {
        fm: Some(fm),
        md: extract.md,
    }
}

impl From<&Mapping> for FrontmatterYaml {
    fn from(fm: &Mapping) -> Self {
        Self {
            type_:     parse_prop   (fm, FmProperty::Type),
            action:    parse_prop   (fm, FmProperty::Action),
            status:    parse_prop   (fm, FmProperty::Status),
            project:   parse_project(fm, FmProperty::Project),
            tags:      parse_tags   (fm, FmProperty::Tags),
        }
    }
}


fn parse_prop<T>(fm: &Mapping, kind: FmProperty) -> FmPropState<T>
where
    T: GetKey + for<'a> TryFrom<&'a str>
{

    let Some(x) = fm_get_property_str(fm, kind).ok() else {
        return FmPropState::None;
    };

    let Ok(x) = T::try_from(x.as_str()) else {
        warn!("unknown {} prop: {x}", kind.get_key());
        return FmPropState::Unparsed(x);
    };

    FmPropState::Parsed(x)
}

fn _parse_bool(fm: &Mapping, prop: FmProperty) -> Option<bool> {

    let prop_name = prop.get_key();

    let x = fm.get(&prop_name)?;

    let x = match x {
        Value::Null    => None?,
        Value::Bool(x) => x,

        _ => {
            warn!("unknown bool prop '{prop_name}: {x:?}'");
            None?
        }
    };

    Some(*x)
}

fn parse_project(fm: &Mapping, prop: FmProperty) -> FmPropState<FmProject> {

    let prop_name = prop.get_key();

    let Some(x) = fm.get(&prop_name) else {
        return FmPropState::None;
    };

    FmPropState::Parsed(match x {
        Value::Null       => return FmPropState::None,
        Value::String (s) => FmProject { name: s.clone(), is_workspace: false },
        Value::Mapping(_) => {

            let Some(value) = from_value(x.clone())
                .inspect_err(|_| {
                    warn!("unknown project prop '{prop_name}: {x:?}'");
                })
                .ok()
            else {
                return FmPropState::None;
            };

            value
        }

        _ => {
            warn!("unknown {prop_name} prop: {x:?}");
            return FmPropState::None;
        }
    })
}

fn parse_tags(fm: &Mapping, prop: FmProperty) -> FmPropState<FmTags> {

    let prop_name = prop.get_key();

    let Some(x) = fm.get(&prop_name) else {
        return FmPropState::None;
    };

    FmPropState::Parsed(match x {
        Value::Null       => return FmPropState::None,
        Value::String (s) => FmTags { tags: vec![s.clone()] },
        Value::Mapping(_) => {
            let Some(value) = from_value(x.clone())
                .inspect_err(|_| {
                    // TODO: should these panic instead?
                    // they might get overwritten by accident otherwise
                    warn!("unknown list prop '{prop_name}: {x:?}'");
                })
                .ok()
            else {
                return FmPropState::None;
            };

            value
        }
        Value::Sequence(x) => {
            let tags = x.iter().map(yaml_val_to_str).collect();

            let Ok(tags) = tags else {
                warn!("unable to convert {prop_name} prop: {x:?}");
                return FmPropState::None;
            };


            FmTags { tags }
        }

        _ => {
            warn!("unknown {prop_name} prop: {x:?}");
            return FmPropState::None;
        }
    })
}



// fn parse_project(fm: &Mapping) -> Option<FmProject> {
//
//     let prop    = FmProperty::Project;
//     let project = fm.get(prop.get_key())?;
//
//     let mapping = match project {
//         Value::String(name) => return Some(FmProject {
//             name:         name.clone(),
//             is_workspace: false,
//         }),
//
//         Value::Mapping(mapping) => mapping,
//
//         _  => None?,
//     };
//
//     yaml_serde::from_value(Value::Mapping(mapping.to_owned())).ok()
// }


fn fm_get_property_str(fm: &Mapping, prop: FmProperty) -> Result<String, PropertyError> {
    yaml_get_val_by_name(fm, &prop.get_key())
}

fn yaml_get_val_by_name(fm: &Mapping, name: &str) -> Result<String, PropertyError> {
    let prop = fm.get(name) .ok_or(PropertyError::PropertyNotFound)?;

    yaml_val_to_str(prop)
}

fn yaml_val_to_str(value: &Value) -> Result<String, PropertyError> {

    Ok(match value {
        Value::Bool    (x) => x.to_string(),
        Value::Number  (x) => x.to_string(),
        Value::String  (x) => x.to_owned (),
        Value::Sequence(x) => {

            match x.len() {
                1 => yaml_val_to_str(&x[0])?,

                0 => Err(PropertyError::ValueNotFound)?,
                _ => Err(PropertyError::PropertyIsList)?,
            }
        }

        Value::Mapping(_) => Err(PropertyError::PropertyIsMapping)?,
        Value::Tagged (_) => Err(PropertyError::PropertyIsTagged)?,
        Value::Null       => Err(PropertyError::ValueNotFound)?,
    })
}


fn extract_frontmatter_text(text: &str) -> Extract {

    // (?ms) set flags
    // m     multi-line mode: ^ and $ match begin/end of line
    // s     allow . to match \n
    //
    // - obsidian doesn't consider spaces after a --- fence to be a valid frontmatter section
    //   and \n matches crlf
    // - obsidian *does* consider an empty fm to be valid
    build_regex!(RE = r"^(?ms)---\n(.*?)\n---\n(.*)");

    let Some(captures) = RE.captures(&text) else {
        return Extract {
            fm: None,
            md: text.to_string(),
        }
    };

    let fm   = captures[1].to_string();
    let body = captures[2].to_string();

    Extract {
        fm: Some(fm),
        md: body,
    }

}


fn _yaml_get_val_list_by_name(fm: &Mapping, name: &str) -> Result<Vec<String>, _PropertyListError> {

    let prop  = fm.get(name).ok_or(_PropertyListError::PropertyNotFound)?;
    let empty = vec![];

    // this doesn't catch tagged values, but i don't use those so /shrug
    let values = match prop {
        Value::Null             => &empty,
        Value::Sequence(values) => values,
        _ => panic!("value is not a list")
    };

    let values: Vec<_> = values
        .into_iter ()
        .filter_map(|v| v
            .as_str()
            .map   (|v| v.to_owned())
        )
        .collect   ()
    ;

    Ok(values)
}





/// The main concern here is avoiding data loss.
/// Nothing should change the file in any way other than the intended effect
#[cfg(test)]
mod tests {
    use std::{path::{PathBuf}, vec};

    use yaml_serde::Mapping;

use crate::test_utils::{id, load_file};

    use super::*;


    fn load_test_bodies() -> Vec<String> {
        vec![
            load_file("parsing/test_body_01.md"),
            load_file("parsing/test_body_02.md"),
        ]
    }

    #[test]
    fn test_parsing_no_fm() {

        let bodies = load_test_bodies();

        let invalid_fm = vec![
            load_file("parsing/invalid_fm_01.yaml"),
            load_file("parsing/invalid_fm_02.yaml"),
            load_file("parsing/invalid_fm_03.yaml"),
            load_file("parsing/invalid_fm_04.yaml"),
        ];

        struct Test {
            body: String,
            fm:   Option<String>,
        }

        let mut tests = Vec::new();

        for fm in invalid_fm {
            let fm = fm.trim();

            for body in bodies.iter() {

                tests.push(Test {
                    body: format!("---\n{fm}\n---\n{body}"),
                    fm:   Some(fm.to_string()),
                });
            }
        }

        tests.extend(bodies.into_iter().map(|x| Test {
            body: x,
            fm:   None,
        }));


        for test in tests {
            let extract = extract_frontmatter_text(&test.body);
            let parsed  = parse_md_file(&test.body);

            assert_eq!(parsed .fm, None);
            assert_eq!(parsed .md, test.body);

            assert_eq!(extract.fm, test.fm);

        }
    }

    #[test]
    fn test_parsing_fm() {

        let bodies = load_test_bodies();

        let fms = vec![
            load_file("parsing/valid_fm_01.yaml"),
            load_file("parsing/valid_fm_01.yaml"),

            // test empty front matter
            "".to_string(),
        ];

        for fm in fms {
            for body in bodies.iter() {

                let fm = fm.trim();

                let text    = format!("---\n{fm}\n---\n{body}");
                let extract = extract_frontmatter_text(&text);
                let parsed  = parse_md_file(&text);

                assert_ne!(parsed .fm, None);
                assert_eq!(parsed .md, *body);

                assert_eq!(extract.fm.unwrap(), fm);
            }
        }
    }

    #[test]
    #[ignore = "TODO"]
    fn test_parsing_project() {
        todo!()
    }

    #[test]
    fn test_parsing_tags() {
        let fm_yaml = from_yaml(r#"
            tags:
              - tag_1
              - tag_2
        "#);

        let fm_parsed: FrontmatterYaml = (&fm_yaml).into();

        assert_eq!(fm_parsed.tags, FmPropState::Parsed(FmTags { tags: vec![
            "tag_1".into(),
            "tag_2".into(),
        ]}));


    }

    fn from_yaml(text: &str) -> Mapping {
        yaml_serde::from_str(text).unwrap()
    }


    #[test]
    fn test_property_coercion() {
        let test = from_yaml(r#"
            bool:   true
            number: 42
            single:
                - thingy

            empty: []
            many:
                - thingy 1
                - thingy 2

            map:
                a: b
                b: c
        "#);

        assert_eq!(yaml_get_val_by_name(&test, "bool")  .unwrap(), "true");
        assert_eq!(yaml_get_val_by_name(&test, "number").unwrap(), "42");
        assert_eq!(yaml_get_val_by_name(&test, "single").unwrap(), "thingy");

        assert_eq!(yaml_get_val_by_name(&test, "empty").unwrap_err(), PropertyError::ValueNotFound);
        assert_eq!(yaml_get_val_by_name(&test, "many") .unwrap_err(), PropertyError::PropertyIsList);
        assert_eq!(yaml_get_val_by_name(&test, "map")  .unwrap_err(), PropertyError::PropertyIsMapping);
    }


}
