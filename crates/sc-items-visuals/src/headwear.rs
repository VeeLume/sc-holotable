//! What headgear does to the hair, beard and stubble under it.

use sc_extract::DataPools;
use sc_extract::generated::{ClothingTypePtr, EHeadWearHair, SCItemClothingParams};
use serde::{Deserialize, Serialize};

/// `ClothingTypeHeadWear`: the geometry variants headgear asks of the hair
/// and beard of whoever wears it. [`Visuals::scene`](crate::Visuals::scene)
/// applies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Headwear {
    /// `hairTag`: the hair variant (`snoopy_cap`, a tight cap under a helmet,
    /// or `hatHair`); `any` asks for none.
    #[serde(with = "hair_serde")]
    pub hair: EHeadWearHair,
    /// `maskFacialHair`: beards and stubble take their `maskFacialHair`
    /// variant, which fits under a mask.
    pub masks_facial_hair: bool,
}

impl Headwear {
    /// The tag a beard's masked variant is selected by.
    const MASK: &str = "maskFacialHair";

    pub(crate) fn read(clothing: &SCItemClothingParams, pools: &DataPools) -> Option<Self> {
        let Some(ClothingTypePtr::ClothingTypeHeadWear(h)) = &clothing.r#type else {
            return None;
        };
        let h = h.get(pools)?;
        Some(Self {
            hair: h.hair_tag.clone(),
            masks_facial_hair: h.mask_facial_hair,
        })
    }

    /// The variant tags for [`Visual::look`](crate::Visual::look) of what is
    /// worn with it.
    pub fn tags(&self) -> impl Iterator<Item = &str> {
        let hair = (self.hair != EHeadWearHair::any).then(|| self.hair.as_dcb_str());
        hair.into_iter()
            .chain(self.masks_facial_hair.then_some(Self::MASK))
    }
}

mod hair_serde {
    use sc_extract::generated::EHeadWearHair;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &EHeadWearHair, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v.as_dcb_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<EHeadWearHair, D::Error> {
        Ok(EHeadWearHair::from_dcb_str(&String::deserialize(d)?))
    }
}
