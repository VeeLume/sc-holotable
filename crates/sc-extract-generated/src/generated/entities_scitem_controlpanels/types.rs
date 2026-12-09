// GENERATED FILE — DO NOT EDIT
//
// Produced by `tools/sc-generator`.
// Regenerate with:
//
//     cargo run -p sc-generator -- --p4k <path-to-Data.p4k>
//
// Any hand edits will be lost on the next run.

//! Types for feature `entities-scitem-controlpanels`.

#![allow(non_snake_case, non_camel_case_types, dead_code, unused_imports)]
#![allow(clippy::too_many_arguments)]

use crate::{Builder, Extract, Handle, LocaleKey, Pooled};
use svarog_common::CigGuid;
use svarog_datacore::{Instance, Value};

use super::super::*;

/// DCB type: `GameplayTrigger_TargetType_TraversalTargetPath`
/// Inherits from: `GameplayTrigger_TargetType_Base`
///
/// New in 5.0.0-ptu.13381898; absent from 4.10.3-live.13220821.
pub struct GameplayTrigger_TargetType_TraversalTargetPath {
    /// `optionalTarget` (Boolean)
    pub optional_target: bool,
    /// `targetPath` (WeakPointer)
    pub target_path: Option<Handle<SEntityTraversingTarget>>,
    /// `nextTarget` (StrongPointer)
    pub next_target: Option<GameplayTrigger_TargetType_BasePtr>,
}

impl Pooled for GameplayTrigger_TargetType_TraversalTargetPath {
    fn pool(pools: &DataPools) -> &Vec<Option<Self>> {
        &pools
            .entities_scitem_controlpanels
            .gameplay_trigger_target_type_traversal_target_path
    }
    fn pool_mut(pools: &mut DataPools) -> &mut Vec<Option<Self>> {
        &mut pools
            .entities_scitem_controlpanels
            .gameplay_trigger_target_type_traversal_target_path
    }
}

impl<'a> Extract<'a> for GameplayTrigger_TargetType_TraversalTargetPath {
    const TYPE_NAME: &'static str = "GameplayTrigger_TargetType_TraversalTargetPath";
    fn extract(inst: &Instance<'a>, b: &mut Builder<'a>) -> Self {
        Self {
            optional_target: inst.get_bool("optionalTarget").unwrap_or_default(),
            target_path: match inst.get("targetPath") {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(b.alloc_nested::<SEntityTraversingTarget>(
                        b.db.instance(r.struct_index, r.instance_index),
                        true,
                    ))
                }
                _ => None,
            },
            next_target: match inst.get("nextTarget") {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(GameplayTrigger_TargetType_BasePtr::from_ref(b, r))
                }
                _ => None,
            },
        }
    }
}
