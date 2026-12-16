//! `RedeemScript` writes the script public key and the signature script kaspa-txscript does.

use kaa_core_txscript::{RedeemScript, pay_to_script_hash_signature_script_len};
use kaspa_txscript::{pay_to_script_hash_script, pay_to_script_hash_signature_script};

/// A redeem script of `len` bytes, each its place.
fn redeem_script(len: usize) -> Vec<u8> {
    (0..len).map(|at| at as u8).collect()
}

/// The signature script kaspa-txscript writes for `witness` and `redeem_script`.
fn kaspas(witness: &[u8], redeem_script: &[u8]) -> Vec<u8> {
    pay_to_script_hash_signature_script(redeem_script.to_vec(), witness.to_vec())
        .expect("kaspa-txscript writes a signature script")
}

/// Asserts that the signature script of each witness and redeem script length is kaspa-txscript's.
macro_rules! same {
    ($(($witness:literal, $redeem_script:literal)),* $(,)?) => {$({
        let witness = [0xAB; $witness];
        let redeem_script = redeem_script($redeem_script);
        const LEN: usize = pay_to_script_hash_signature_script_len($witness, $redeem_script);
        let ours = redeem_script.pay_to_script_hash_signature_script::<LEN>(&witness);
        assert_eq!(ours[..], kaspas(&witness, &redeem_script), "{} and {}", $witness, $redeem_script);
    })*};
}

#[test]
fn a_script_public_key_is_the_one_kaspa_writes() {
    for len in 0..=300 {
        let redeem_script = redeem_script(len);
        let kaspas = pay_to_script_hash_script(&redeem_script);
        assert_eq!(kaspas.version(), 0);
        assert_eq!(redeem_script.pay_to_script_hash_script()[..], kaspas.script()[..], "{len}");
    }
}

#[test]
fn a_signature_script_is_the_one_kaspa_writes() {
    // Both ends of each push form, with no witness, a short one, and one of a pushed hash.
    same!(
        (0, 2),
        (1, 2),
        (0, 75),
        (33, 75),
        (0, 76),
        (33, 76),
        (1, 88),
        (33, 88),
        (0, 255),
        (33, 255)
    );
    for len in 2..=255 {
        for witness in [0, 1, 33] {
            let kaspas = kaspas(&vec![0; witness], &redeem_script(len));
            assert_eq!(
                pay_to_script_hash_signature_script_len(witness, len),
                kaspas.len(),
                "{witness} and {len}"
            );
        }
    }
}

#[test]
#[should_panic(expected = "a redeem script here is 2 to 255 bytes")]
fn a_redeem_script_of_one_byte_is_refused() {
    [0u8].pay_to_script_hash_signature_script::<2>(&[]);
}

#[test]
#[should_panic(expected = "a redeem script here is 2 to 255 bytes")]
fn a_redeem_script_of_256_bytes_is_refused() {
    redeem_script(256).pay_to_script_hash_signature_script::<259>(&[]);
}

#[test]
#[should_panic(expected = "a signature script is as long as its parts")]
fn a_signature_script_of_another_length_is_refused() {
    redeem_script(34).pay_to_script_hash_signature_script::<34>(&[]);
}
