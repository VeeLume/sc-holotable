// GENERATED FILE — DO NOT EDIT
//
// Produced by `tools/sc-generator`.
// Regenerate with:
//
//     cargo run -p sc-generator -- --p4k <path-to-Data.p4k>
//
// Any hand edits will be lost on the next run.

//! Types for feature `fuelparams`.

#![allow(non_snake_case, non_camel_case_types, dead_code, unused_imports)]
#![allow(clippy::too_many_arguments)]

use crate::{Builder, Extract, Handle, LocaleKey, Pooled};
use svarog_common::CigGuid;
use svarog_datacore::{Instance, Value};

use super::super::*;

/// DCB type: `SCItemSuitAtmosphereFuelConversionParams`
pub struct SCItemSuitAtmosphereFuelConversionParams {
    /// `Gas` (Reference)
    pub gas: Option<CigGuid>,
    /// `massConversionRatio` (Single)
    pub mass_conversion_ratio: f32,
}

impl Pooled for SCItemSuitAtmosphereFuelConversionParams {
    fn pool(pools: &DataPools) -> &Vec<Option<Self>> {
        &pools
            .fuelparams
            .scitem_suit_atmosphere_fuel_conversion_params
    }
    fn pool_mut(pools: &mut DataPools) -> &mut Vec<Option<Self>> {
        &mut pools
            .fuelparams
            .scitem_suit_atmosphere_fuel_conversion_params
    }
}

impl<'a> Extract<'a> for SCItemSuitAtmosphereFuelConversionParams {
    const TYPE_NAME: &'static str = "SCItemSuitAtmosphereFuelConversionParams";
    fn extract(inst: &Instance<'a>, _b: &mut Builder<'a>) -> Self {
        Self {
            gas: inst
                .get("Gas")
                .and_then(|v| v.as_record_ref())
                .map(|r| r.guid),
            mass_conversion_ratio: inst.get_f32("massConversionRatio").unwrap_or_default(),
        }
    }
}

/// DCB type: `SCItemSuitFuelParams`
pub struct SCItemSuitFuelParams {
    /// `fuelResourcePrimary` (Reference)
    pub fuel_resource_primary: Option<CigGuid>,
    /// `fuelResourceSecondary` (Reference)
    pub fuel_resource_secondary: Option<CigGuid>,
    /// `primaryFuelBurnRateMicroSCU` (StrongPointer)
    pub primary_fuel_burn_rate_micro_scu: Option<SBaseCargoUnitPtr>,
    /// `secondaryFuelBurnRateGrams` (Single)
    pub secondary_fuel_burn_rate_grams: f32,
    /// `fuelRefillRateFromTankMicroSCU` (StrongPointer)
    pub fuel_refill_rate_from_tank_micro_scu: Option<SBaseCargoUnitPtr>,
    /// `fuelRefillRateFromAtmosphereMicroSCU` (StrongPointer)
    pub fuel_refill_rate_from_atmosphere_micro_scu: Option<SBaseCargoUnitPtr>,
    /// `fuelRefillRateFromInjectionMicroSCU` (StrongPointer)
    pub fuel_refill_rate_from_injection_micro_scu: Option<SBaseCargoUnitPtr>,
    /// `gasConversionRatios` (Class (array))
    pub gas_conversion_ratios: Vec<Handle<SCItemSuitAtmosphereFuelConversionParams>>,
    /// `usingSecondaryFuelMessage` (Locale)
    pub using_secondary_fuel_message: LocaleKey,
}

impl Pooled for SCItemSuitFuelParams {
    fn pool(pools: &DataPools) -> &Vec<Option<Self>> {
        &pools.fuelparams.scitem_suit_fuel_params
    }
    fn pool_mut(pools: &mut DataPools) -> &mut Vec<Option<Self>> {
        &mut pools.fuelparams.scitem_suit_fuel_params
    }
}

impl<'a> Extract<'a> for SCItemSuitFuelParams {
    const TYPE_NAME: &'static str = "SCItemSuitFuelParams";
    fn extract(inst: &Instance<'a>, b: &mut Builder<'a>) -> Self {
        Self {
            fuel_resource_primary: inst
                .get("fuelResourcePrimary")
                .and_then(|v| v.as_record_ref())
                .map(|r| r.guid),
            fuel_resource_secondary: inst
                .get("fuelResourceSecondary")
                .and_then(|v| v.as_record_ref())
                .map(|r| r.guid),
            primary_fuel_burn_rate_micro_scu: match inst.get("primaryFuelBurnRateMicroSCU") {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(SBaseCargoUnitPtr::from_ref(b, r))
                }
                _ => None,
            },
            secondary_fuel_burn_rate_grams: inst
                .get_f32("secondaryFuelBurnRateGrams")
                .unwrap_or_default(),
            fuel_refill_rate_from_tank_micro_scu: match inst.get("fuelRefillRateFromTankMicroSCU") {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(SBaseCargoUnitPtr::from_ref(b, r))
                }
                _ => None,
            },
            fuel_refill_rate_from_atmosphere_micro_scu: match inst
                .get("fuelRefillRateFromAtmosphereMicroSCU")
            {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(SBaseCargoUnitPtr::from_ref(b, r))
                }
                _ => None,
            },
            fuel_refill_rate_from_injection_micro_scu: match inst
                .get("fuelRefillRateFromInjectionMicroSCU")
            {
                Some(Value::StrongPointer(Some(r))) | Some(Value::WeakPointer(Some(r))) => {
                    Some(SBaseCargoUnitPtr::from_ref(b, r))
                }
                _ => None,
            },
            gas_conversion_ratios: inst
                .get_array("gasConversionRatios")
                .map(|arr| {
                    arr.filter_map(|v| match v {
                        Value::Class { struct_index, data } => {
                            Some(b.alloc_nested::<SCItemSuitAtmosphereFuelConversionParams>(
                                Instance::from_inline_data(b.db, struct_index, data),
                                false,
                            ))
                        }
                        Value::ClassRef(r) => {
                            Some(b.alloc_nested::<SCItemSuitAtmosphereFuelConversionParams>(
                                b.db.instance(r.struct_index, r.instance_index),
                                true,
                            ))
                        }
                        _ => None,
                    })
                    .collect()
                })
                .unwrap_or_default(),
            using_secondary_fuel_message: inst
                .get_str("usingSecondaryFuelMessage")
                .map(LocaleKey::from)
                .unwrap_or_default(),
        }
    }
}
