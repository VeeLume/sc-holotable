// GENERATED FILE — DO NOT EDIT
//
// Produced by `tools/sc-generator`.
// Regenerate with:
//
//     cargo run -p sc-generator -- --p4k <path-to-Data.p4k>
//
// Any hand edits will be lost on the next run.

//! Types for feature `loadoutkits`.

#![allow(non_snake_case, non_camel_case_types, dead_code, unused_imports)]
#![allow(clippy::too_many_arguments)]

use crate::{Builder, Extract, Handle, LocaleKey, Pooled};
use svarog_common::CigGuid;
use svarog_datacore::{Instance, Value};

use super::super::*;

/// DCB type: `SLoadoutRequirementNOT`
/// Inherits from: `SLoadoutRequirementBase`
pub struct SLoadoutRequirementNOT {
    /// `RequirementToInvert` (StrongPointer)
    pub requirement_to_invert: Option<SLoadoutRequirementBasePtr>,
}

impl Pooled for SLoadoutRequirementNOT {
    fn pool(pools: &DataPools) -> &Vec<Option<Self>> {
        &pools.loadoutkits.sloadout_requirement_not
    }
    fn pool_mut(pools: &mut DataPools) -> &mut Vec<Option<Self>> {
        &mut pools.loadoutkits.sloadout_requirement_not
    }
}

impl<'a> Extract<'a> for SLoadoutRequirementNOT {
    const TYPE_NAME: &'static str = "SLoadoutRequirementNOT";
    fn extract(inst: &Instance<'a>, b: &mut Builder<'a>) -> Self {
        Self {
            requirement_to_invert: match inst.get("RequirementToInvert") {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(SLoadoutRequirementBasePtr::from_ref(b, r))
                }
                _ => None,
            },
        }
    }
}
