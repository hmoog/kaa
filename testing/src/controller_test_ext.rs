//! What a test asks of a controller's script.

use argent_runtime::Artifact;
use kaa_devkit_argent::Controller;
use kaa_devkit_wallet::Result;

/// What a test asks of a [`Controller`]'s script.
pub trait ControllerTestExt: Controller {
    /// The length of the controller's script in the compiled app `app`, with its state left blank.
    fn script_len(app: &Artifact) -> Result<usize>;
}

impl<C: Controller> ControllerTestExt for C {
    fn script_len(app: &Artifact) -> Result<usize> {
        let contract = Self::ACTOR.rsplit("::").next().unwrap_or(Self::ACTOR);
        let compiled = app.sil_abi.contracts.get(contract);
        Ok(compiled.ok_or_else(|| format!("missing {contract} contract"))?.compiled.bytecode.len())
    }
}
