//! What a place offers: the `StarMapAmenityTypeEntry` records the star map
//! shows for it.

use std::collections::HashMap;

use sc_extract::generated::{RecordLookup, StarMapAmenityTypeEntry};
use sc_extract::{Guid, LocaleKey, LocaleMap, RecordCollection, RecordStore};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Location, non_empty};

/// The size a pad or hangar takes, as the star map groups them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PadSize {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

/// What an [`Amenity`] is, from `StarMapAmenityTypeEntry.name`. That name is
/// the only field that tells every entry apart: the display key is shared by
/// two of them, and only some name a `requiredEntity`.
///
/// Serializes as the raw name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AmenityKind {
    /// A hangar of this size.
    Hangar(PadSize),
    /// An open landing pad of this size.
    LandingPad(PadSize),
    /// Docking ports. The data gives them no size.
    Docking,
    /// A garage for ground vehicles.
    Garage,
    VehicleServices,
    Clinic,
    Hospital,
    Refinery,
    /// `Commodity Trading - Freight Elevator`: the star map calls it
    /// "Commodity Trading".
    CommodityFreightElevator,
    /// `Commodity Trading - Loading Dock`.
    CommodityLoadingDock,
    /// `Freight Elevator`, with the display key of
    /// [`CommodityFreightElevator`](Self::CommodityFreightElevator). No place
    /// lists it on LIVE 5.0.
    FreightElevator,
    BuyArmor,
    BuyClothing,
    BuyShipItems,
    BuyVehicles,
    BuyWeapons,
    BuyAndRentVehicles,
    RentVehicles,
    FoodCourt,
    NoticeBoard,
    CareerBoardAcademyOfSciences,
    CareerBoardInterstellarTransportGuild,
    CareerBoardMercenaryGuild,
    CareerBoardUnitedResourceWorkers,
    SpecialEvent,
    /// A name not in the known set, raw.
    Unrecognized(String),
}

/// Every known name with its kind, for both directions.
const KINDS: &[(&str, AmenityKind)] = &[
    ("Hangar S", AmenityKind::Hangar(PadSize::Small)),
    ("Hangar M", AmenityKind::Hangar(PadSize::Medium)),
    ("Hangar L", AmenityKind::Hangar(PadSize::Large)),
    ("Hangar XL", AmenityKind::Hangar(PadSize::ExtraLarge)),
    ("Landing Pad S", AmenityKind::LandingPad(PadSize::Small)),
    ("Landing Pad M", AmenityKind::LandingPad(PadSize::Medium)),
    ("Landing Pad L", AmenityKind::LandingPad(PadSize::Large)),
    (
        "Landing Pad XL",
        AmenityKind::LandingPad(PadSize::ExtraLarge),
    ),
    ("Docking", AmenityKind::Docking),
    ("Garage", AmenityKind::Garage),
    ("Vehicle Services", AmenityKind::VehicleServices),
    ("Clinic", AmenityKind::Clinic),
    ("Hospital", AmenityKind::Hospital),
    ("Refinery", AmenityKind::Refinery),
    (
        "Commodity Trading - Freight Elevator",
        AmenityKind::CommodityFreightElevator,
    ),
    (
        "Commodity Trading - Loading Dock",
        AmenityKind::CommodityLoadingDock,
    ),
    ("Freight Elevator", AmenityKind::FreightElevator),
    ("Buy Armor", AmenityKind::BuyArmor),
    ("Buy Clothing", AmenityKind::BuyClothing),
    ("Buy Ship Items and Weapons", AmenityKind::BuyShipItems),
    ("Buy Vehicles", AmenityKind::BuyVehicles),
    ("Buy Weapons", AmenityKind::BuyWeapons),
    ("Buy and Rent Vehicles", AmenityKind::BuyAndRentVehicles),
    ("Rent Vehicles", AmenityKind::RentVehicles),
    ("Food Court", AmenityKind::FoodCourt),
    ("Notice Board", AmenityKind::NoticeBoard),
    (
        "Career Board - Academy of Sciences",
        AmenityKind::CareerBoardAcademyOfSciences,
    ),
    (
        "Career Board - Interstellar Transport Guild",
        AmenityKind::CareerBoardInterstellarTransportGuild,
    ),
    (
        "Career Board - Mercenary Guild",
        AmenityKind::CareerBoardMercenaryGuild,
    ),
    (
        "Career Board - United Resource Workers",
        AmenityKind::CareerBoardUnitedResourceWorkers,
    ),
    ("Special Event", AmenityKind::SpecialEvent),
];

impl AmenityKind {
    /// Map a raw `StarMapAmenityTypeEntry.name` to a typed kind.
    pub fn from_dcb_str(s: &str) -> Self {
        (KINDS.iter().find(|(name, _)| *name == s))
            .map_or_else(|| Self::Unrecognized(s.to_string()), |(_, k)| k.clone())
    }

    /// The raw `StarMapAmenityTypeEntry.name` this kind round-trips to.
    pub fn as_dcb_str(&self) -> &str {
        match self {
            Self::Unrecognized(s) => s,
            known => (KINDS.iter().find(|(_, k)| k == known)).map_or("", |(name, _)| name),
        }
    }
}

impl Serialize for AmenityKind {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_dcb_str())
    }
}

impl<'de> Deserialize<'de> for AmenityKind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self::from_dcb_str(&String::deserialize(d)?))
    }
}

/// One kind of service or facility (`StarMapAmenityTypeEntry`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Amenity {
    /// The record GUID. [`Location::amenities`] points here.
    pub guid: Guid,
    /// `name`, typed.
    pub kind: AmenityKind,
    /// `displayName`: the key of the text the star map shows
    /// (`@Maps_Amenities_HangarL`).
    pub name_key: Option<LocaleKey>,
    /// `icon`: p4k path of its `.svg`.
    pub icon: String,
    /// `requiredEntity`: an entity class, set on the landing pads and the
    /// boards. What the game does with it was not read.
    pub required_entity: Option<Guid>,
}

impl Amenity {
    /// The text the star map shows, `None` without one.
    pub fn display_name<'a>(&self, locale: &'a LocaleMap) -> Option<&'a str> {
        let name = locale.resolve(self.name_key.as_ref()?)?;
        (!name.is_empty()).then_some(name)
    }
}

/// Every kind of service a place can list, by GUID. Build once, share by
/// reference.
///
/// ```no_run
/// use sc_locations::{Amenities, AmenityKind, Locations, RecordCollection};
/// # fn pads(store: &sc_extract::RecordStore) {
/// let locations = Locations::build(store);
/// let amenities = Amenities::build(store);
/// for place in locations.values() {
///     for amenity in amenities.of(place) {
///         if let AmenityKind::LandingPad(size) = amenity.kind {
///             println!("{}: a {size:?} pad", place.guid);
///         }
///     }
/// }
/// # }
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Amenities {
    by_guid: HashMap<Guid, Amenity>,
}

impl Amenities {
    /// The empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from a parsed [`RecordStore`].
    pub fn build(store: &RecordStore) -> Self {
        let entries = &store.records.multi_feature.star_map_amenity_type_entry;
        Self {
            by_guid: (entries.keys())
                .filter_map(|guid| Some((*guid, project_one(*guid, store)?)))
                .collect(),
        }
    }

    /// What a place lists, in the order of its record. Nothing when it lists
    /// nothing, which does not say that it has nothing: see
    /// [`Location::amenities`].
    pub fn of<'a>(&'a self, location: &'a Location) -> impl Iterator<Item = &'a Amenity> + 'a {
        (location.amenities.iter()).filter_map(|guid| self.by_guid.get(guid))
    }
}

impl RecordCollection for Amenities {
    type Item = Amenity;

    fn get(&self, guid: &Guid) -> Option<&Amenity> {
        self.by_guid.get(guid)
    }

    fn len(&self) -> usize {
        self.by_guid.len()
    }

    fn iter(&self) -> impl Iterator<Item = (&Guid, &Amenity)> + '_ {
        self.by_guid.iter()
    }
}

fn project_one(guid: Guid, store: &RecordStore) -> Option<Amenity> {
    let entry = StarMapAmenityTypeEntry::lookup(&store.records, &guid)?.get(&store.pools)?;
    Some(Amenity {
        guid,
        kind: AmenityKind::from_dcb_str(&entry.name),
        name_key: non_empty(&entry.display_name),
        icon: entry.icon.clone(),
        required_entity: entry.required_entity,
    })
}

/// [`sc_extract::RecordVisitor`] that builds [`Amenities`] in a bundled walk.
#[derive(Default)]
pub struct AmenitiesBuilder {
    amenities: Amenities,
}

impl sc_extract::RecordVisitor for AmenitiesBuilder {
    type Output = Amenities;

    fn interest(&self) -> sc_extract::Interest {
        sc_extract::Interest::Types(&["StarMapAmenityTypeEntry"])
    }

    fn visit(&mut self, item: sc_extract::VisitItem<'_>) {
        if let Some(amenity) = project_one(item.guid, item.store) {
            self.amenities.by_guid.insert(item.guid, amenity);
        }
    }

    fn finish(self) -> Amenities {
        self.amenities
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip() {
        for (name, kind) in KINDS {
            assert_eq!(AmenityKind::from_dcb_str(name), *kind);
            assert_eq!(kind.as_dcb_str(), *name);
        }
        let future = AmenityKind::from_dcb_str("Spa");
        assert_eq!(future, AmenityKind::Unrecognized("Spa".into()));
        assert_eq!(future.as_dcb_str(), "Spa");
    }
}
