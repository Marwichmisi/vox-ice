use serde::{Deserialize, Serialize};

/// A `.vox` `MATL` record: an id in 1..=256 plus its raw DICT properties.
///
/// Vox Ice models the *unified material* semantics observed in the samples
/// (absence of `_type` = diffuse) but preserves every key verbatim, so
/// unknown/future keys (`_d`, `_g`, …) are never silently dropped (audit §F2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Material {
    /// 1..=256. Ids 1..=255 belong to palette indices of the same number;
    /// id 256 is the extra slot present in every observed file (often the
    /// sole carrier of a `_d` key) and is preserved as-is.
    pub id: u16,
    pub props: Vec<(String, String)>,
}

impl Material {
    pub fn new(id: u16) -> Self {
        Self {
            id,
            props: vec![
                ("_rough".into(), "0.1".into()),
                ("_ior".into(), "0.3".into()),
                ("_ri".into(), "1.3".into()),
            ],
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.props
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// `_type` value (`_diffuse`, `_metal`, `_glass`, `_emit`, `_plastic`,
    /// `_media`, …) or `None` for the implicit diffuse default.
    pub fn kind(&self) -> Option<&str> {
        self.get("_type")
    }

    pub fn is_default_diffuse(&self) -> bool {
        self.kind().is_none()
    }
}

/// The 256 materials of a document, in file order (ids 1..=256).
pub type Materials = Vec<Material>;

pub fn default_materials() -> Materials {
    (1..=256u16).map(Material::new).collect()
}
