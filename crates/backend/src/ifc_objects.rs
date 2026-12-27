//! Counts the objects in an uploaded IFC model.
//!
//! Cadiotheka shares reusable single objects, so the upload endpoint rejects
//! models that describe a building or an assembly of many elements. Counting is
//! a plain STEP scan with type classification; no geometry is tessellated.

use std::collections::HashSet;

use ifc_lite_core::{
    AttributeValue, DecodedEntity, EntityDecoder, EntityScanner, IfcType, is_geometry_job,
    keyword_eq, nth_attribute_is_present, slot,
};

/// Counts the top-level geometry-bearing objects in `content`.
///
/// Spatial containers, annotations, grids, feature elements (openings and
/// projections), virtual elements, and parts aggregated or nested into another
/// object are not objects of their own. An assembly is not an object in its own
/// right either: it counts as each geometry it aggregates, so a model that wraps
/// several geometries into one assembly cannot pass as a single object.
pub(crate) fn count_objects(content: &[u8]) -> usize {
    let assemblies = assembly_ids(content);
    let mut decoder = EntityDecoder::new(content);
    let mut scanner = EntityScanner::new(content);
    let mut candidates = Vec::new();
    let mut parts = HashSet::new();

    while let Some((id, name, start, end)) = scanner.next_entity() {
        if keyword_eq(name, "IFCRELAGGREGATES") || keyword_eq(name, "IFCRELNESTS") {
            if let Ok(relation) = decoder.decode_at_with_id(id, start, end) {
                let aggregated = keyword_eq(name, "IFCRELAGGREGATES")
                    && relating_assembly(&relation, &assemblies);
                collect_children(&relation, name, &mut parts, aggregated);
            }
            continue;
        }
        if is_object(name, &content[start..end]) {
            candidates.push(id);
        }
    }

    candidates
        .into_iter()
        .filter(|id| !parts.contains(id))
        .count()
}

/// The ids of every `IfcElementAssembly` entity in `content`.
fn assembly_ids(content: &[u8]) -> HashSet<u32> {
    let mut scanner = EntityScanner::new(content);
    let mut assemblies = HashSet::new();
    while let Some((id, name, _start, _end)) = scanner.next_entity() {
        if IfcType::from_str(name).is_subtype_of(IfcType::IfcElementAssembly) {
            assemblies.insert(id);
        }
    }
    assemblies
}

/// Whether an aggregation's relating object is one of the `assemblies`.
fn relating_assembly(relation: &DecodedEntity, assemblies: &HashSet<u32>) -> bool {
    relation
        .attr(slot::IfcRelAggregates::RELATING_OBJECT)
        .and_then(AttributeValue::as_entity_ref)
        .is_some_and(|id| assemblies.contains(&id))
}

/// Adds the children of an aggregation or nesting relationship to `parts`.
///
/// Members aggregated into an assembly are objects of their own, so they are
/// only added when the relationship aggregates them into something else.
fn collect_children(
    relation: &DecodedEntity,
    name: &str,
    parts: &mut HashSet<u32>,
    from_assembly: bool,
) {
    if from_assembly {
        return;
    }
    let related = if keyword_eq(name, "IFCRELAGGREGATES") {
        relation.attr(slot::IfcRelAggregates::RELATED_OBJECTS)
    } else {
        relation.attr(slot::IfcRelNests::RELATED_OBJECTS)
    };
    let Some(list) = related.and_then(AttributeValue::as_list) else {
        return;
    };
    parts.extend(list.iter().filter_map(AttributeValue::as_entity_ref));
}

/// Whether the scanned record describes a top-level kind of object.
fn is_object(name: &str, entity: &[u8]) -> bool {
    if !is_geometry_job(name, entity)
        || !nth_attribute_is_present(entity, slot::IfcProduct::REPRESENTATION.index())
    {
        return false;
    }
    let ifc_type = IfcType::from_str(name);
    !ifc_type.is_subtype_of(IfcType::IfcSpatialElement)
        && !ifc_type.is_subtype_of(IfcType::IfcFeatureElement)
        && !ifc_type.is_subtype_of(IfcType::IfcAnnotation)
        && !ifc_type.is_subtype_of(IfcType::IfcGrid)
        && !ifc_type.is_subtype_of(IfcType::IfcVirtualElement)
        && !ifc_type.is_subtype_of(IfcType::IfcBuildingElementPart)
}

#[cfg(test)]
mod tests {
    use super::count_objects;

    #[test]
    fn a_single_element_counts_once() {
        let ifc = b"#1=IFCWALL('g',$,$,$,$,$,#2,$);\n#2=IFCPRODUCTDEFINITIONSHAPE($,$,$);\n";

        assert_eq!(count_objects(ifc), 1);
    }

    #[test]
    fn a_building_counts_its_elements() {
        let ifc = b"#1=IFCWALL('a',$,$,$,$,$,#4,$);\n\
                    #2=IFCDOOR('b',$,$,$,$,$,#4,$);\n\
                    #3=IFCWINDOW('c',$,$,$,$,$,#4,$);\n\
                    #4=IFCPRODUCTDEFINITIONSHAPE($,$,$);\n";

        assert_eq!(count_objects(ifc), 3);
    }

    #[test]
    fn spatial_containers_and_features_are_ignored() {
        let ifc = b"#1=IFCSITE('a',$,$,$,$,$,#8,$,$);\n\
                    #2=IFCBUILDING('b',$,$,$,$,$,#8,$,$);\n\
                    #3=IFCBUILDINGSTOREY('c',$,$,$,$,$,#8,$,$);\n\
                    #4=IFCOPENINGELEMENT('d',$,$,$,$,$,#8,$,$);\n\
                    #5=IFCANNOTATION('e',$,$,$,$,$,#8,$,$);\n\
                    #6=IFCVIRTUALELEMENT('f',$,$,$,$,$,#8,$,$);\n\
                    #7=IFCWALL('g',$,$,$,$,$,#8,$);\n\
                    #8=IFCPRODUCTDEFINITIONSHAPE($,$,$);\n";

        assert_eq!(count_objects(ifc), 1);
    }

    #[test]
    fn aggregated_parts_are_not_separate_objects() {
        let ifc = b"#1=IFCWALL('a',$,$,$,$,$,#5,$);\n\
                    #2=IFCBUILDINGELEMENTPART('b',$,$,$,$,$,#5,$);\n\
                    #3=IFCBUILDINGELEMENTPART('c',$,$,$,$,$,#5,$);\n\
                    #4=IFCRELAGGREGATES('d',$,$,$,#1,(#2,#3));\n\
                    #5=IFCPRODUCTDEFINITIONSHAPE($,$,$);\n";

        assert_eq!(count_objects(ifc), 1);
    }

    #[test]
    fn an_assembly_counts_every_aggregated_object() {
        let ifc = b"#1=IFCELEMENTASSEMBLY('a',$,$,$,$,$,#5,$,$);\n\
                    #2=IFCMEMBER('b',$,$,$,$,$,#5,$);\n\
                    #3=IFCMEMBER('c',$,$,$,$,$,#5,$);\n\
                    #4=IFCRELAGGREGATES('d',$,$,$,#1,(#2,#3));\n\
                    #5=IFCPRODUCTDEFINITIONSHAPE($,$,$);\n";

        assert_eq!(count_objects(ifc), 3);
    }

    #[test]
    fn nested_parts_are_not_separate_objects() {
        let ifc = b"#1=IFCWALL('a',$,$,$,$,$,#4,$);\n\
                    #2=IFCBUILDINGELEMENTPART('b',$,$,$,$,$,#4,$);\n\
                    #3=IFCRELNESTS('c',$,$,$,#1,(#2));\n\
                    #4=IFCPRODUCTDEFINITIONSHAPE($,$,$);\n";

        assert_eq!(count_objects(ifc), 1);
    }

    #[test]
    fn elements_without_geometry_are_not_objects() {
        let ifc = b"#1=IFCWALL('a',$,$,$,$,$,$,$);\n";

        assert_eq!(count_objects(ifc), 0);
    }
}
