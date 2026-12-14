//! How a spend stores an output it creates.

use kaspa_consensus_core::tx::{CovenantBinding, ScriptPublicKey, TransactionOutput};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A [`TransactionOutput`] as a stored spend holds it. Kaspa's type has no serde form, and a
/// journal stores a spend as JSON. The fields are its own, with the script under `script`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredOutput {
    /// Sompi the output carries.
    value: u64,
    /// Its script public key.
    script: ScriptPublicKey,
    /// The covenant it belongs to, if any.
    #[serde(default)]
    covenant: Option<CovenantBinding>,
}

impl StoredOutput {
    /// Writes `outputs` as a list of stored outputs.
    pub(super) fn write<S: Serializer>(
        outputs: &[TransactionOutput],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(outputs.iter().map(|output| StoredOutput {
            value: output.value,
            script: output.script_public_key.clone(),
            covenant: output.covenant,
        }))
    }

    /// Reads a list of stored outputs back.
    pub(super) fn read<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<TransactionOutput>, D::Error> {
        Ok(Vec::<StoredOutput>::deserialize(deserializer)?
            .into_iter()
            .map(|output| {
                TransactionOutput::with_covenant(output.value, output.script, output.covenant)
            })
            .collect())
    }
}
