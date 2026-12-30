use crate::error::{Error, Result};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct ValidationStats {
    pub object_id_count: usize,
    pub object_uid_count: usize,
    pub object_ref_count: usize,
    pub object_uref_count: usize,
}

/// Validates a generated `.prproj` XML document before compression:
/// 1. Ensures well-formed XML syntax.
/// 2. Ensures all top-level `ObjectID` and `ObjectUID` values are unique.
/// 3. Ensures every `ObjectRef` points to an existing `ObjectID` and every `ObjectURef` points to an existing `ObjectUID`.
pub fn validate_prproj_xml(xml: &str) -> Result<ValidationStats> {
    let mut reader = Reader::from_str(xml);
    let mut depth: usize = 0;
    let mut inside_view_state_list = false;
    let mut view_state_depth: usize = 0;

    let mut object_ids: HashSet<String> = HashSet::new();
    let mut object_uids: HashSet<String> = HashSet::new();
    let mut object_refs: Vec<(String, String)> = Vec::new();
    let mut object_urefs: Vec<(String, String)> = Vec::new();

    let mut local_view_ids: HashSet<String> = HashSet::new();
    let mut local_view_refs: Vec<String> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                depth += 1;
                if tag == "ProjectViewState.List" && !inside_view_state_list {
                    inside_view_state_list = true;
                    view_state_depth = depth;
                }
                inspect_attrs(
                    &tag,
                    depth,
                    inside_view_state_list,
                    e.attributes(),
                    &mut object_ids,
                    &mut object_uids,
                    &mut object_refs,
                    &mut object_urefs,
                    &mut local_view_ids,
                    &mut local_view_refs,
                )?;
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let cur_depth = depth + 1;
                inspect_attrs(
                    &tag,
                    cur_depth,
                    inside_view_state_list,
                    e.attributes(),
                    &mut object_ids,
                    &mut object_uids,
                    &mut object_refs,
                    &mut object_urefs,
                    &mut local_view_ids,
                    &mut local_view_refs,
                )?;
            }
            Ok(Event::End(_)) => {
                if inside_view_state_list && depth == view_state_depth {
                    inside_view_state_list = false;
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(Error::GraphValidation(format!(
                    "Malformed XML at position {}: {e}",
                    reader.error_position()
                )));
            }
            _ => {}
        }
    }

    if depth != 0 {
        return Err(Error::GraphValidation(format!(
            "Unclosed XML tags remaining (depth={depth})"
        )));
    }

    for (tag, target) in &object_refs {
        if !object_ids.contains(target) {
            return Err(Error::GraphValidation(format!(
                "Dangling ObjectRef=\"{target}\" on <{tag}> (no matching ObjectID)"
            )));
        }
    }

    for (tag, target) in &object_urefs {
        if !object_uids.contains(target) {
            return Err(Error::GraphValidation(format!(
                "Dangling ObjectURef=\"{target}\" on <{tag}> (no matching ObjectUID)"
            )));
        }
    }

    for target in &local_view_refs {
        if !local_view_ids.contains(target) {
            return Err(Error::GraphValidation(format!(
                "Dangling local ObjectRef=\"{target}\" inside <ProjectViewState.List>"
            )));
        }
    }

    Ok(ValidationStats {
        object_id_count: object_ids.len(),
        object_uid_count: object_uids.len(),
        object_ref_count: object_refs.len(),
        object_uref_count: object_urefs.len(),
    })
}

#[allow(clippy::too_many_arguments)]
fn inspect_attrs<'a>(
    tag: &str,
    depth: usize,
    inside_view_state_list: bool,
    attrs: quick_xml::events::attributes::Attributes<'a>,
    object_ids: &mut HashSet<String>,
    object_uids: &mut HashSet<String>,
    object_refs: &mut Vec<(String, String)>,
    object_urefs: &mut Vec<(String, String)>,
    local_view_ids: &mut HashSet<String>,
    local_view_refs: &mut Vec<String>,
) -> Result<()> {
    for a in attrs.flatten() {
        let k = String::from_utf8_lossy(a.key.as_ref());
        let v = a.unescape_value().map(|s| s.into_owned()).unwrap_or_default();
        if inside_view_state_list {
            match k.as_ref() {
                "ObjectID" => {
                    if tag != "ProjectViewState.List" {
                        local_view_ids.insert(v);
                    }
                }
                "ObjectRef" => {
                    local_view_refs.push(v);
                }
                _ => {}
            }
            continue;
        }

        match k.as_ref() {
            "ObjectID" if depth == 2 => {
                if !object_ids.insert(v.clone()) {
                    return Err(Error::GraphValidation(format!(
                        "Duplicate top-level ObjectID=\"{v}\" on <{tag}>"
                    )));
                }
            }
            "ObjectUID" if depth == 2 => {
                if !object_uids.insert(v.clone()) {
                    return Err(Error::GraphValidation(format!(
                        "Duplicate top-level ObjectUID=\"{v}\" on <{tag}>"
                    )));
                }
            }
            "ObjectRef" => {
                object_refs.push((tag.to_string(), v));
            }
            "ObjectURef" => {
                object_urefs.push((tag.to_string(), v));
            }
            _ => {}
        }
    }
    Ok(())
}
