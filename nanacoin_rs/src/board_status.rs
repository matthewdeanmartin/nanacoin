//! The status light: `miniframework::rgb_status`, with the three messages the
//! household can change.
pub use miniframework::rgb_status::*;

pub const DEFAULT_PHRASES: [&str; 3] = [
    "Katie, do you really need all of those drugs?",
    "Only if you also have a lemon square!",
    "Thank you for donating blood, Mr Thiel. Here's a shiny nana-nickel",
];
pub const DEFAULT_PHRASE: &str = DEFAULT_PHRASES[0];

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightConfig {
    pub phrases: [heapless::String<80>; 3],
}
impl Default for LightConfig {
    fn default() -> Self {
        Self {
            phrases: DEFAULT_PHRASES.map(|s| s.try_into().expect("bounded default")),
        }
    }
}
impl LightConfig {
    pub fn valid(&self) -> bool {
        self.phrases.iter().all(|p| valid_phrase(p))
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, crate::domain::Error> {
        let (config, used): (Self, _) =
            serde_json_core::from_slice(bytes).map_err(|_| crate::domain::Error::CorruptJournal)?;
        if !config.valid() || bytes[used..].iter().any(|b| !b.is_ascii_whitespace()) {
            return Err(crate::domain::Error::CorruptJournal);
        }
        Ok(config)
    }
    pub fn encode(&self) -> Result<heapless::Vec<u8, 512>, crate::domain::Error> {
        serde_json_core::to_vec(self).map_err(|_| crate::domain::Error::Storage)
    }
}

impl LightConfig {
    /// The healthy pattern: each message in turn.
    pub fn rotation(&self) -> Rotation<3> {
        Rotation::new(std::array::from_fn(|i| self.phrases[i].as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_messages_are_valid_and_survive_storage() {
        let config = LightConfig::default();
        assert!(config.valid());
        assert_eq!(
            LightConfig::decode(&config.encode().unwrap()).unwrap(),
            config
        );
    }
}
