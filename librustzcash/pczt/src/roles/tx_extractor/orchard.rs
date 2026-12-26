use orchard::{Bundle, bundle::Authorized, circuit::VerifyingKey};
<<<<<<< HEAD
use rand::{rand_core::UnwrapErr, rngs::SysRng};
=======
use rand_core::CryptoRng;
>>>>>>> 481be3b4a5e3d84d16e286e5475b4827ce7747b0
use zcash_protocol::value::ZatBalance;

use super::ShieldedSighashes;

/// Verifies `bundle`, checking every action and the binding signature against the
/// digests in `sighashes`.
pub(super) fn verify_bundle(
    rng: impl CryptoRng,
    bundle: &Bundle<Authorized, ZatBalance>,
    orchard_vk: Option<&VerifyingKey>,
    sighashes: ShieldedSighashes<'_>,
) -> Result<(), OrchardError> {
    match orchard_vk {
        Some(vk) => verify_bundle_with_key(rng, bundle, vk, sighashes),
        // The circuit version is fixed by the bundle's own `BundleVersion`, which
        // `extract_tx_data` derives from the PCZT's consensus branch ID.
        None => verify_bundle_with_key(
            rng,
            bundle,
            &VerifyingKey::build(bundle.bundle_version().circuit_version()),
            sighashes,
        ),
    }
}

fn verify_bundle_with_key(
    rng: impl CryptoRng,
    bundle: &Bundle<Authorized, ZatBalance>,
    vk: &VerifyingKey,
    sighashes: ShieldedSighashes<'_>,
) -> Result<(), OrchardError> {
    let mut validator = orchard::bundle::BatchValidator::new(vk);
    match sighashes {
        ShieldedSighashes::Shared(sighash) => validator.add_bundle(bundle, *sighash),
        ShieldedSighashes::PerItem { items, binding } => {
            validator.add_bundle_with_sighashes(bundle, items, *binding)
        }
    }
    .map_err(|_| OrchardError::InvalidProof)?;

<<<<<<< HEAD
    if validator.validate(UnwrapErr(SysRng)) {
=======
    if validator.validate(rng) {
>>>>>>> 481be3b4a5e3d84d16e286e5475b4827ce7747b0
        Ok(())
    } else {
        Err(OrchardError::InvalidProof)
    }
}

#[derive(Debug)]
pub enum OrchardError {
    Extract(orchard::pczt::TxExtractorError),
    InvalidProof,
}
